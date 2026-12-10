//! Ported from `tools/test-mediainfo.cpp`, check for check, with its wording:
//! the Inspector's media line, from the scanner's media info.

use super::*;

const DOT: &str = " \u{b7} ";

#[test]
fn an_h264_clip() {
    let h264 = br#"{
        "name": "AMB", "field_order": "progressive",
        "streams": [
            { "codec": { "long_name": "H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10", "type": "video" },
              "width": 1920, "height": 1080, "pix_fmt": "yuv420p", "duration": "10.000000", "nb_frames": "250" },
            { "codec": { "long_name": "AAC (Advanced Audio Coding)", "type": "audio" },
              "channels": 2, "sample_rate": "48000" }
        ],
        "format": { "duration": "155.2" }
    }"#;
    assert_eq!(
        summarize(h264, false),
        format!("H.264 1920x1080 25p{DOT}AAC stereo 48 kHz{DOT}2:35"),
        "an H.264 clip"
    );
}

#[test]
fn an_interlaced_prores_with_alpha() {
    let interlaced = br#"{
        "field_order": "tff",
        "streams": [ { "codec": { "long_name": "Apple ProRes (iCodec Pro)", "type": "video" },
                       "width": 1920, "height": 1080, "pix_fmt": "yuva444p10le", "duration": "4", "nb_frames": "100" },
                     { "codec": { "long_name": "PCM signed 24-bit little-endian", "type": "audio" }, "channels": 8, "sample_rate": 48000 },
                     { "codec": { "long_name": "PCM signed 24-bit little-endian", "type": "audio" }, "channels": 2, "sample_rate": 48000 } ],
        "format": { "duration": 4 }
    }"#;
    assert_eq!(
        summarize(interlaced, false),
        format!("Apple ProRes 1920x1080 50i{DOT}alpha{DOT}PCM 24-bit 8 ch 48 kHz +1 more{DOT}0:04"),
        "an interlaced ProRes 4444 with alpha and two audio streams"
    );
}

#[test]
fn ntsc_rates_are_named() {
    let ntsc = br#"{ "field_order": "progressive",
        "streams": [ { "codec": { "long_name": "HEVC (High Efficiency Video Coding)", "type": "video" },
                       "width": 3840, "height": 2160, "duration": "10.01", "nb_frames": "600" } ],
        "format": { "duration": "10.01" } }"#;
    assert_eq!(
        summarize(ntsc, false),
        format!("HEVC 3840x2160 59.94p{DOT}0:10"),
        "59.94 is named, and a clip without audio says nothing about audio"
    );
}

#[test]
fn stills() {
    let png = br#"{ "streams": [ { "codec": { "long_name": "PNG (Portable Network Graphics) image", "type": "video" },
                                            "width": 1920, "height": 1080, "pix_fmt": "rgba", "nb_frames": "1" } ] }"#;
    assert_eq!(
        summarize(png, true),
        format!("PNG 1920x1080{DOT}alpha"),
        "a PNG still with alpha"
    );

    let jpeg = br#"{ "streams": [ { "codec": { "long_name": "Motion JPEG", "type": "video" },
                                             "width": 3000, "height": 2000, "pix_fmt": "yuvj420p" } ] }"#;
    assert_eq!(
        summarize(jpeg, true),
        "JPEG 3000x2000",
        "a JPEG still is called JPEG"
    );
}

#[test]
fn plain_fps_and_short_names() {
    let unknown_order = br#"{ "streams": [ { "codec": { "long_name": "MPEG-2 video", "type": "video" },
                                   "width": 720, "height": 576, "duration": "2", "nb_frames": "50" } ] }"#;
    assert_eq!(
        summarize(unknown_order, false),
        "MPEG-2 video 720x576 25 fps",
        "without a field order the rate is plain fps"
    );

    let flat = br#"{ "streams": [ { "codec_type": "video", "codec_name": "vp9", "width": 1280, "height": 720 } ] }"#;
    assert_eq!(
        summarize(flat, true),
        "VP9 1280x720",
        "a short codec name when there is no long one"
    );
}

#[test]
fn verbatim_answers_from_a_real_media_scanner() {
    // CasparCG Server 2.4 install. The path's single backslashes are not valid
    // JSON escapes; Qt reads them anyway, so this must too.
    let real_movie = br#"{"name":"010 INST RECAP SCHOOF","path":"C:\CasparCG\media\010 INST RECAP SCHOOF.mov","size":458676116,"time":1759414570000,"field_order":"unknown","streams":[{"codec":{"long_name":"Apple ProRes (iCodec Pro)","type":"video","tag_string":"apcn"},"width":1920,"height":1080,"sample_aspect_ratio":"1:1","display_aspect_ratio":"16:9","pix_fmt":"yuv422p10le","bits_per_raw_sample":"10","time_base":"1/25","start_time":"0.000000","duration_ts":750,"duration":"30.000000","bit_rate":"119730009","nb_frames":"750"},{"codec":{"long_name":"PCM signed 24-bit little-endian","type":"audio","tag_string":"in24"},"bits_per_raw_sample":"24","sample_fmt":"s32","sample_rate":"48000","channels":2,"channel_layout":"stereo","bits_per_sample":24,"time_base":"1/48000","start_time":"0.000000","duration_ts":1440000,"duration":"30.000000","bit_rate":"2304000","nb_frames":"1440000"},{"codec":{"type":"data","tag_string":"tmcd"},"time_base":"1/25","start_time":"0.000000","duration_ts":750,"duration":"30.000000","bit_rate":"1","nb_frames":"1"}],"format":{"name":"mov,mp4,m4a,3gp,3g2,mj2","long_name":"QuickTime / MOV","start_time":"0.000000","duration":"30.000000","bit_rate":"122313630"}}"#;
    assert_eq!(
        summarize(real_movie, false),
        format!("Apple ProRes 1920x1080 25 fps{DOT}PCM 24-bit stereo 48 kHz{DOT}0:30"),
        "a real scanner answer for a ProRes clip, timecode track ignored"
    );

    let real_still = br#"{"name":"210 DLS ROEL","path":"C:\CasparCG\media\210 DLS ROEL.png","size":3145439,"time":1759412640000,"field_order":"unknown","streams":[{"codec":{"long_name":"PNG (Portable Network Graphics) image","type":"video","tag_string":"[0][0][0][0]"},"width":1920,"height":1080,"sample_aspect_ratio":"1:1","display_aspect_ratio":"16:9","pix_fmt":"rgba","time_base":"1/25"}],"format":{"name":"png_pipe","long_name":"piped png sequence"}}"#;
    assert_eq!(
        summarize(real_still, true),
        format!("PNG 1920x1080{DOT}alpha"),
        "a real scanner answer for a PNG still"
    );
}

#[test]
fn nothing_to_describe() {
    assert_eq!(summarize(b"{}", false), "", "no streams: nothing");
    assert_eq!(summarize(b"not json", false), "", "not an answer: nothing");
}

#[test]
fn odd_rates_lose_trailing_zeros() {
    assert_eq!(rate_text(12.5), "12.5");
    assert_eq!(rate_text(15.0), "15");
    assert_eq!(rate_text(0.001), "0");
    assert_eq!(rate_text(47.123), "47.12");
}
