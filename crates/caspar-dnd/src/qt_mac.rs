//! How Qt's macOS plugin names MIME types on an `NSPasteboard`
//! (`qutimimeconverter.mm`, Qt 6.5.3), for drags to and from the C++ client.
//!
//! A MIME type that no other converter knows, which is every client format,
//! goes through `QMacMimeAny`: its pasteboard type is
//! `com.trolltech.anymime.` and the MIME type with each `/` written `--`,
//! and its bytes are the `QMimeData` bytes as they are (one item, the first).
//!
//! `QCocoaDrag::drag` also sets `application/x-qt-mime-type-name` on every
//! drag, which `QMacMimeTypeName` writes as `com.trolltech.qt.MimeTypeName`
//! with the bytes `x-qt-mime-type-name`. That type is the one a Qt window
//! registers for (`-[QNSView registerDragTypes]`): a drag without it, and
//! without any of the standard types, is never offered to a Qt window. So
//! the Rust client writes it too, last, as Qt does.

use crate::DragData;

/// The prefix `QMacMimeAny` puts before a MIME type.
pub const ANY_MIME_PREFIX: &str = "com.trolltech.anymime.";
/// The type every Qt drag carries and every Qt window registers for.
pub const MIME_TYPE_NAME_UTI: &str = "com.trolltech.qt.MimeTypeName";
/// What `QMacMimeTypeName::convertFromMime` writes for it.
pub const MIME_TYPE_NAME_DATA: &[u8] = b"x-qt-mime-type-name";
/// The MIME type Qt hides behind [`MIME_TYPE_NAME_UTI`].
pub const MIME_TYPE_NAME_MIME: &str = "application/x-qt-mime-type-name";

/// `QMacMimeAny::utiForMime`: the pasteboard type for a MIME type, or
/// `None` for the one Qt keeps out of it.
pub fn uti_for_mime(mime: &str) -> Option<String> {
    if mime == MIME_TYPE_NAME_MIME {
        return None;
    }
    Some(format!("{ANY_MIME_PREFIX}{mime}").replace('/', "--"))
}

/// `QMacMimeAny::mimeForUti`: the MIME type a pasteboard type stands for,
/// or `None` when it is not one of Qt's.
pub fn mime_for_uti(uti: &str) -> Option<String> {
    let rest = uti.strip_prefix(ANY_MIME_PREFIX)?;
    if rest.is_empty() {
        return None;
    }
    Some(rest.replace("--", "/"))
}

/// The pasteboard types and bytes a Qt drag of `data` puts on its one
/// pasteboard item, in Qt's order: each format, then the type name.
pub fn pasteboard_item(data: &DragData) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = data
        .formats
        .iter()
        .filter_map(|(mime, bytes)| uti_for_mime(mime).map(|uti| (uti, bytes.clone())))
        .collect();
    out.push((MIME_TYPE_NAME_UTI.to_string(), MIME_TYPE_NAME_DATA.to_vec()));
    out
}

/// The pasteboard types the Rust window registers for: the client formats
/// only. Not Qt's type name, which any Qt drag has: files dragged from a Qt
/// program would then come here and not to winit, which takes them.
pub fn registered_types() -> Vec<String> {
    crate::CLIENT_FORMATS
        .iter()
        .filter_map(|m| uti_for_mime(m))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_formats_have_qts_names() {
        assert_eq!(
            uti_for_mime(crate::RUNDOWN_ITEM).as_deref(),
            Some("com.trolltech.anymime.application--rundown-item")
        );
        assert_eq!(
            uti_for_mime(crate::LIBRARY_DATA_ITEM).as_deref(),
            Some("com.trolltech.anymime.application--library-dataitem")
        );
        assert_eq!(uti_for_mime(MIME_TYPE_NAME_MIME), None);
        for mime in crate::CLIENT_FORMATS {
            assert_eq!(
                mime_for_uti(&uti_for_mime(mime).unwrap()).as_deref(),
                Some(mime)
            );
        }
    }

    #[test]
    fn other_types_are_not_qts() {
        assert_eq!(mime_for_uti(MIME_TYPE_NAME_UTI), None);
        assert_eq!(mime_for_uti("public.utf8-plain-text"), None);
        assert_eq!(mime_for_uti(ANY_MIME_PREFIX), None);
        // Qt's own rule, both ways: a `--` in a MIME type does not survive.
        assert_eq!(
            mime_for_uti("com.trolltech.anymime.text--x--y").as_deref(),
            Some("text/x/y")
        );
    }

    #[test]
    fn a_drag_item_ends_with_the_type_name() {
        let mut data = DragData::new(crate::RUNDOWN_ITEM, "<items/>");
        data.set(crate::RUNDOWN_CLONE, "1");
        let item = pasteboard_item(&data);
        let types: Vec<&str> = item.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            types,
            [
                "com.trolltech.anymime.application--rundown-item",
                "com.trolltech.anymime.application--rundown-clone",
                MIME_TYPE_NAME_UTI,
            ]
        );
        assert_eq!(item[0].1, b"<items/>");
        assert_eq!(item[2].1, MIME_TYPE_NAME_DATA);
        assert_eq!(registered_types().len(), crate::CLIENT_FORMATS.len());
    }
}
