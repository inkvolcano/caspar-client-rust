//! `relay.golden` (RelayClient's pure functions against the original) and
//! tools/test-assign.cpp (who decides which packs a machine takes).

mod support;

use caspar_sheets::qjson;
use caspar_sheets::relay::{self, NO_PACKS};
use caspar_sheets::{MemorySettings, Settings};
use serde_json::{Map, Value};
use support::*;

fn parse(json: &str) -> Map<String, Value> {
    qjson::parse_object(json.as_bytes())
}

#[test]
fn the_pure_functions_answer_as_the_original_does() {
    replay_relay("relay");
}

/// Random cases from `oracle/sheets/gen_cases.py` (item 176).
#[test]
fn the_pure_functions_answer_as_the_original_does_on_random_cases() {
    replay_relay("random/relay");
}

fn replay_relay(mode: &str) {
    let settings = MemorySettings::new();
    let s: &dyn Settings = &settings;
    let mut out = String::new();
    // The golden avoids this machine's name: it was made on another machine.
    let me = "this-machine-is-not-named-in-the-cases";
    let list = |l: Vec<String>| {
        l.iter()
            .map(|x| format!("[{}]", shows(x)))
            .collect::<Vec<_>>()
            .join(" ")
    };

    for line in cases(mode) {
        let (kind, rest) = line.split_once('|').unwrap_or((line.as_str(), ""));
        out += &format!("case {}\n", shows(&line));
        match kind {
            "env" => {
                let (name, value) = rest.split_once('|').unwrap_or((rest, ""));
                settings.set(name, value);
            }
            "manifest" | "tree" => {
                let bytes = unescape(rest);
                let packs = if kind == "manifest" {
                    relay::packs_in_manifest(&bytes)
                } else {
                    relay::packs_in_tree(&bytes)
                };
                for p in packs {
                    out += &format!(
                        "  [{}] [{}] {}\n",
                        shows(&p.name),
                        shows(&p.version),
                        p.files
                    );
                }
            }
            "packof" => {
                out += &format!(
                    "  [{}]\n",
                    shows(&relay::pack_of_tree_path(
                        &String::from_utf8(unescape(rest)).unwrap()
                    ))
                )
            }
            "names" => {
                out += &format!(
                    "  {}\n",
                    relay::source_names_machine(&parse(rest), me) as i32
                )
            }
            "assigned" => {
                out += &format!("  {}\n", list(relay::assigned_packs_for(&parse(rest), me)))
            }
            "forthis" => {
                out += &format!(
                    "  {}\n",
                    list(relay::packs_for_machine(s, &parse(rest), me))
                )
            }
            "source" => {
                out += &format!(
                    "  github {} ownerRepo [{}] branch [{}] api [{}] label [{}] manifest [{}] filter [{}] poll {} batch {} heartbeat {} enabled {} retry0 {} retry404 {} retry503 {}\n",
                    relay::is_github(s) as i32,
                    shows(&relay::github_owner_repo(s)),
                    shows(&relay::github_branch(s)),
                    shows(&relay::github_api(s)),
                    shows(&relay::source_label(s)),
                    shows(&relay::endpoint(s, "manifest")),
                    relay::pack_filter(s).join(","),
                    relay::poll_minutes(s),
                    relay::files_per_poll(s),
                    relay::heartbeat_minutes(s),
                    relay::is_enabled(s) as i32,
                    relay::worth_retrying(0) as i32,
                    relay::worth_retrying(404) as i32,
                    relay::worth_retrying(503) as i32,
                );
            }
            other => panic!("unknown case {other}"),
        }
    }
    assert_golden(mode, &out);
}

// ---- tools/test-assign.cpp ----

#[test]
fn who_decides_which_packs_a_machine_takes() {
    let settings = MemorySettings::new();
    let s: &dyn Settings = &settings;
    let me = caspar_ops::template_installer::host_name();
    let other = format!("{me}-SOMEWHERE-ELSE");

    // This machine is named
    assert_eq!(
        relay::assigned_packs(&parse(&format!(r#"{{"{me}": ["SEVILLE", "SHARED"]}}"#))),
        ["SEVILLE", "SHARED"],
        "it gets what it is assigned"
    );
    assert_eq!(
        relay::assigned_packs(&parse(&format!(
            r#"{{"{}": ["SEVILLE"]}}"#,
            me.to_lowercase()
        ))),
        ["SEVILLE"],
        "matched without regard to case"
    );
    assert_eq!(
        relay::assigned_packs(&parse(&format!(
            r#"{{"{other}": ["MARSEILLE"], "*": ["SHARED"]}}"#
        ))),
        ["SHARED"],
        "another machine's entry is not taken, the default is"
    );

    // This machine is not named
    assert_eq!(
        relay::assigned_packs(&parse(r#"{"*": ["SHARED"]}"#)),
        ["SHARED"],
        "the default applies"
    );
    assert!(
        relay::assigned_packs(&parse(&format!(r#"{{"{other}": ["MARSEILLE"]}}"#))).is_empty(),
        "with no default, nothing is assigned"
    );

    // The source says nothing at all
    assert_eq!(
        relay::packs_for_this_machine(s, &Map::new()),
        relay::pack_filter(s),
        "an empty source leaves the local setting alone"
    );
    assert_eq!(
        relay::packs_for_this_machine(s, &parse(&format!(r#"{{"{other}": ["MARSEILLE"]}}"#))),
        relay::pack_filter(s),
        "and so does a source that only names other machines"
    );

    // Named with nothing is not the same as unnamed
    let takes_nothing = relay::packs_for_this_machine(s, &parse(&format!(r#"{{"{me}": []}}"#)));
    assert!(!takes_nothing.is_empty(), "a machine assigned nothing came back with an empty list, which downstream means every pack in the estate");
    assert!(
        !takes_nothing.contains(&"SEVILLE".to_string())
            && !takes_nothing.contains(&"SHARED".to_string()),
        "a machine assigned nothing was given a real pack name"
    );
    assert_eq!(takes_nothing, [NO_PACKS]);

    // And the way out
    settings.set("RelayPacksLocal", "true");
    settings.set("RelayPacks", "LOCALONLY");
    assert_eq!(
        relay::packs_for_this_machine(s, &parse(&format!(r#"{{"{me}": ["SEVILLE", "SHARED"]}}"#))),
        ["LOCALONLY"],
        "an overriding machine ignores what it is assigned"
    );
    settings.set("RelayPacksLocal", "false");
    assert_eq!(
        relay::packs_for_this_machine(s, &parse(&format!(r#"{{"{me}": ["SEVILLE", "SHARED"]}}"#))),
        ["SEVILLE", "SHARED"],
        "and with the override off, the source decides again"
    );

    // Rubbish in the file
    assert!(
        relay::assigned_packs(&parse(&format!(r#"{{"{me}": "not-a-list"}}"#))).is_empty(),
        "a value that is not a list assigns nothing"
    );
    assert!(
        relay::assigned_packs(&parse(&format!(r#"{{"{me}": ["", "  "]}}"#))).is_empty(),
        "blank names are dropped"
    );
    assert!(
        relay::assigned_packs(&parse("{}")).is_empty(),
        "an empty object assigns nothing"
    );
}
