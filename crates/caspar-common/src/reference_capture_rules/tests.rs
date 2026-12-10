//! Ported from `tools/test-referencecapture.cpp`, check for check, with its
//! wording: "From Preview" - NDI or a server still, by the setting and what is
//! there.

use super::*;

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn reference_capture() {
    assert!(
        setting_from("") == Setting::Automatic
            && setting_from("ndi") == Setting::Ndi
            && setting_from("server") == Setting::Server,
        "the setting reads back, Automatic when unset"
    );
    assert!(
        setting_from(setting_text(Setting::Server)) == Setting::Server,
        "and round-trips"
    );

    let ndi = Situation {
        channel: 2,
        server: "Main".into(),
        config_read: true,
        ndi_declared: true,
        ndi_name: "Channel 2".into(),
        ndi_available: true,
        ndi_source: "PLAYOUT-1 (Channel 2)".into(),
        media_folder_set: true,
    };
    assert!(
        plan(Setting::Automatic, &ndi).route == Route::Ndi,
        "Automatic takes NDI when the channel has an output and it is found"
    );

    let mut no_ndi = ndi.clone();
    no_ndi.ndi_declared = false;
    no_ndi.ndi_source.clear();
    assert!(
        plan(Setting::Automatic, &no_ndi).route == Route::Server,
        "no NDI output in the config: the server still"
    );

    let mut remote = no_ndi.clone();
    remote.config_read = false;
    assert!(
        plan(Setting::Automatic, &remote).route == Route::Server,
        "a config that cannot be read counts as no NDI output"
    );

    let mut nothing = no_ndi.clone();
    nothing.media_folder_set = false;
    let none = plan(Setting::Automatic, &nothing);
    assert!(
        none.route == Route::None
            && none.why.contains("no NDI output")
            && none.why.contains("no media folder"),
        "neither: nothing, and both reasons said: {}",
        none.why
    );

    let mut safe = ndi.clone();
    safe.ndi_available = false;
    assert!(
        plan(Setting::Ndi, &safe).route == Route::None
            && plan(Setting::Ndi, &safe)
                .why
                .contains("NDI is not available"),
        "NDI only, with NDI off: nothing, and why"
    );
    assert!(
        plan(Setting::Automatic, &safe).route == Route::Server,
        "Automatic then uses the server still"
    );
    assert!(
        plan(Setting::Server, &ndi).route == Route::Server,
        "Server only uses the still even with NDI there"
    );
    assert!(
        plan(Setting::Server, &nothing).route == Route::None,
        "and does nothing without a media folder"
    );

    let sources = strings(&[
        "PLAYOUT-1 (Channel 1)",
        "PLAYOUT-1 (channel 2)",
        "CAMERA-PC (Cam 1)",
    ]);
    assert!(
        find_source(&sources, "Channel 2") == "PLAYOUT-1 (channel 2)",
        "the source is found by its name in brackets, any case"
    );
    assert!(
        find_source(&sources, "Channel 3").is_empty(),
        "and not when it is not there"
    );
    assert!(
        find_source(
            &strings(&["PLAYOUT-1 (CasparCG 1)", "CAMERA-PC (Cam 1)"]),
            ""
        ) == "PLAYOUT-1 (CasparCG 1)",
        "an unnamed output is used when it is the only CasparCG one"
    );
    assert!(
        find_source(
            &strings(&["PLAYOUT-1 (CasparCG 1)", "PLAYOUT-2 (CasparCG)"]),
            ""
        )
        .is_empty(),
        "but not when there are two to choose from"
    );

    assert!(
        still_command(2, &still_name(42)) == "ADD 2 IMAGE casparcg-client-reference-42",
        "the server is asked for a still"
    );
}

#[test]
fn the_reasons_read_as_the_original_wrote_them() {
    let nothing = Situation {
        channel: 3,
        server: "Main".into(),
        ..Situation::default()
    };
    assert_eq!(
        plan(Setting::Automatic, &nothing).why,
        "the casparcg.config of Main cannot be read from here, so it is not known whether channel 3 has an NDI output, \
         and no media folder is set for Main (Settings > Servers), so a still it writes cannot be read back."
    );
    let unnamed = Situation {
        channel: 3,
        config_read: true,
        ndi_declared: true,
        ndi_available: true,
        ..Situation::default()
    };
    assert_eq!(
        ndi_problem(&unnamed),
        "channel 3's NDI output has no name, so its source cannot be told apart from others"
    );
}

#[test]
fn brackets_are_read_as_the_pattern_reads_them() {
    assert_eq!(bracketed("A (B) "), Some("B"));
    assert_eq!(bracketed("A (B (C))"), None);
    assert_eq!(bracketed("A (B) x"), None);
    assert_eq!(bracketed("A ()"), Some(""));
    assert!(is_unnamed_output("CasparCG"));
    assert!(is_unnamed_output("CasparCG 12"));
    assert!(!is_unnamed_output("CasparCG "));
    assert!(!is_unnamed_output("casparcg 1"));
}
