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
const RECT: u32 = 19;
const SIZE: u32 = 21;
const POINT: u32 = 25;
const FLOAT: u32 = 135;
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
            // A Qt_4_0 stream ignores floatingPointPrecision: four bytes.
            out.extend(FLOAT.to_be_bytes());
            out.extend(f.to_be_bytes());
        }
        Value::Rect {
            x,
            y,
            width,
            height,
        } => {
            // QRect streams its edges: left, top, right, bottom.
            out.extend(RECT.to_be_bytes());
            out.extend(x.to_be_bytes());
            out.extend(y.to_be_bytes());
            out.extend(x.wrapping_add(*width).wrapping_sub(1).to_be_bytes());
            out.extend(y.wrapping_add(*height).wrapping_sub(1).to_be_bytes());
        }
        Value::Size { width, height } => {
            out.extend(SIZE.to_be_bytes());
            out.extend(width.to_be_bytes());
            out.extend(height.to_be_bytes());
        }
        Value::Point { x, y } => {
            out.extend(POINT.to_be_bytes());
            out.extend(x.to_be_bytes());
            out.extend(y.to_be_bytes());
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
        // A DateTime is kept as its @DateTime(...) payload, which is not
        // the form a QVariant streams; stream it as its text.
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

/// `QDataStream >> QVariant` with version `Qt_4_0`, as Qt 6.4 reads it,
/// including what it makes of a damaged payload (checked against Qt by
/// `tests/differential_formats.rs`):
///
/// - a number, rect, size or point cut short reads its missing bytes as 0;
/// - a string or byte array cut short (or a string of odd length) is empty;
/// - a list or map holding any error is empty, and so is every list or map
///   around it;
/// - a type id Qt does not know gives an invalid value.
///
/// A type Qt knows but this crate does not decode (a `QDateTime`, `QUrl`,
/// `QColor`...) keeps the whole payload as [`Value::Opaque`], so it is
/// written back unchanged.
pub fn decode(raw: &[u8]) -> Value {
    let mut reader = Reader {
        data: raw,
        pos: 0,
        status: Status::Ok,
    };
    match reader.variant() {
        Ok(v) => v,
        Err(KeepOpaque) => Value::Opaque(raw.to_vec()),
    }
}

/// `QDataStream::Status`, as far as reading goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Ok,
    ReadPastEnd,
    ReadCorruptData,
}

/// The payload holds a type this crate does not decode.
struct KeepOpaque;

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    status: Status,
}

/// Type ids (after Qt's Qt_4_0 mapping) that Qt 6.4 can stream but this
/// crate does not decode: QtCore's other types, QtGui's (64-86 in a Qt 4
/// stream; the client links QtGui) and user types (127).
fn known_to_qt(id: u32) -> bool {
    matches!(
        id,
        7 | 13..=18 | 20 | 22..=24 | 26 | 28..=37 | 39..=42 | 44..=58 | 64..=86 | 127
    )
}

impl Reader<'_> {
    /// `QDataStream::setStatus`: the first error sticks.
    fn fail(&mut self, status: Status) {
        if self.status == Status::Ok {
            self.status = status;
        }
    }

    /// `readRawData`: what is there; short reads set `ReadPastEnd`.
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let available = self.data.len() - self.pos;
        if available < n {
            self.pos = self.data.len();
            self.fail(Status::ReadPastEnd);
            return None;
        }
        let slice = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Some(slice)
    }

    fn u8(&mut self) -> u8 {
        self.take(1).map_or(0, |b| b[0])
    }

    fn u32(&mut self) -> u32 {
        self.take(4)
            .map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap()))
    }

    fn u64(&mut self) -> u64 {
        self.take(8)
            .map_or(0, |b| u64::from_be_bytes(b.try_into().unwrap()))
    }

    fn string(&mut self) -> String {
        let len = self.u32();
        if len == 0xffff_ffff || len == 0 {
            return String::new();
        }
        if len & 1 != 0 {
            self.fail(Status::ReadCorruptData);
            return String::new();
        }
        let Some(bytes) = self.take(len as usize) else {
            return String::new();
        };
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    }

    fn byte_array(&mut self) -> Vec<u8> {
        let len = self.u32();
        if len == 0xffff_ffff {
            return Vec::new();
        }
        self.take(len as usize)
            .map(<[u8]>::to_vec)
            .unwrap_or_default()
    }

    /// `readArrayBasedContainer` / `readAssociativeContainer`: the status is
    /// reset for the container's own reads (`StreamStateSaver`), any error
    /// empties it, and an earlier error is put back afterwards.
    fn container<T>(
        &mut self,
        mut item: impl FnMut(&mut Self) -> Result<T, KeepOpaque>,
    ) -> Result<Vec<T>, KeepOpaque> {
        let old = std::mem::replace(&mut self.status, Status::Ok);
        let n = self.u32();
        let mut out = Vec::new();
        for _ in 0..n {
            let t = item(self)?;
            if self.status != Status::Ok {
                out.clear();
                break;
            }
            out.push(t);
        }
        if old != Status::Ok {
            self.status = old;
        }
        Ok(out)
    }

    fn variant(&mut self) -> Result<Value, KeepOpaque> {
        let mut id = self.u32();
        // QVariant::load's mapping of Qt 4 ids (Float is 135 in the stream).
        if id >= 128 {
            id -= 97;
        }
        if known_to_qt(id) {
            return Err(KeepOpaque);
        }
        Ok(match id {
            // An invalid QVariant is followed by a null QString. Qt reads a type
            // id it has never heard of the same way (measured: the stream stays
            // usable, so a list around it keeps its other items).
            INVALID => {
                self.string();
                Value::Invalid
            }
            BOOL => Value::Bool(self.u8() != 0),
            INT => Value::Int(self.u32() as i32),
            UINT => Value::UInt(self.u32()),
            LONGLONG => Value::LongLong(self.u64() as i64),
            ULONGLONG => Value::ULongLong(self.u64()),
            DOUBLE => Value::Double(f64::from_bits(self.u64())),
            38 => Value::Float(f32::from_bits(self.u32())),
            STRING => Value::String(self.string()),
            BYTEARRAY => Value::ByteArray(self.byte_array()),
            STRINGLIST => Value::StringList(self.container(|r| Ok(r.string()))?),
            LIST => Value::List(self.container(|r| r.variant())?),
            MAP => {
                let pairs = self.container(|r| {
                    let k = r.string();
                    Ok((k, r.variant()?))
                })?;
                // QMap::insert: a later duplicate key wins.
                Value::Map(pairs.into_iter().collect::<BTreeMap<_, _>>())
            }
            RECT => {
                let (x, y) = (self.u32() as i32, self.u32() as i32);
                let (right, bottom) = (self.u32() as i32, self.u32() as i32);
                Value::Rect {
                    x,
                    y,
                    width: right.wrapping_sub(x).wrapping_add(1),
                    height: bottom.wrapping_sub(y).wrapping_add(1),
                }
            }
            SIZE => Value::Size {
                width: self.u32() as i32,
                height: self.u32() as i32,
            },
            POINT => Value::Point {
                x: self.u32() as i32,
                y: self.u32() as i32,
            },
            _ => {
                self.string();
                Value::Invalid
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // What Qt 6.4 reads from each payload (QDataStream Qt_4_0, >> QVariant).
    #[test]
    fn damaged_payloads_read_as_qt_reads_them() {
        let int42 = b"\0\0\0\x02\0\0\0*";
        let cases: &[(&[u8], Value)] = &[
            (b"", Value::Invalid),
            (b"\0\0\0\x06\x03\xf0", Value::Double(0.0)),
            (b"\0\0\0\x02\x01", Value::Int(0)),
            (b"\0\0\0\x01", Value::Bool(false)),
            (b"\0\0\0\x0a\0\0\0\x03\0a\0", Value::String(String::new())),
            (b"\0\0\0\x0a\0\0\0\x04\0a", Value::String(String::new())),
            (b"\0\0\0\x0c\0\0\0\x05ab", Value::ByteArray(Vec::new())),
            (
                b"\0\0\0\x09\0\0\0\x03\0\0\0\x02\0\0\0\x01",
                Value::List(Vec::new()),
            ),
            (
                b"\0\0\0\x0b\0\0\0\x02\0\0\0\x02\0a",
                Value::StringList(Vec::new()),
            ),
            (b"garbage", Value::Invalid),
            (
                b"\0\0\0\x13\0\0\0\x01",
                Value::Rect {
                    x: 1,
                    y: 0,
                    width: 0,
                    height: 1,
                },
            ),
            (b"\0\0\0\x87\x3d\xcc\xcc\xcd", Value::Float(0.1)),
        ];
        for (raw, want) in cases {
            assert_eq!(&decode(raw), want, "{raw:?}");
        }
        // A type id Qt does not know reads like an invalid value and leaves
        // the rest of the list readable.
        let mut list = b"\0\0\0\x09\0\0\0\x02\0\0\0\x1b\0\0\0\0".to_vec();
        list.extend(int42);
        assert_eq!(
            decode(&list),
            Value::List(vec![Value::Invalid, Value::Int(42)])
        );
        // An error inside a nested list empties the lists around it.
        let mut nested = b"\0\0\0\x09\0\0\0\x02".to_vec();
        nested.extend(int42);
        nested.extend(b"\0\0\0\x09\0\0\0\x01\0\0\0\x02\0\0");
        assert_eq!(decode(&nested), Value::List(Vec::new()));
        // A type Qt knows and this crate does not is kept whole.
        let date_time = b"\0\0\0\x10\0%\x8a\xc7\x01\xa3\xd7\x80\x01";
        assert_eq!(decode(date_time), Value::Opaque(date_time.to_vec()));
    }

    #[test]
    fn rect_size_point_and_float_stream_as_qt_writes_them() {
        let rect = Value::Rect {
            x: 1,
            y: -2,
            width: 300,
            height: 400,
        };
        assert_eq!(
            encode(&rect),
            b"\0\0\0\x13\0\0\0\x01\xff\xff\xff\xfe\0\0\x01\x2c\0\0\x01\x8d"
        );
        assert_eq!(decode(&encode(&rect)), rect);
        let point = Value::Point { x: -340, y: 950 };
        assert_eq!(encode(&point), b"\0\0\0\x19\xff\xff\xfe\xac\0\0\x03\xb6");
        assert_eq!(encode(&Value::Float(0.1)), b"\0\0\0\x87\x3d\xcc\xcc\xcd");
        let size = Value::Size {
            width: 1920,
            height: 1080,
        };
        assert_eq!(decode(&encode(&size)), size);
    }
}
