//! Reads the pictures FFmpeg writes to a pipe as a run of PAM images
//! (`-f image2pipe -c:v pam -pix_fmt rgba`): each one carries its own size, so
//! a stream that changes size mid-way is still read correctly.

use super::Frame;
use std::io::{self, BufRead};

/// The next picture, or `None` at a clean end of the stream.
pub fn read_frame(reader: &mut impl BufRead) -> io::Result<Option<Frame>> {
    let mut width = 0u32;
    let mut height = 0u32;
    let mut depth = 0u32;
    let mut maxval = 0u32;
    let mut first = true;

    loop {
        let mut line = Vec::new();
        let read = reader.read_until(b'\n', &mut line)?;
        if read == 0 {
            return if first {
                Ok(None)
            } else {
                Err(bad("the stream ended inside a picture's header"))
            };
        }
        let line = String::from_utf8_lossy(&line);
        let line = line.trim();

        if first {
            if line != "P7" {
                return Err(bad("not a PAM picture"));
            }
            first = false;
            continue;
        }
        if line == "ENDHDR" {
            break;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let number = || {
            value
                .trim()
                .parse::<u32>()
                .map_err(|_| bad("a header value is not a number"))
        };
        match key {
            "WIDTH" => width = number()?,
            "HEIGHT" => height = number()?,
            "DEPTH" => depth = number()?,
            "MAXVAL" => maxval = number()?,
            _ => {}
        }
    }

    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return Err(bad("a picture of impossible size"));
    }
    if depth != 4 || maxval != 255 {
        return Err(bad("not an 8-bit RGBA picture"));
    }

    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    reader.read_exact(&mut rgba)?;
    Ok(Some(Frame {
        width,
        height,
        rgba,
    }))
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, fill: u8) -> Vec<u8> {
        let mut bytes = format!(
            "P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
        )
        .into_bytes();
        bytes.extend(std::iter::repeat_n(fill, (width * height * 4) as usize));
        bytes
    }

    #[test]
    fn pictures_are_read_one_after_another() {
        let mut bytes = picture(4, 2, 7);
        bytes.extend(picture(2, 2, 9));
        let mut reader = io::Cursor::new(bytes);

        let first = read_frame(&mut reader).unwrap().unwrap();
        assert_eq!(
            (first.width, first.height, first.rgba.len(), first.rgba[0]),
            (4, 2, 32, 7)
        );
        let second = read_frame(&mut reader).unwrap().unwrap();
        assert_eq!(
            (second.width, second.height, second.rgba[0]),
            (2, 2, 9),
            "a change of size is followed"
        );
        assert!(
            read_frame(&mut reader).unwrap().is_none(),
            "and the end is an end, not an error"
        );
    }

    #[test]
    fn a_cut_off_or_foreign_stream_is_an_error() {
        let mut bytes = picture(4, 2, 7);
        bytes.truncate(bytes.len() - 5);
        assert!(
            read_frame(&mut io::Cursor::new(bytes)).is_err(),
            "a picture cut short"
        );
        assert!(
            read_frame(&mut io::Cursor::new(b"P6\n4 2\n255\n".to_vec())).is_err(),
            "another format"
        );
        assert!(read_frame(&mut io::Cursor::new(
            b"P7\nWIDTH 99999\nHEIGHT 2\nDEPTH 4\nMAXVAL 255\nENDHDR\n".to_vec()
        ))
        .is_err());
    }
}
