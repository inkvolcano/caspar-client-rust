//! The `QDataStream` (version `Qt_4_0`) form of a `QVariant`, which QSettings
//! writes inside `@Variant(...)` for lists of one item and for maps.
//!
//! Only the types QSettings users here put in such values are decoded; anything
//! else is kept as [`Value::Opaque`] and written back unchanged.

use std::collections::BTreeMap;

use crate::value::Value;

// QMetaType ids, unchanged in streams of version Qt_4_0 for these core types.
const BOOL: u32 = 1;
const INT: u32 = 2;
const UINT: u32 = 3;
const LONGLONG: u32 = 4;
const ULONGLONG: u32 = 5;
const DOUBLE: u32 = 6;
const MAP: u32 = 8;
const LIST: u32 = 9;
const STRING: u32 = 10;
const STRINGLIST: u32 = 11;
const BYTEARRAY: u32 = 12;
const INVALID: u32 = 0;

/// `QDataStream << QVariant` with version `Qt_4_0` (no is-null byte).
pub fn encode(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    write_variant(&mut out, value);
    out
}

fn write_variant(out: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Invalid => {
            out.extend(INVALID.to_be_bytes());
            // An invalid QVariant streams a null QString after its id.
            write_string(out, None);
        }
        Value::Bool(b) => {
            out.extend(BOOL.to_be_bytes());
            out.push(*b as u8);
        }
        Value::Int(i) => {
            out.extend(INT.to_be_bytes());
            out.extend(i.to_be_bytes());
        }
        Value::UInt(i) => {
            out.extend(UINT.to_be_bytes());
            out.extend(i.to_be_bytes());
        }
        Value::LongLong(i) => {
            out.extend(LONGLONG.to_be_bytes());
            out.extend(i.to_be_bytes());
        }
        Value::ULongLong(i) => {
            out.extend(ULONGLONG.to_be_bytes());
            out.extend(i.to_be_bytes());
        }
        Value::Double(d) => {
            out.extend(DOUBLE.to_be_bytes());
            out.extend(d.to_be_bytes());
        }
        Value::Float(f) => {
            out.extend(DOUBLE.to_be_bytes());
            out.extend((*f as f64).to_be_bytes());
        }
        Value::String(s) => {
            out.extend(STRING.to_be_bytes());
            write_string(out, Some(s));
        }
        Value::ByteArray(b) => {
            out.extend(BYTEARRAY.to_be_bytes());
            out.extend((b.len() as u32).to_be_bytes());
            out.extend(b);
        }
        Value::StringList(l) => {
            out.extend(STRINGLIST.to_be_bytes());
            out.extend((l.len() as u32).to_be_bytes());
            for s in l {
                write_string(out, Some(s));
            }
        }
        Value::List(l) => {
            out.extend(LIST.to_be_bytes());
            out.extend((l.len() as u32).to_be_bytes());
            for v in l {
                write_variant(out, v);
            }
        }
        Value::Map(m) => {
            out.extend(MAP.to_be_bytes());
            out.extend((m.len() as u32).to_be_bytes());
            for (k, v) in sorted(m) {
                write_string(out, Some(k));
                write_variant(out, v);
            }
        }
        Value::Opaque(raw) => out.extend(raw),
        // Rect, Size, Point and DateTime have their own text forms and never
        // reach a stream from QSettings; stream them as their text.
        other => {
            out.extend(STRING.to_be_bytes());
            write_string(out, Some(&crate::value::variant_to_string(other)));
        }
    }
}

/// QMap order: keys by UTF-16 code unit, not by Rust's `str` order.
pub(crate) fn sorted(m: &BTreeMap<String, Value>) -> Vec<(&String, &Value)> {
    let mut v: Vec<_> = m.iter().collect();
    v.sort_by(|a, b| qtcompat::compare_utf16(a.0, b.0));
    v
}

/// An empty string is streamed as a null `QString` (length `0xffffffff`),
/// which is what `QString()` - the empty string Qt code passes almost always -
/// produces. This crate has no separate null string.
fn write_string(out: &mut Vec<u8>, s: Option<&str>) {
    match s.filter(|s| !s.is_empty()) {
        None => out.extend(0xffff_ffffu32.to_be_bytes()),
        Some(s) => {
            let units: Vec<u16> = s.encode_utf16().collect();
            out.extend(((units.len() * 2) as u32).to_be_bytes());
            for u in units {
                out.extend(u.to_be_bytes());
            }
        }
    }
}

/// `QDataStream >> QVariant` with version `Qt_4_0`.
pub fn decode(raw: &[u8]) -> Value {
    let mut reader = Reader { data: raw, pos: 0 };
    match reader.variant() {
        Some(v) => v,
        None => Value::Opaque(raw.to_vec()),
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let end = self.pos.checked_add(n)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_be_bytes(self.take(8)?.try_into().ok()?))
    }

    fn string(&mut self) -> Option<String> {
        let len = self.u32()?;
        if len == 0xffff_ffff {
            return Some(String::new());
        }
        let bytes = self.take(len as usize)?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        Some(String::from_utf16_lossy(&units))
    }

    fn variant(&mut self) -> Option<Value> {
        let id = self.u32()?;
        Some(match id {
            INVALID => {
                self.string()?;
                Value::Invalid
            }
            BOOL => Value::Bool(self.take(1)?[0] != 0),
            INT => Value::Int(self.u32()? as i32),
            UINT => Value::UInt(self.u32()?),
            LONGLONG => Value::LongLong(self.u64()? as i64),
            ULONGLONG => Value::ULongLong(self.u64()?),
            DOUBLE => Value::Double(f64::from_bits(self.u64()?)),
            STRING => Value::String(self.string()?),
            BYTEARRAY => {
                let len = self.u32()?;
                if len == 0xffff_ffff {
                    Value::ByteArray(Vec::new())
                } else {
                    Value::ByteArray(self.take(len as usize)?.to_vec())
                }
            }
            STRINGLIST => {
                let n = self.u32()?;
                let mut l = Vec::new();
                for _ in 0..n {
                    l.push(self.string()?);
                }
                Value::StringList(l)
            }
            LIST => {
                let n = self.u32()?;
                let mut l = Vec::new();
                for _ in 0..n {
                    l.push(self.variant()?);
                }
                Value::List(l)
            }
            MAP => {
                let n = self.u32()?;
                let mut m = BTreeMap::new();
                for _ in 0..n {
                    let k = self.string()?;
                    let v = self.variant()?;
                    m.insert(k, v);
                }
                Value::Map(m)
            }
            _ => return None,
        })
    }
}
