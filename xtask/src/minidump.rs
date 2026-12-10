//! Just enough of the Windows minidump format to symbolicate one without a
//! debugger: the modules, the exception, and the faulting thread's stack.
//!
//! The layout is `minidumpapiset.h`: a header, a directory of streams, and
//! the streams. Only x64 dumps are read (the client ships for x64 only).

use std::fmt;

const SIGNATURE: u32 = 0x504d_444d; // "MDMP"
const THREAD_LIST: u32 = 3;
const MODULE_LIST: u32 = 4;
const EXCEPTION: u32 = 6;

/// Where `Rsp` is in an x64 `CONTEXT`.
const CONTEXT_RSP: usize = 0x98;

/// A loaded module, as the dump lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    /// The file name, without its folder (`casparcg-client.exe`).
    pub name: String,
    /// Where it was loaded.
    pub base: u64,
    /// How many bytes it spans from `base`.
    pub size: u32,
}

impl Module {
    /// Whether `address` is inside this module.
    pub fn contains(&self, address: u64) -> bool {
        address >= self.base && address - self.base < u64::from(self.size)
    }
}

/// The exception the dump was written for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exception {
    /// The thread it happened on.
    pub thread: u32,
    /// `0xC0000005` for an access violation.
    pub code: u32,
    /// The faulting instruction.
    pub address: u64,
    /// The thread's stack pointer at the fault, when the dump has its context.
    pub rsp: Option<u64>,
}

/// One thread's stack, as the dump saved it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    /// The thread.
    pub thread: u32,
    /// The address of `bytes[0]`.
    pub start: u64,
    /// The saved memory.
    pub bytes: Vec<u8>,
    /// The stack pointer in the thread's saved context.
    pub rsp: Option<u64>,
}

/// What [`parse`] read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dump {
    /// Every module, in the dump's order (the executable first).
    pub modules: Vec<Module>,
    /// The exception, when the dump was written for one. A dump the client
    /// writes for a panic has none.
    pub exception: Option<Exception>,
    /// Every thread's stack.
    pub stacks: Vec<Stack>,
}

/// Why a file could not be read as a minidump.
#[derive(Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u16(&self, at: usize) -> Result<u16, Error> {
        self.bytes(at, 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&self, at: usize) -> Result<u32, Error> {
        self.bytes(at, 4)
            .map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")))
    }
    fn u64(&self, at: usize) -> Result<u64, Error> {
        self.bytes(at, 8)
            .map(|b| u64::from_le_bytes(b.try_into().expect("8 bytes")))
    }
    fn bytes(&self, at: usize, len: usize) -> Result<&[u8], Error> {
        at.checked_add(len)
            .and_then(|end| self.0.get(at..end))
            .ok_or_else(|| Error(format!("cut short: {len} bytes at 0x{at:x}")))
    }
    /// A `MINIDUMP_STRING`: a byte length, then UTF-16.
    fn string(&self, at: usize) -> Result<String, Error> {
        let len = self.u32(at)? as usize;
        let units: Vec<u16> = (0..len / 2)
            .map(|i| self.u16(at + 4 + i * 2))
            .collect::<Result<_, _>>()?;
        Ok(String::from_utf16_lossy(&units))
    }
}

/// The file name in a Windows path.
fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

/// Reads a minidump.
pub fn parse(data: &[u8]) -> Result<Dump, Error> {
    let r = Reader(data);
    if r.u32(0)? != SIGNATURE {
        return Err(Error("not a minidump (no MDMP signature)".into()));
    }
    let streams = r.u32(8)? as usize;
    let directory = r.u32(12)? as usize;
    let mut dump = Dump::default();
    for i in 0..streams {
        let entry = directory + i * 12;
        let kind = r.u32(entry)?;
        let rva = r.u32(entry + 8)? as usize;
        match kind {
            MODULE_LIST => {
                let count = r.u32(rva)? as usize;
                for m in 0..count {
                    let at = rva + 4 + m * 108;
                    dump.modules.push(Module {
                        base: r.u64(at)?,
                        size: r.u32(at + 8)?,
                        name: file_name(&r.string(r.u32(at + 20)? as usize)?),
                    });
                }
            }
            EXCEPTION => {
                // The exception's own context, at the fault (the thread
                // list's is in the handler that wrote the dump).
                let context_rva = r.u32(rva + 164)? as usize;
                dump.exception = Some(Exception {
                    thread: r.u32(rva)?,
                    code: r.u32(rva + 8)?,
                    address: r.u64(rva + 24)?,
                    rsp: r.u64(context_rva + CONTEXT_RSP).ok(),
                });
            }
            THREAD_LIST => {
                let count = r.u32(rva)? as usize;
                for t in 0..count {
                    let at = rva + 4 + t * 48;
                    let start = r.u64(at + 24)?;
                    let size = r.u32(at + 32)? as usize;
                    let memory = r.u32(at + 36)? as usize;
                    let context = r.u32(at + 44)? as usize;
                    dump.stacks.push(Stack {
                        thread: r.u32(at)?,
                        start,
                        bytes: r.bytes(memory, size)?.to_vec(),
                        rsp: r.u64(context + CONTEXT_RSP).ok(),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(dump)
}

/// Candidate return addresses on `stack` from `rsp` up that fall inside
/// `module`, innermost first, at most `max`. A stack scan, as debuggers fall
/// back to without unwind data: every value that points into the module is
/// taken, so stale return addresses and data pointers come along. The caller
/// keeps those that resolve to a function.
pub fn scan(stack: &Stack, rsp: Option<u64>, module: &Module, max: usize) -> Vec<u64> {
    let from = rsp
        .filter(|&sp| sp >= stack.start)
        .map_or(0, |sp| (sp - stack.start) as usize)
        & !7;
    let mut found = Vec::new();
    let mut at = from;
    while at + 8 <= stack.bytes.len() && found.len() < max {
        let value = u64::from_le_bytes(stack.bytes[at..at + 8].try_into().expect("8 bytes"));
        if module.contains(value) {
            found.push(value);
        }
        at += 8;
    }
    found
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A minimal x64 minidump: one module, one thread whose stack holds
    /// `stack`, and an exception at `fault` on it.
    pub fn build(module: &str, base: u64, fault: u64, stack: &[u64]) -> Vec<u8> {
        let mut d = vec![0u8; 32];
        let put32 =
            |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let put64 =
            |d: &mut Vec<u8>, at: usize, v: u64| d[at..at + 8].copy_from_slice(&v.to_le_bytes());
        put32(&mut d, 0, SIGNATURE);
        put32(&mut d, 8, 3);
        put32(&mut d, 12, 32);
        d.resize(32 + 3 * 12, 0);
        // Name.
        let name_rva = d.len();
        let units: Vec<u16> = format!("C:\\Program Files\\x\\{module}")
            .encode_utf16()
            .collect();
        d.extend((units.len() as u32 * 2).to_le_bytes());
        for u in &units {
            d.extend(u.to_le_bytes());
        }
        // Context: RSP = stack start.
        let stack_start = 0x1000u64;
        let context_rva = d.len();
        d.resize(d.len() + 0x4d0, 0);
        put64(&mut d, context_rva + CONTEXT_RSP, stack_start);
        // Stack memory.
        let memory_rva = d.len();
        for v in stack {
            d.extend(v.to_le_bytes());
        }
        // Module list.
        let modules_rva = d.len();
        d.resize(d.len() + 4 + 108, 0);
        put32(&mut d, modules_rva, 1);
        put64(&mut d, modules_rva + 4, base);
        put32(&mut d, modules_rva + 12, 0x10_0000);
        put32(&mut d, modules_rva + 24, name_rva as u32);
        // Thread list.
        let threads_rva = d.len();
        d.resize(d.len() + 4 + 48, 0);
        put32(&mut d, threads_rva, 1);
        put32(&mut d, threads_rva + 4, 7);
        put64(&mut d, threads_rva + 4 + 24, stack_start);
        put32(&mut d, threads_rva + 4 + 32, (stack.len() * 8) as u32);
        put32(&mut d, threads_rva + 4 + 36, memory_rva as u32);
        put32(&mut d, threads_rva + 4 + 44, context_rva as u32);
        // Exception.
        let exception_rva = d.len();
        d.resize(d.len() + 168, 0);
        put32(&mut d, exception_rva, 7);
        put32(&mut d, exception_rva + 8, 0xC000_0005);
        put64(&mut d, exception_rva + 24, fault);
        put32(&mut d, exception_rva + 160, 0x4d0);
        put32(&mut d, exception_rva + 164, context_rva as u32);
        // Directory.
        for (i, (kind, rva)) in [
            (MODULE_LIST, modules_rva),
            (THREAD_LIST, threads_rva),
            (EXCEPTION, exception_rva),
        ]
        .into_iter()
        .enumerate()
        {
            put32(&mut d, 32 + i * 12, kind);
            put32(&mut d, 32 + i * 12 + 8, rva as u32);
        }
        d
    }

    #[test]
    fn reads_modules_exception_and_stack() {
        let base = 0x1_4000_0000;
        let data = build(
            "casparcg-client.exe",
            base,
            base + 0x1234,
            &[0x42, base + 0x5678, 0x7fff_0000_0000, base + 0x9abc],
        );
        let dump = parse(&data).unwrap();
        assert_eq!(
            dump.modules,
            vec![Module {
                name: "casparcg-client.exe".into(),
                base,
                size: 0x10_0000
            }]
        );
        let e = dump.exception.clone().unwrap();
        assert_eq!(
            (e.thread, e.code, e.address),
            (7, 0xC000_0005, base + 0x1234)
        );
        assert_eq!(e.rsp, Some(0x1000));
        assert_eq!(dump.stacks.len(), 1);
        assert_eq!(
            scan(&dump.stacks[0], e.rsp, &dump.modules[0], 10),
            vec![base + 0x5678, base + 0x9abc]
        );
        assert_eq!(scan(&dump.stacks[0], e.rsp, &dump.modules[0], 1).len(), 1);
    }

    #[test]
    fn refuses_other_files() {
        assert!(parse(b"PK\x03\x04 not a dump").is_err());
        assert!(parse(b"MDMP").is_err());
    }
}
