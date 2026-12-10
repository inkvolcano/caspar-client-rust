//! Ported from `tools/test-mediacheck.cpp`, check for check, with its wording.
//!
//! The whole value of this warning is that it is trustworthy, so the
//! interesting cases are the ones where the honest answer is "I cannot tell".

use super::*;

fn evidence(in_library: bool, library_usable: bool, on_disk: bool, path_usable: bool) -> Evidence {
    Evidence {
        in_library,
        library_usable,
        on_disk,
        path_usable,
    }
}

#[test]
fn only_items_that_name_a_file_are_checked() {
    assert!(type_uses_media("MOVIE"), "a movie names a file");
    assert!(type_uses_media("STILL"), "so does a still");
    assert!(type_uses_media("AUDIO"), "and audio");
    assert!(type_uses_media("TEMPLATE"), "and a template");
    assert!(type_uses_media("IMAGESCROLLER"), "and an image scroller");

    assert!(
        !type_uses_media("COMMANDGATEWAY"),
        "a gateway names no file"
    );
    assert!(!type_uses_media("GROUP"), "nor does a group");
    assert!(!type_uses_media("SHELLCOMMAND"), "nor a shell command");
    assert!(!type_uses_media("PLAYOUTCOMMAND"), "nor a playout command");
    assert!(!type_uses_media(""), "nor an item with no type at all");

    assert_eq!(
        verdict_for(
            "COMMANDGATEWAY",
            "anything",
            &evidence(false, true, false, true)
        ),
        Verdict::NotApplicable,
        "a gateway is never checked, whatever the evidence says"
    );
}

#[test]
fn an_empty_name_is_unfinished_rather_than_broken() {
    assert_eq!(
        verdict_for("MOVIE", "", &evidence(false, true, false, true)),
        Verdict::NotApplicable,
        "an empty name is not a broken item"
    );
    assert_eq!(
        verdict_for("MOVIE", "   ", &evidence(false, true, false, true)),
        Verdict::NotApplicable,
        "and neither is a name of only spaces"
    );
}

#[test]
fn either_source_vouching_is_enough() {
    assert_eq!(
        verdict_for("MOVIE", "opener", &evidence(true, true, true, true)),
        Verdict::Present,
        "both sources agree it is there"
    );
    assert_eq!(
        verdict_for("MOVIE", "opener", &evidence(false, true, true, true)),
        Verdict::Present,
        "on disk but not in the library is still present"
    );
    assert_eq!(
        verdict_for("MOVIE", "opener", &evidence(true, true, false, true)),
        Verdict::Present,
        "in the library but not on this disk is still present"
    );
}

#[test]
fn missing_is_only_claimed_when_something_could_have_known() {
    assert_eq!(
        verdict_for(
            "MOVIE",
            "renamed-last-week",
            &evidence(false, true, false, true)
        ),
        Verdict::Missing,
        "both sources looked and neither found it"
    );
    assert_eq!(
        verdict_for("MOVIE", "gone", &evidence(false, true, false, false)),
        Verdict::Missing,
        "the library alone is enough to say missing"
    );
    assert_eq!(
        verdict_for("MOVIE", "gone", &evidence(false, false, false, true)),
        Verdict::Missing,
        "a readable folder alone is enough to say missing"
    );
}

#[test]
fn nothing_is_claimed_when_nothing_could_have_known() {
    assert_eq!(
        verdict_for("MOVIE", "opener", &evidence(false, false, false, false)),
        Verdict::Unknown,
        "no library and no usable path claims nothing"
    );
    assert_eq!(
        verdict_for("TEMPLATE", "l3rd", &evidence(false, false, false, false)),
        Verdict::Unknown,
        "an unusable path is not evidence of absence"
    );
    assert!(
        verdict_for("MOVIE", "opener", &evidence(false, false, false, false)) != Verdict::Missing,
        "and it is certainly not reported as missing"
    );
}

#[test]
fn templates_are_looked_up_under_the_template_path() {
    assert!(
        type_uses_template_path("TEMPLATE"),
        "a template uses the template path"
    );
    assert!(
        !type_uses_template_path("MOVIE"),
        "a movie uses the media path"
    );
    assert!(!type_uses_template_path("STILL"), "and so does a still");
    assert!(!type_uses_template_path("AUDIO"), "and audio");
    assert!(
        !type_uses_template_path("IMAGESCROLLER"),
        "and an image scroller"
    );
}

#[test]
fn each_type_is_tried_against_its_own_extensions() {
    assert!(
        extensions_for("TEMPLATE").contains(&".html"),
        "a template tries .html"
    );
    assert!(
        extensions_for("AUDIO").contains(&".wav"),
        "audio tries .wav"
    );
    assert!(extensions_for("AUDIO").contains(&".mp3"), "and .mp3");
    assert!(
        extensions_for("STILL").contains(&".png"),
        "a still tries .png"
    );
    assert!(
        extensions_for("IMAGESCROLLER").contains(&".png"),
        "so does a scroller"
    );
    assert!(
        extensions_for("MOVIE").contains(&".mov"),
        "a movie tries .mov"
    );
    assert!(extensions_for("MOVIE").contains(&".mp4"), "and .mp4");

    assert!(
        !extensions_for("MOVIE").contains(&".html"),
        "a movie does not try .html"
    );
    assert!(
        !extensions_for("TEMPLATE").contains(&".mov"),
        "a template does not try .mov"
    );
    assert!(
        !extensions_for("STILL").contains(&".wav"),
        "a still does not try .wav"
    );

    for kind in ["MOVIE", "STILL", "AUDIO", "TEMPLATE", "IMAGESCROLLER"] {
        assert!(
            !extensions_for(kind).is_empty(),
            "{kind} has extensions to try"
        );
    }
}

#[test]
fn the_explanation_says_which_sources_looked() {
    let both = explain("MOVIE", "opener", &evidence(false, true, false, true));
    assert!(both.contains("opener"), "the name is in the explanation");
    assert!(both.contains("library"), "and the library is mentioned");
    assert!(both.contains("path"), "and the path");

    let library_only = explain("MOVIE", "opener", &evidence(false, true, false, false));
    assert!(
        library_only.contains("No media path"),
        "when only the library looked, it says the disk was not checked"
    );

    let disk_only = explain("MOVIE", "opener", &evidence(false, false, false, true));
    assert!(
        disk_only.contains("library is empty"),
        "when only the disk looked, it says the library was not checked"
    );

    assert!(
        explain("MOVIE", "opener", &evidence(true, true, true, true)).is_empty(),
        "a present item has no explanation"
    );
    assert!(
        explain("MOVIE", "opener", &evidence(false, false, false, false)).is_empty(),
        "and neither does an unknown one"
    );
    assert!(
        explain("GROUP", "opener", &evidence(false, true, false, true)).is_empty(),
        "and neither does a type that names no file"
    );
}

#[test]
fn the_disk_is_not_asked_what_the_library_already_answered() {
    let mut combinations = 0;
    let mut independent = 0;
    for kind in ["MOVIE", "STILL", "AUDIO", "TEMPLATE", "IMAGESCROLLER"] {
        for library_usable in [false, true] {
            for path_usable in [false, true] {
                let found = evidence(true, library_usable, true, path_usable);
                let not_found = Evidence {
                    on_disk: false,
                    ..found
                };
                combinations += 1;
                if verdict_for(kind, "CLIP", &found) == verdict_for(kind, "CLIP", &not_found)
                    && explain(kind, "CLIP", &found) == explain(kind, "CLIP", &not_found)
                {
                    independent += 1;
                }
            }
        }
    }
    assert!(
        independent == combinations,
        "with the item in the Library, the verdict and its explanation ignore the disk ({independent} of {combinations})"
    );

    let in_library = Evidence {
        in_library: true,
        ..Evidence::default()
    };
    assert!(!disk_decides(&in_library), "so the scanner does not look");
    assert!(
        disk_decides(&Evidence::default()),
        "and it still looks for an item the Library does not have"
    );
}

#[test]
fn the_explanation_text_is_the_originals() {
    // The whole string, as the C++ builds it, so the dialog reads the same.
    assert_eq!(
        explain("MOVIE", " opener ", &evidence(false, true, false, true)),
        "\"opener\" was not found.\n\nIt is not in the server's library, and no file of that name is under the configured path."
    );
}
