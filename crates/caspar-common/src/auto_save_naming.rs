//! `Common/AutoSaveNaming.h`: the two pure decisions auto-save makes about
//! names.
//!
//! Both of these handle a string that came from outside: the path a rundown
//! was opened from, and the first line of a file on disk. Neither may produce
//! something that walks out of the recovery folder.

/// The marker the writer puts in front of a recovery copy, carrying the path
/// of the rundown it was made for. It goes inside the file rather than in its
/// name so a filename never has to encode a path.
pub fn marker() -> &'static [u8] {
    b"<!-- casparcg-client autosave of: "
}

/// The filename stem a recovery copy gets for a rundown at this path.
pub fn stem_for(active_rundown: &str) -> String {
    // A rundown that was never saved has no name to borrow, so it gets one
    // rather than colliding with the next unnamed one.
    let stem = if active_rundown.is_empty() {
        "Untitled"
    } else {
        qtcompat::file_info::complete_base_name(active_rundown)
    };

    // Whitelist rather than strip. The input is an arbitrary path, and the
    // result reaches a filesystem call, so it must be unable to carry a
    // separator, a drive letter, or the dots that climb out of a folder.
    //
    // The original looks at UTF-16 code units: a character outside the BMP is
    // two units, neither of them a letter, so it becomes two underscores.
    let mut safe = String::with_capacity(stem.len());
    for c in stem.chars() {
        if c.len_utf16() == 2 {
            safe.push_str("__");
        } else if qtcompat::qchar::is_letter_or_number(c) || c == '-' || c == '_' || c == ' ' {
            safe.push(c);
        } else {
            safe.push('_');
        }
    }

    // QString::trimmed(); only a space can be left at either end.
    let safe = safe.trim();
    if safe.is_empty() {
        "Untitled".to_string()
    } else {
        safe.to_string()
    }
}

/// The marker line the writer puts first in a recovery copy: the original
/// path, percent-encoded so a path containing `-->` or a newline cannot end
/// the comment early or spill onto the next line.
pub fn marker_line_for(original: &str) -> Vec<u8> {
    let mut line = marker().to_vec();
    line.extend_from_slice(&qtcompat::percent::to_percent_encoding(original.as_bytes()));
    line.extend_from_slice(b" -->");
    line
}

/// Reads the original path back out of a recovery file's first line.
///
/// `None` when the line is not a marker at all (Qt's null string), and
/// `Some("")` when the rundown genuinely had no file of its own - the restore
/// prompt tells those two apart.
pub fn original_path_from_line(first_line: &[u8]) -> Option<String> {
    let prefix = marker();

    if !first_line.starts_with(prefix) {
        return None;
    }

    let end = first_line
        .windows(4)
        .rposition(|window| window == b" -->")?;
    if end < prefix.len() {
        return None;
    }

    let encoded = &first_line[prefix.len()..end];
    Some(qtcompat::from_utf8(
        &qtcompat::percent::from_percent_encoding(encoded),
    ))
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-autosave.cpp`: naming a recovery copy, and
    //! reading back what it was a copy of.
    //!
    //! Auto-save writes a file per rundown with unsaved changes into one
    //! folder. Two strings decide where it lands and what it means, and both
    //! come from outside the program: the path the rundown was opened from,
    //! and the first line of a file found on disk at the next launch.
    //!
    //! The path is the dangerous one. It becomes a filename, so anything that
    //! survives into it can walk out of the recovery folder. The marker is the
    //! awkward one: it has to survive a path containing the `-->` that ends an
    //! XML comment, a newline, and non-ASCII characters, which is why it is
    //! percent-encoded rather than written raw.

    use super::*;

    fn same(actual: &str, wanted: &str, what: &str) {
        assert!(
            actual == wanted,
            "{what}  (wanted \"{wanted}\", got \"{actual}\")"
        );
    }

    /// `QDir::cleanPath` for the absolute, forward-slash paths the test builds.
    fn clean_path(path: &str) -> String {
        let mut parts: Vec<&str> = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                other => parts.push(other),
            }
        }
        format!("/{}", parts.join("/"))
    }

    #[test]
    fn names_a_rundown_after_its_file() {
        same(
            &stem_for("C:/shows/Tonight.xml"),
            "Tonight",
            "an ordinary Windows path keeps its name",
        );
        same(
            &stem_for("/home/op/late show.xml"),
            "late show",
            "a space in a name is kept, because a filename may hold one",
        );
        same(
            &stem_for("C:/shows/Show-2_final.xml"),
            "Show-2_final",
            "dashes and underscores are kept",
        );
        same(
            &stem_for(""),
            "Untitled",
            "a rundown with no file gets a name of its own",
        );
    }

    #[test]
    fn a_stem_can_never_leave_the_folder() {
        // Each of these is something a path could actually be. The question is
        // not whether the name looks tidy afterwards, it is whether joining it
        // to the recovery folder can ever land outside the recovery folder.
        //
        // The C++ list's "rundown.xml\0hidden.exe" is a C string literal that
        // ends at the NUL, so it is "rundown.xml" there; both are tried here.
        let paths = [
            "../../evil.xml",
            "..\\..\\evil.xml",
            "C:/Windows/System32/evil.xml",
            "/etc/passwd",
            "....//....//x.xml",
            "a:b:c.xml",
            "%2e%2e%2fevil.xml",
            "rundown.xml",
            "rundown.xml\0hidden.exe",
            "  ..  ",
            "....",
        ];

        for path in paths {
            let stem = stem_for(path);

            assert!(
                !stem.contains('/'),
                "no slash survives \"{path}\" (got \"{stem}\")"
            );
            assert!(
                !stem.contains('\\'),
                "no backslash survives \"{path}\" (got \"{stem}\")"
            );
            assert!(
                !stem.contains(':'),
                "no colon survives \"{path}\" (got \"{stem}\")"
            );
            assert!(
                !stem.contains('.'),
                "no dot survives \"{path}\" (got \"{stem}\")"
            );
            assert!(
                !stem.contains('%'),
                "no percent survives \"{path}\" (got \"{stem}\")"
            );
            assert!(!stem.is_empty(), "\"{path}\" still produced a usable name");

            // The claim that actually matters, stated the way the writer uses it.
            let joined = clean_path(&format!("/recovery/{stem}.xml"));
            assert!(
                joined.starts_with("/recovery/") && joined.matches('/').count() == 2,
                "\"{path}\" stayed inside the folder (landed at \"{joined}\")"
            );
        }
    }

    #[test]
    fn a_path_of_nothing_usable_still_gets_a_name() {
        // completeBaseName() of "...." is empty and every character of ".." is
        // rejected, so without the fallback these would produce an empty
        // filename and the write would fail rather than land anywhere. Nothing
        // is lost by naming them, because the real path travels inside the file.
        assert!(
            !stem_for("C:/shows/....xml").is_empty(),
            "a name of only dots still gets a filename"
        );
        assert!(
            !stem_for("///").is_empty(),
            "a path of only separators still gets a filename"
        );
        assert!(
            !stem_for("!!!.xml").is_empty(),
            "a name of only punctuation still gets a filename"
        );
    }

    #[test]
    fn the_original_path_survives_the_round_trip() {
        let paths = [
            "C:/shows/Tonight.xml",
            "/home/op/late show.xml",
            "\\\\SERVER\\CasparCG\\rundowns\\Show.xml",
            "C:/shows/late \u{e9}dition/Tonight.xml",
            "C:/shows/weird -- name.xml",
        ];

        for original in paths {
            same(
                original_path_from_line(&marker_line_for(original))
                    .as_deref()
                    .unwrap_or("<null>"),
                original,
                &format!("\"{original}\" came back unchanged"),
            );
        }
    }

    #[test]
    fn a_path_that_could_end_the_comment_early_does_not() {
        // "-->" inside the path is the case that breaks a marker written raw:
        // the parser would stop at the first one and hand back a truncated
        // path, and the XML after it would be inside the comment.
        let original = "C:/shows/a-->b/Tonight.xml";
        let line = marker_line_for(original);

        assert!(
            !line.windows(4).any(|window| window == b"-->b"),
            "the encoded marker does not carry a raw \"-->\" from the path"
        );
        same(
            original_path_from_line(&line)
                .as_deref()
                .unwrap_or("<null>"),
            original,
            "a path containing \"-->\" survives the round trip",
        );

        // A newline in a path would otherwise push the rest onto a second
        // line, and the reader only ever reads the first one.
        let with_newline = "C:/shows/one\ntwo.xml";
        let newline_line = marker_line_for(with_newline);
        assert!(
            !newline_line.contains(&b'\n'),
            "the encoded marker is a single line even for a path containing one"
        );
        same(
            original_path_from_line(&newline_line)
                .as_deref()
                .unwrap_or("<null>"),
            with_newline,
            "a path containing a newline survives the round trip",
        );
    }

    #[test]
    fn an_unsaved_rundown_is_told_apart_from_a_non_marker() {
        // These two are different answers and the restore prompt acts on the
        // difference: one says "this rundown was never saved", the other says
        // "this file is not a recovery copy at all".
        same(
            original_path_from_line(&marker_line_for(""))
                .as_deref()
                .unwrap_or("<null>"),
            "",
            "a rundown that never had a file reports an empty path",
        );
        assert!(
            original_path_from_line(&marker_line_for("")).is_some(),
            "an empty original path is empty but not null"
        );

        assert!(
            original_path_from_line(b"<?xml version=\"1.0\"?>").is_none(),
            "a plain rundown is not mistaken for a recovery copy"
        );
        assert!(
            original_path_from_line(b"").is_none(),
            "an empty line is not mistaken for a recovery copy"
        );
        assert!(
            original_path_from_line(b"<!-- something else -->").is_none(),
            "another comment is not mistaken for a recovery copy"
        );
    }

    #[test]
    fn a_truncated_marker_is_refused_rather_than_guessed() {
        // A crash mid-write can leave a partial line. Better a null answer,
        // which the caller treats as "not a recovery copy", than a half-decoded
        // path.
        assert!(
            original_path_from_line(marker()).is_none(),
            "a marker with nothing after it is refused"
        );
        let mut no_terminator = marker().to_vec();
        no_terminator.extend_from_slice(b"C%3A%2Fshows");
        assert!(
            original_path_from_line(&no_terminator).is_none(),
            "a marker with no terminator is refused"
        );
    }
}
