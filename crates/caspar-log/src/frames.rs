//! Stack frames as `module+offset`, for `cargo xtask symbolicate`.
//!
//! A release build carries no debug info: the line tables are kept apart,
//! as release assets (the .pdb on Windows, a dSYM on macOS, a `.debug` file
//! on Linux; see docs/crash-reports.md). So the backtrace Rust prints in a
//! release build names no file or line, and on Linux, where the packages
//! strip the symbol table too, no function either. What it cannot know the
//! log can still record: where each frame was, as an offset into the module
//! it was in. That survives address-space randomisation and, read with the
//! symbols of the same build, gives the function, file and line.
//!
//! [`block`] writes the frames under a panic's backtrace as
//!
//! ```text
//! frames for cargo xtask symbolicate (release v2.3.1-322, linux-x86_64, exe casparcg-client):
//!   #0 casparcg-client+0x4a1f3c
//!   #1 libc.so.6+0x29d8f
//!   #2 0x7f3a2c1fe640
//! ```
//!
//! Each address is a return address as the stack holds it (the instruction
//! after the call); `symbolicate` looks up the byte before it.

use std::sync::OnceLock;

/// Frames recorded per panic, at most.
pub const MAX_FRAMES: usize = 62;

/// The first line of a frames block, up to the `(`: what
/// `cargo xtask symbolicate` looks for in a log.
pub const HEADER: &str = "frames for cargo xtask symbolicate";

static RELEASE: OnceLock<String> = OnceLock::new();

/// Records which release this is (`v2.3.1-322`, the tag its symbols are
/// published under), for the frames block. Call once at startup.
pub fn set_release(tag: &str) {
    let _ = RELEASE.set(tag.to_string());
}

/// What [`set_release`] was given, or `unknown`.
pub fn release() -> &'static str {
    RELEASE.get().map(String::as_str).unwrap_or("unknown")
}

/// `linux-x86_64`, `macos-aarch64`, `windows-x86_64`: the platform this was
/// built for, as `std::env::consts` names it.
pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The module (executable or shared library) an address is in: its file
/// name and where it is loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    /// `casparcg-client`, `casparcg-client.exe`, `libc.so.6`.
    pub name: String,
    /// The address the module is loaded at.
    pub base: usize,
}

/// The return addresses on this thread's stack, innermost first, at most
/// [`MAX_FRAMES`].
pub fn capture() -> Vec<usize> {
    imp::capture()
}

/// The module `address` is in, if any.
pub fn module_of(address: usize) -> Option<Module> {
    imp::module_of(address)
}

/// The executable this code is linked into.
pub fn this_module() -> Option<Module> {
    module_of(this_module as fn() -> Option<Module> as usize)
}

/// One frame as the block writes it: `#3 name+0x1f` or, outside any module,
/// `#3 0x7f3a2c1fe640`.
pub fn frame_line(index: usize, address: usize, module: Option<&Module>) -> String {
    match module {
        Some(m) => format!("  #{index} {}+0x{:x}", m.name, address.wrapping_sub(m.base)),
        None => format!("  #{index} 0x{address:x}"),
    }
}

/// The header line of a frames block.
pub fn header_line(release: &str, platform: &str, exe: &str) -> String {
    format!("{HEADER} (release {release}, {platform}, exe {exe}):")
}

/// The frames block for `addresses`, as written under a panic's backtrace.
/// Its lines do not start with `[`, so Help > Show Log keeps them with the
/// entry.
pub fn block(addresses: &[usize]) -> String {
    let exe = this_module().map(|m| m.name).unwrap_or_else(|| "?".into());
    let mut text = header_line(release(), &platform(), &exe);
    for (index, &address) in addresses.iter().enumerate() {
        text.push('\n');
        text.push_str(&frame_line(index, address, module_of(address).as_ref()));
    }
    text
}

#[cfg(unix)]
#[allow(unsafe_code)] // the unwinder and dladdr: see docs/unsafe.md
mod imp {
    use super::{Module, MAX_FRAMES};
    use std::ffi::{c_int, c_void, CStr};
    use std::path::Path;

    type Trace = extern "C" fn(*mut c_void, *mut c_void) -> c_int;

    // The unwinder Rust's own backtraces use: libgcc_s on Linux, which std
    // links, and libunwind in libSystem on macOS.
    extern "C" {
        fn _Unwind_Backtrace(trace: Trace, arg: *mut c_void) -> c_int;
        fn _Unwind_GetIP(ctx: *mut c_void) -> usize;
    }

    const NO_REASON: c_int = 0;
    const STOP: c_int = 9;

    extern "C" fn each(ctx: *mut c_void, arg: *mut c_void) -> c_int {
        // SAFETY: `arg` is the `Vec` capture() passed, alive and not
        // otherwise borrowed for the length of the walk.
        let frames = unsafe { &mut *(arg as *mut Vec<usize>) };
        // SAFETY: `ctx` is the context the unwinder passed for this frame.
        let ip = unsafe { _Unwind_GetIP(ctx) };
        if ip != 0 && frames.len() < frames.capacity() {
            frames.push(ip);
        }
        if frames.len() >= MAX_FRAMES {
            STOP
        } else {
            NO_REASON
        }
    }

    pub fn capture() -> Vec<usize> {
        // Allocated before the walk, so `each` never allocates.
        let mut frames: Vec<usize> = Vec::with_capacity(MAX_FRAMES);
        // SAFETY: `each` matches the callback type and only touches `frames`.
        unsafe {
            _Unwind_Backtrace(each, &mut frames as *mut Vec<usize> as *mut c_void);
        }
        frames
    }

    pub fn module_of(address: usize) -> Option<Module> {
        // SAFETY: Dl_info is plain data; dladdr fills it or returns 0.
        let mut info: libc::Dl_info = unsafe { std::mem::zeroed() };
        // SAFETY: dladdr only reads the loader's tables for this address.
        if unsafe { libc::dladdr(address as *const c_void, &mut info) } == 0
            || info.dli_fbase.is_null()
        {
            return None;
        }
        let name = if info.dli_fname.is_null() {
            String::new()
        } else {
            // SAFETY: dladdr gives a NUL-terminated string owned by the loader.
            unsafe { CStr::from_ptr(info.dli_fname) }
                .to_string_lossy()
                .into_owned()
        };
        let name = Path::new(&name)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(name);
        Some(Module {
            name: if name.is_empty() { "?".into() } else { name },
            base: info.dli_fbase as usize,
        })
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // RtlCaptureStackBackTrace and module lookup: see docs/unsafe.md
mod imp {
    use super::{Module, MAX_FRAMES};
    use std::ffi::c_void;
    use std::path::Path;

    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
        GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };

    pub fn capture() -> Vec<usize> {
        let mut frames = [std::ptr::null_mut::<c_void>(); MAX_FRAMES];
        // SAFETY: the buffer holds MAX_FRAMES pointers; the hash is optional.
        let n = unsafe {
            RtlCaptureStackBackTrace(
                0,
                MAX_FRAMES as u32,
                frames.as_mut_ptr(),
                std::ptr::null_mut(),
            )
        };
        frames[..n as usize].iter().map(|p| *p as usize).collect()
    }

    pub fn module_of(address: usize) -> Option<Module> {
        let mut module = std::ptr::null_mut();
        // SAFETY: with FROM_ADDRESS the name argument is an address in the
        // module; UNCHANGED_REFCOUNT leaves nothing to release.
        let ok = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                    | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                address as *const u16,
                &mut module,
            )
        };
        if ok == 0 || module.is_null() {
            return None;
        }
        let mut buffer = [0u16; 1024];
        // SAFETY: the buffer's length is passed with it.
        let len = unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) };
        let path = String::from_utf16_lossy(&buffer[..len as usize]);
        let name = Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(path);
        Some(Module {
            name: if name.is_empty() { "?".into() } else { name },
            base: module as usize,
        })
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    use super::Module;

    pub fn capture() -> Vec<usize> {
        Vec::new()
    }

    pub fn module_of(_address: usize) -> Option<Module> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[inline(never)]
    fn here() -> Vec<usize> {
        capture()
    }

    // difference: log/panic-s-report-ends-frames-module
    #[test]
    fn frames_are_in_this_executable() {
        let frames = here();
        assert!(frames.len() > 2, "{frames:?}");
        let me = this_module().expect("this test is in a module");
        let inside = frames
            .iter()
            .filter(|&&f| module_of(f).as_ref() == Some(&me))
            .count();
        assert!(inside >= 2, "{inside} of {} frames in {me:?}", frames.len());
    }

    // difference: log/panic-s-report-ends-frames-module
    #[test]
    fn block_shape() {
        let me = this_module().unwrap();
        let text = block(&[me.base + 0x1234, 1]);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with(HEADER), "{}", lines[0]);
        assert!(lines[0].contains(&format!("exe {}", me.name)));
        assert!(lines[0].contains(&platform()));
        assert_eq!(lines[1], format!("  #0 {}+0x1234", me.name));
        assert_eq!(lines[2], "  #1 0x1");
        assert!(lines.iter().all(|l| !l.starts_with('[')));
    }
}
