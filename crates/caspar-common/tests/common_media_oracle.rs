//! The Rust port against the original, for batch B of `src/Common` (media,
//! audio and templates).
//!
//! `oracle/common_media_oracle.cpp` compiles the original C++ headers against
//! Qt 6 and writes `tests/golden/common_media.txt`, one `label<TAB>value` line
//! per case. This test produces the same lines from the port, case for case in
//! the same order, and compares them. Linux only: a few cases ask the file
//! system about `/tmp` and `/etc/hostname`, as the oracle did.
#![cfg(target_os = "linux")]

use caspar_common::qt_json::{self, Json};
use caspar_common::*;
use qtcompat::fmt_g;

fn line(lines: &mut Vec<String>, label: &str, value: &str) {
    let value = value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t");
    lines.push(format!("{label}\t{value}"));
}

fn num(d: f64) -> String {
    qtcompat::fmt_f(d, 9)
}

fn flag(b: bool) -> &'static str {
    if b {
        "true"
    } else {
        "false"
    }
}

/// `QString::left(n)` for the ASCII labels used here.
fn left(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

const JSON_CASES: &[&str] = &[
    "{\"a\":[1.0,2.50,1e2,-0.0,0.1,9007199254740993,18446744073709551616,1e300,-5,1e-7,123456.789e3,\"\\u00e9\\t\\u0001/\\u007f\\ud83d\\ude00\\q\"],\"b\":{\"z\":1,\"a\":null,\"\\u00e9\":2,\"Z\":3,\"z\":4},\"c\":true}",
    "{ this is not json", "[1,2,3]", "{\"a\":1,}", "{\"a\" 1}", "{\"a\":1", "[1,2", "{\"a\":\"x", "{\"a\":tru}",
    "{} x", "{\"a\":01}", "[1E400]", "[1e-400]", "[nul]", "[null]", "{\"a\":nul}", "[-]", "[1 2]", "[1,]", "[,1]",
    "{\"a\":1 \"b\":2}", "{,}", "{\"a\"}", "[\"x\"]  ", "[0.000001,1234567890123456789012,5e-324,0.5e1]", "\"just a string\"",
];

const MEDIA_INFO_CASES: &[&str] = &[
    r#"{"field_order":"progressive","streams":[{"codec":{"long_name":"H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10","type":"video"},"width":1920,"height":1080,"pix_fmt":"yuv420p","duration":"10.000000","nb_frames":"250"},{"codec":{"long_name":"AAC (Advanced Audio Coding)","type":"audio"},"channels":2,"sample_rate":"48000"}],"format":{"duration":"155.2"}}"#,
    r#"{"field_order":"bff","streams":[{"codec":{"long_name":"DV (Digital Video)","type":"video"},"width":720,"height":576,"pix_fmt":"yuv420p","duration":"3","nb_frames":"75"},{"codec":{"long_name":"PCM signed 16-bit little-endian","type":"audio"},"channels":1,"sample_rate":"44100"}],"format":{"duration":"3599.5"}}"#,
    r#"{"field_order":"progressive","streams":[{"codec":{"long_name":"VP8","type":"video"},"width":"640","height":"360","pix_fmt":"ya8","nb_frames":"1001","duration":"40.04"},{"codec":{"name":"opus","type":"audio"},"channels":6,"sample_rate":"22050"}],"format":{"duration":"7322.49"}}"#,
    r#"{"streams":[{"codec":{"long_name":"Some codec (x) image","type":"video"},"width":10,"height":0,"nb_frames":"37","duration":"1.7"}],"format":{"duration":"0.4"}}"#,
    r#"{"field_order":"progressive","streams":[{"codec":{"long_name":"PCM unsigned 8 bit","type":"audio"},"channels":2,"sample_rate":"8000"}],"format":{"duration":"61.5"}}"#,
    r#"{"streams":[{"codec_type":"video","codec_long_name":"Motion JPEG","width":1,"height":1}]}"#,
    r#"{"path":"C:\CasparCG\media\x.mov","streams":[{"codec":{"long_name":"Apple ProRes (iCodec Pro)","type":"video"},"width":1920,"height":1080,"duration":"30","nb_frames":"719"}],"format":{"duration":"30"}}"#,
    "[]",
    "{}",
    "garbage",
];

const OGRAF_CASES: &[&str] = &[
    r#"{"id":"x","main":"g.mjs","stepCount":2.5,"schema":{"type":"object","properties":{
        "z":{"type":"number","default":0.1},"a":{"type":"number","default":1e21},"b":{"type":"number","default":123456789},
        "c":{"type":"number","default":-0.0},"d":{"type":"array","default":[1,2.50,"x",{"k":null,"\u00e9":true}]},
        "e":{"type":"object","default":{"b":1,"a":[]}},"f":{"type":"string","default":null},"g":{"enum":[1.5,true,"a|b",null,"",{"x":1}]},
        "h":{"type":"integer","default":9007199254740993},"i":{"type":"number","default":1e-7},"\u00c9":{"title":"","default":"accent"},
        "nest":{"type":"object","properties":{"deep":{"type":"object","properties":{"leaf":{"type":"boolean","default":false}}},"plain":{"type":"string"}}}}}}"#,
    r#"{"id":"y","main":"sub/g.mjs","name":"  ","stepCount":3e10,"supportsRealTime":"yes","customActions":[{"id":"a"},{"name":"no id"},5,{"id":"b","name":"B"}],"thumbnails":[{"file":"t.png"},{"file":"../t.png"},{"file":"\\x.png"},{"file":"C:t.png"},{}]}"#,
    r#"{"id":"x","main":"..mjs"}"#,
    "{\"id\":\"x\",\"main\":\"a\\\\b.mjs\"}",
    "{ this is not json",
    "[1]",
    "{\"id\":\"\",\"main\":\"x\"}",
];

fn produce() -> Vec<String> {
    let mut out = Vec::new();
    let l = &mut out;

    // ---- Qt JSON
    for json in JSON_CASES {
        let value = match qt_json::parse(json.as_bytes()) {
            Ok(doc) => qt_json::to_compact(&doc),
            Err(e) => format!("error: {}", e.error_string()),
        };
        line(l, &format!("json {}", left(json, 40)), &value);
    }

    // ---- ClipWindow
    let clips: [[f64; 4]; 6] = [
        [8.2, 32.12, 4.0, 10.0],
        [3.68, 32.12, 0.0, 32.12],
        [5.0, 30.0, 10.0, 0.0],
        [15.0, 32.0, 4.0, 10.0],
        [-1.0, -5.0, -3.0, -2.0],
        [1e9, 3.0, 2.0, 0.0],
    ];
    for c in clips {
        let w = clip_window::from(c[0], c[1], c[2], c[3]);
        line(
            l,
            &format!(
                "clip {} {} {} {}",
                fmt_g(c[0]),
                fmt_g(c[1]),
                fmt_g(c[2]),
                fmt_g(c[3])
            ),
            &[
                num(w.r#in),
                num(w.out),
                num(w.length),
                num(w.elapsed),
                num(w.remaining),
            ]
            .join(" "),
        );
    }

    // ---- NDI input
    use ndi_input_rules as ndi;
    line(
        l,
        "ndi play",
        &ndi::command(
            "PLAY",
            2,
            10,
            "STUDIO-PC (Camera 1)",
            "MIX",
            20,
            "Linear",
            "RIGHT",
            false,
        ),
    );
    line(
        l,
        "ndi percent",
        &ndi::command(
            "LOADBG",
            1,
            20,
            " A%1 (B%2) \\ \"q\" ",
            "WIPE",
            5,
            "easeInSine",
            "LEFT",
            true,
        ),
    );
    line(
        l,
        "ndi list",
        &ndi::parse_list("200 NDI LIST OK\r\n1 \"A (B)\" x\r\n  02 \" C (D) \" y\r\n+3 \"E\" z\r\nx4 \"F\" w\r\n1 \"A (B)\" again\r\n5 \"G \"H\" I\" j\r\n\r\n").join("|"),
    );
    line(
        l,
        "ndi complete",
        &[
            flag(ndi::reply_complete("404 X\n")),
            flag(ndi::reply_complete("200 OK\r\n")),
            flag(ndi::reply_complete("200 OK\n\n")),
            flag(ndi::reply_complete("400")),
        ]
        .join(" "),
    );

    // ---- Presenter output
    use presenter_output_rules as presenter;
    for a in [
        "192.168.1.20",
        "::FFFF:10.0.0.1",
        "::ffff:abcd",
        " fe80::1%eth0 ",
        "0.0.0.0",
        "::",
        "%x",
        "host.local",
    ] {
        line(
            l,
            &format!("presenter host {a}"),
            &presenter::host_for_url(a),
        );
    }
    line(
        l,
        "presenter url",
        &presenter::page_url("10.0.0.4", 3000, " t\u{e9}st/~_-.+=&% "),
    );
    line(
        l,
        "presenter play",
        &presenter::play_command(3, 999, "http://x/%1?a=%2"),
    );
    line(l, "presenter clear", &presenter::clear_command(1, 0));

    // ---- Reference capture
    use reference_capture_rules as capture;
    let mut s = capture::Situation {
        channel: 3,
        server: "Main".into(),
        ..Default::default()
    };
    line(
        l,
        "capture why none",
        &capture::plan(capture::Setting::Automatic, &s).why,
    );
    s.config_read = true;
    line(
        l,
        "capture why declared",
        &capture::plan(capture::Setting::Ndi, &s).why,
    );
    s.ndi_declared = true;
    line(
        l,
        "capture why runtime",
        &capture::plan(capture::Setting::Ndi, &s).why,
    );
    s.ndi_available = true;
    line(
        l,
        "capture why unnamed",
        &capture::plan(capture::Setting::Ndi, &s).why,
    );
    s.ndi_name = "Out 1".into();
    line(
        l,
        "capture why missing",
        &capture::plan(capture::Setting::Ndi, &s).why,
    );
    line(
        l,
        "capture why server",
        &capture::plan(capture::Setting::Server, &s).why,
    );
    line(
        l,
        "capture setting",
        capture::setting_text(capture::setting_from("NDI")),
    );
    let sources = strings(&[
        "A (Out 1) ",
        "B (out 1)",
        "C (CasparCG)",
        "D (CasparCG 2)",
        "E CasparCG",
        "F (x (CasparCG 3))",
        "G (CasparCG  4)",
    ]);
    line(
        l,
        "capture find named",
        &capture::find_source(&sources, " OUT 1 "),
    );
    line(
        l,
        "capture find unnamed",
        &capture::find_source(
            &strings(&["E CasparCG", "F (x (CasparCG 3))", "D (CasparCG 2)\n"]),
            "",
        ),
    );
    line(
        l,
        "capture still",
        &capture::still_command(2, &capture::still_name(1765340000123)),
    );

    // ---- Reference image
    use reference_image as image;
    line(
        l,
        "image suffixes",
        &[
            flag(image::is_image_file(".png")),
            flag(image::is_image_file("a.GiF")),
            flag(image::is_image_file("a.png/")),
            flag(image::is_image_file("a.tga")),
        ]
        .join(" "),
    );
    for (w, h) in [
        (1920, 1080),
        (200, 100),
        (300, 600),
        (1, 1000),
        (1000, 1),
        (0, 5),
        (385, 217),
    ] {
        let (hw, hh) = image::hover_size(Some((w, h)));
        line(l, &format!("image hover {w}x{h}"), &format!("{hw}x{hh}"));
    }
    line(
        l,
        "image note",
        &image::hover_html("", " a \"b\" & <c>\n d' "),
    );
    line(
        l,
        "image hint",
        &image::hover_with_hint("", "n", "<h> & \"h\""),
    );
    line(
        l,
        "image bad uri",
        &image::tooltip_html("data:image/png;base64,!!!!"),
    );
    line(l, "image marks", &image::mark_glyphs("data:image/x", "n"));

    // ---- Watch folders
    use watch_folder_rules as watch;
    let all: Vec<watch::Media> = [
        "IN/b",
        "IN/B2",
        "in/a",
        "IN/_x",
        "IN/Z",
        "IN/\u{e9}t\u{e9}",
        "IN/SUB/deep",
        "INX/no",
        "IN/a",
    ]
    .iter()
    .map(|n| watch::Media {
        name: n.to_string(),
        kind: "MOVIE".into(),
        timecode: String::new(),
    })
    .collect();
    let fresh: Vec<String> = watch::fresh(&all, " \\in\\ ", &strings(&["in/b2"]))
        .into_iter()
        .map(|m| m.name)
        .collect();
    line(l, "watch fresh", &fresh.join("|"));
    line(
        l,
        "watch gone",
        &watch::gone(&all, "IN", &strings(&["IN/A", "in/gone", "OUT/x"])).join("|"),
    );
    line(
        l,
        "watch folders",
        &watch::folders_of(&strings(&[
            "b/x/y", "a//b/c", "/lead/x", "B/z", "_/q", "\u{e9}/x",
        ]))
        .join("|"),
    );
    line(
        l,
        "watch seen",
        &watch::split_seen(" a \n\nb\nA\n\u{df}").join("|"),
    );

    // ---- Media check
    let e = media_check::Evidence {
        library_usable: true,
        ..Default::default()
    };
    line(
        l,
        "mediacheck explain",
        &media_check::explain("STILL", "  a%1 b  ", &e),
    );
    line(
        l,
        "mediacheck extensions",
        &media_check::extensions_for("PLAYOUT").join(","),
    );

    // ---- Media info
    use media_info_summary as info;
    for json in MEDIA_INFO_CASES {
        line(
            l,
            &format!("mediainfo {}", left(json, 50)),
            &format!(
                "{} / {}",
                info::summarize(json.as_bytes(), false),
                info::summarize(json.as_bytes(), true)
            ),
        );
    }
    for r in [
        23.976, 23.99, 24.01, 12.5, 15.0, 0.001, 47.123, 1000.0, 59.94, 29.95, 7.005,
    ] {
        line(
            l,
            &format!("mediainfo rate {}", fmt_g(r)),
            &info::rate_text(r),
        );
    }
    for len in [0.0, 0.49, 0.5, 59.5, 3599.5, 3600.0, 86399.4, -3.0, 1e6] {
        line(
            l,
            &format!("mediainfo length {}", fmt_g(len)),
            &info::length_text(len),
        );
    }

    // ---- Loudness and meters
    {
        let mut m = loudness_meter::Meter::new();
        m.configure(48000, 2);
        let mut planar = vec![0f32; 480 * 2];
        let mut phase: f64 = 0.0;
        for _block in 0..400 {
            for i in 0..480 {
                let v = (0.1 * phase.sin()) as f32;
                phase += 2.0 * std::f64::consts::PI * 1000.0 / 48000.0;
                planar[i] = v;
                planar[480 + i] = (0.5 * v as f64) as f32;
            }
            m.add_planar(&planar, 480, 480);
        }
        line(
            l,
            "loudness meter",
            &[
                num(m.momentary()),
                num(m.short_term()),
                num(m.integrated()),
                num(m.seconds()),
            ]
            .join(" "),
        );
        let mut p = loudness_meter::PeakEstimate::new();
        let mut t: i64 = 1234567;
        for i in 0..400 {
            p.add(&[0.2 + (i % 7) as f64 * 0.01, 0.1, 0.05, 0.3, 0.3, 0.02], t);
            t += 37;
        }
        line(
            l,
            "loudness estimate",
            &[num(p.short_term(t)), num(p.integrated())].join(" "),
        );
    }
    for v in [-23.04, -23.05, -0.04, 0.0, -70.25, loudness_meter::none()] {
        line(
            l,
            &format!("loudness text {}", fmt_g(v)),
            &loudness_meter::text(v),
        );
    }
    {
        let mut meter = meter_ballistics::Meter::new();
        meter.reset();
        let mut trace = Vec::new();
        let mut t: i64 = 0;
        for r in [-20.0, -3.0, -40.0, -40.0, -61.0, -0.05, -10.0, -10.0] {
            meter.add_reading(r, t);
            trace.push(format!(
                "{}/{}/{}",
                num(meter.level()),
                num(meter.peak()),
                flag(meter.clipped())
            ));
            t += 333;
        }
        for _ in 0..6 {
            t += 700;
            meter.advance_to(t);
            trace.push(format!("{}/{}", num(meter.level()), num(meter.peak())));
        }
        line(l, "meter trace", &trace.join(" "));

        let mut track = audio_level_track::AudioLevelTrack::new();
        track.add_peak(0, 0, 0.123456789);
        track.add_peak(41, 7, 1.7);
        let levels: Vec<String> = track.dbfs_at(45).into_iter().map(num).collect();
        line(
            l,
            "level track",
            &format!(
                "{} | {}",
                levels.join(" "),
                num(audio_level_track::AudioLevelTrack::dbfs_for(0.123456789))
            ),
        );
    }

    // ---- OGraf
    for json in OGRAF_CASES {
        let m = ograf_manifest::parse(json.as_bytes());
        let actions: Vec<String> = m
            .custom_actions
            .iter()
            .map(|a| format!("{}={}", a.id, a.name))
            .collect();
        line(
            l,
            &format!("ograf {}", left(json, 30)),
            &[
                flag(m.valid).to_string(),
                m.error.clone(),
                m.id.clone(),
                m.name.clone(),
                m.step_count.to_string(),
                flag(m.supports_real_time).to_string(),
                actions.join(","),
                m.thumbnails.join(","),
            ]
            .join(" ; "),
        );
        line(
            l,
            &format!("ograf defaults {}", left(json, 30)),
            &qt_json::to_compact(&Json::Object(ograf_manifest::default_data_for(&m.schema))),
        );
        for f in ograf_manifest::fields_for(&m.schema, "") {
            line(
                l,
                &format!("ograf field {}", f.key),
                &[
                    f.label,
                    f.value,
                    flag(f.has_default).to_string(),
                    f.mode.to_string(),
                    f.cycle_values,
                ]
                .join(" ; "),
            );
        }
    }
    line(
        l,
        "ograf library",
        &[
            ograf_library::item_name_for("\\\\a\\b.OGRAF.json"),
            ograf_library::display_name_for(" ", "x/y/.ograf.json"),
            ograf_library::item_name_for("json"),
        ]
        .join(" ; "),
    );

    // ---- Template preview
    use template_preview_data as preview;
    let fields: Vec<(String, String)> = vec![
        (
            "f1".into(),
            "stra\u{df}e &amp; <i>\r\nnext\rlast\t'q'".into(),
        ),
        ("f0".into(), "dup".into()),
        ("f0".into(), "dup2".into()),
        ("\u{e9}".into(), "\u{2028}\u{1}\u{7f}\\/".into()),
    ];
    for nl in 0..=2 {
        for upper in [false, true] {
            let u = upper as i32;
            line(
                l,
                &format!("preview xml {nl} {u}"),
                &preview::data_string(&fields, false, upper, nl),
            );
            line(
                l,
                &format!("preview json {nl} {u}"),
                &preview::data_string(&fields, true, upper, nl),
            );
        }
    }
    line(
        l,
        "preview debug",
        &preview::debug_data_as_json("{ 'a': 'it''s', \"n\": 1.50, 'list': [1,'x'] }"),
    );
    line(
        l,
        "preview debug2",
        &preview::debug_data_as_json("{\"b\":\"x\",\"a\":0.1}"),
    );
    line(
        l,
        "preview js",
        &preview::js_string("a\"b\\c\nd\u{2028}\u{2029}\u{1}</script>\u{e9}"),
    );
    let f = preview::fit(333, 777, 1280, 720);
    line(l, "preview fit", &preview::fit_script(&f, 1280, 720));

    // ---- Template root and scan
    line(l, "root empty", &template_root::resolve(" ").problem);
    line(l, "root relative", &template_root::resolve(" a/b ").problem);
    line(
        l,
        "root missing",
        &template_root::resolve("/no/such/folder/xyz").problem,
    );
    line(
        l,
        "root file",
        &template_root::resolve("/etc/hostname").problem,
    );
    line(l, "root path", &template_root::resolve("//tmp/./").path);
    line(
        l,
        "root pack",
        &template_root::pack_path(&template_root::resolve("/tmp/"), " P "),
    );
    line(
        l,
        "scan notice",
        &format!(
            "{} | {}",
            template_scan::skipped_notice(123456789),
            template_scan::skipped_notice(0)
        ),
    );
    line(
        l,
        "scan strip",
        &String::from_utf8_lossy(&template_scan::without_base64_payloads(
            b"a base64,AAA=+/ b base64,base64,QQ!c base64,",
        )),
    );

    out
}

#[test]
fn every_line_matches_the_original() {
    let golden = include_str!("golden/common_media.txt");
    let expected: Vec<&str> = golden.lines().collect();
    let produced = produce();
    for (i, (want, got)) in expected.iter().zip(produced.iter()).enumerate() {
        assert_eq!(got, want, "line {} differs from the original", i + 1);
    }
    assert_eq!(
        produced.len(),
        expected.len(),
        "as many lines as the original wrote"
    );
}
