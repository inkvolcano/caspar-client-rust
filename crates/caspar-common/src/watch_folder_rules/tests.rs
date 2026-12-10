//! Ported from `tools/test-watchfolder.cpp`, check for check, with its
//! wording: what is in the folder, what is new to the group, what has gone.

use super::*;

fn media(name: &str, kind: &str) -> Media {
    Media {
        name: name.into(),
        kind: kind.into(),
        timecode: String::new(),
    }
}

fn names(list: &[Media]) -> String {
    list.iter()
        .map(|m| m.name.as_str())
        .collect::<Vec<_>>()
        .join(",")
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn folders() {
    assert_eq!(
        normalise_folder(" incoming\\ "),
        "INCOMING",
        "a folder however it was typed"
    );
    assert_eq!(
        normalise_folder("/Incoming/Today/"),
        "INCOMING/TODAY",
        "leading and trailing slashes go, nesting stays"
    );
    assert_eq!(normalise_folder(""), "", "no folder");

    assert!(
        in_folder("INCOMING/CLIP", "incoming"),
        "a file in the folder"
    );
    assert!(
        in_folder("INCOMING/TODAY/CLIP", "INCOMING"),
        "and in a folder inside it"
    );
    assert!(
        !in_folder("INCOMINGS/CLIP", "INCOMING"),
        "not a folder that only starts the same"
    );
    assert!(!in_folder("CLIP", "INCOMING"), "not a file outside it");
    assert!(
        !in_folder("INCOMING/CLIP", ""),
        "no folder watches nothing (not the whole server)"
    );
}

#[test]
fn fresh_and_gone() {
    let all = vec![
        media("INCOMING/B_CLIP", "MOVIE"),
        media("INCOMING/A_STILL", "STILL"),
        media("INCOMING/MUSIC", "AUDIO"),
        media("OTHER/CLIP", "MOVIE"),
        media("INCOMING/WEIRD", "UNKNOWN"),
        media("incoming/c_clip", "MOVIE"),
    ];
    assert_eq!(
        names(&fresh(&all, "INCOMING", &[])),
        "INCOMING/A_STILL,INCOMING/B_CLIP,incoming/c_clip,INCOMING/MUSIC",
        "everything playable in the folder, in name order; other folders and unknown types left out"
    );
    assert_eq!(
        names(&fresh(
            &all,
            "INCOMING",
            &strings(&["INCOMING/B_CLIP", "INCOMING/A_STILL"])
        )),
        "incoming/c_clip,INCOMING/MUSIC",
        "what the group had before is not added again - deleted by the operator included"
    );
    assert_eq!(
        names(&fresh(&all, "INCOMING", &strings(&["INCOMING/C_CLIP"]))),
        "INCOMING/A_STILL,INCOMING/B_CLIP,INCOMING/MUSIC",
        "seen without regard to case"
    );
    assert_eq!(
        names(&fresh(
            &[media("INCOMING/X", "MOVIE"), media("INCOMING/X", "MOVIE")],
            "INCOMING",
            &[]
        )),
        "INCOMING/X",
        "a name listed twice is added once"
    );
    assert!(
        fresh(&all, "NOWHERE", &[]).is_empty(),
        "an empty or missing folder adds nothing"
    );

    assert_eq!(
        gone(
            &all,
            "INCOMING",
            &strings(&["INCOMING/B_CLIP", "INCOMING/DELETED", "ELSEWHERE/GONE"])
        )
        .join(","),
        "INCOMING/DELETED",
        "items whose file left the folder; items from elsewhere are not this watch's business"
    );
}

#[test]
fn folder_list_and_seen() {
    assert_eq!(
        folders_of(&strings(&["A/B/CLIP", "A/OTHER", "C/D", "TOP"])).join(","),
        "A,A/B,C",
        "every folder the names show, nested ones too, sorted"
    );

    let seen = strings(&["INCOMING/A", "INCOMING/B"]);
    assert_eq!(
        split_seen(&join_seen(&seen)).join(","),
        "INCOMING/A,INCOMING/B",
        "what was seen survives a save and a load"
    );
    assert_eq!(
        split_seen("incoming/a\n\nINCOMING/A\n ").join(","),
        "INCOMING/A",
        "blank lines and repeats dropped, capitals kept"
    );
}
