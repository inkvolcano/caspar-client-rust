//! The SDK declarations in `src/sdk.rs` against the NDI SDK headers the C++
//! client vendors, as printed by `oracle/ndi_layout_oracle.cpp` into
//! `tests/golden/ndi_layout.golden`: every struct size, field offset and function
//! table slot the client relies on, the enum values it passes, and the values
//! the SDK's C++ default constructors give the structs it declares bare.

#![cfg(target_pointer_width = "64")]

use std::collections::BTreeMap;
use std::mem::{offset_of, size_of};

use caspar_ndi::sdk::*;

fn golden() -> BTreeMap<String, String> {
    include_str!("golden/ndi_layout.golden")
        .lines()
        .filter_map(|line| {
            let (kind, rest) = line.split_once(' ')?;
            if kind == "value" || kind == "name" {
                // "value find.p_groups == nullptr 1": the key is everything but the last word.
                let (key, value) = rest.rsplit_once(' ')?;
                Some((format!("{kind} {key}"), value.to_string()))
            } else {
                let (key, value) = rest.split_once(' ')?;
                Some((format!("{kind} {key}"), value.to_string()))
            }
        })
        .collect()
}

fn expect(golden: &BTreeMap<String, String>, key: &str, actual: impl ToString) {
    let wanted = golden
        .get(key)
        .unwrap_or_else(|| panic!("{key} is not in the golden file"));
    assert_eq!(&actual.to_string(), wanted, "{key}");
}

macro_rules! fields {
    ($golden:expr, $c:literal, $rust:ty, $($cfield:literal => $field:ident),* $(,)?) => {
        expect($golden, concat!("size ", $c), size_of::<$rust>());
        $(expect($golden, concat!("offset ", $c, ".", $cfield), offset_of!($rust, $field));)*
    };
}

macro_rules! slots {
    ($golden:expr, $($slot:ident),* $(,)?) => {{
        let mut count = 0;
        $(
            expect($golden, concat!("offset NDIlib_v5.", stringify!($slot)), offset_of!(NdiLibV5, $slot));
            count += 1;
        )*
        count
    }};
}

#[test]
fn function_table_slots_are_where_the_runtime_puts_them() {
    let g = golden();
    expect(&g, "size NDIlib_v5", size_of::<NdiLibV5>());
    let checked = slots!(
        &g,
        initialize,
        destroy,
        version,
        is_supported_CPU,
        find_create,
        find_create_v2,
        find_destroy,
        find_get_sources,
        send_create,
        send_destroy,
        send_send_video,
        send_send_video_async,
        send_send_audio,
        send_send_metadata,
        send_capture,
        send_free_metadata,
        send_get_tally,
        send_get_no_connections,
        send_clear_connection_metadata,
        send_add_connection_metadata,
        send_set_failover,
        recv_create_v2,
        recv_create,
        recv_destroy,
        recv_capture,
        recv_free_video,
        recv_free_audio,
        recv_free_metadata,
        recv_send_metadata,
        recv_set_tally,
        recv_get_performance,
        recv_get_queue,
        recv_clear_connection_metadata,
        recv_add_connection_metadata,
        recv_get_no_connections,
        routing_create,
        routing_destroy,
        routing_change,
        routing_clear,
        util_send_send_audio_interleaved_16s,
        util_audio_to_interleaved_16s,
        util_audio_from_interleaved_16s,
        find_wait_for_sources,
        find_get_current_sources,
        util_audio_to_interleaved_32f,
        util_audio_from_interleaved_32f,
        util_send_send_audio_interleaved_32f,
        recv_free_video_v2,
        recv_free_audio_v2,
        recv_capture_v2,
        send_send_video_v2,
        send_send_video_async_v2,
        send_send_audio_v2,
        util_audio_to_interleaved_16s_v2,
        util_audio_from_interleaved_16s_v2,
        util_audio_to_interleaved_32f_v2,
        util_audio_from_interleaved_32f_v2,
        recv_free_string,
        recv_ptz_is_supported,
        recv_recording_is_supported,
        recv_get_web_control,
        recv_ptz_zoom,
        recv_ptz_zoom_speed,
        recv_ptz_pan_tilt,
        recv_ptz_pan_tilt_speed,
        recv_ptz_store_preset,
        recv_ptz_recall_preset,
        recv_ptz_auto_focus,
        recv_ptz_focus,
        recv_ptz_focus_speed,
        recv_ptz_white_balance_auto,
        recv_ptz_white_balance_indoor,
        recv_ptz_white_balance_outdoor,
        recv_ptz_white_balance_oneshot,
        recv_ptz_white_balance_manual,
        recv_ptz_exposure_auto,
        recv_ptz_exposure_manual,
        recv_recording_start,
        recv_recording_stop,
        recv_recording_set_audio_level,
        recv_recording_is_recording,
        recv_recording_get_filename,
        recv_recording_get_error,
        recv_recording_get_times,
        recv_create_v3,
        recv_connect,
        framesync_create,
        framesync_destroy,
        framesync_capture_audio,
        framesync_free_audio,
        framesync_capture_video,
        framesync_free_video,
        util_send_send_audio_interleaved_32s,
        util_audio_to_interleaved_32s_v2,
        util_audio_from_interleaved_32s_v2,
        send_get_source_name,
        send_send_audio_v3,
        util_V210_to_P216,
        util_P216_to_V210,
        routing_get_no_connections,
        routing_get_source_name,
        recv_capture_v3,
        recv_free_audio_v3,
        framesync_capture_audio_v2,
        framesync_free_audio_v2,
        framesync_audio_queue_depth,
        recv_ptz_exposure_manual_v2,
        util_audio_to_interleaved_16s_v3,
        util_audio_from_interleaved_16s_v3,
        util_audio_to_interleaved_32s_v3,
        util_audio_from_interleaved_32s_v3,
        util_audio_to_interleaved_32f_v3,
        util_audio_from_interleaved_32f_v3,
        recv_get_source_name,
        recv_advertiser_create,
        recv_advertiser_destroy,
        recv_advertiser_add_receiver,
        recv_advertiser_del_receiver,
        recv_listener_create,
        recv_listener_destroy,
        recv_listener_is_connected,
        recv_listener_get_server_url,
        recv_listener_get_receivers,
        recv_listener_wait_for_receivers,
        send_advertiser_create,
        send_advertiser_destroy,
        send_advertiser_add_sender,
        send_advertiser_del_sender,
        send_listener_create,
        send_listener_destroy,
        send_listener_is_connected,
        send_listener_get_server_url,
        send_listener_get_senders,
        send_listener_wait_for_senders
    );
    let in_golden = g
        .keys()
        .filter(|k| k.starts_with("offset NDIlib_v5."))
        .count();
    assert_eq!(checked, in_golden, "every slot in the header is declared");
}

#[test]
fn structs_match_the_sdk_headers() {
    let g = &golden();
    fields!(g, "NDIlib_source_t", Source, "p_ndi_name" => p_ndi_name, "p_url_address" => p_url_address);
    fields!(g, "NDIlib_find_create_t", FindCreate,
        "show_local_sources" => show_local_sources, "p_groups" => p_groups, "p_extra_ips" => p_extra_ips);
    fields!(g, "NDIlib_recv_create_v3_t", RecvCreateV3,
        "source_to_connect_to" => source_to_connect_to, "color_format" => color_format,
        "bandwidth" => bandwidth, "allow_video_fields" => allow_video_fields,
        "p_ndi_recv_name" => p_ndi_recv_name);
    fields!(g, "NDIlib_video_frame_v2_t", VideoFrameV2,
        "xres" => xres, "yres" => yres, "FourCC" => four_cc, "frame_rate_N" => frame_rate_n,
        "frame_rate_D" => frame_rate_d, "picture_aspect_ratio" => picture_aspect_ratio,
        "frame_format_type" => frame_format_type, "timecode" => timecode, "p_data" => p_data,
        "line_stride_in_bytes" => line_stride_in_bytes, "p_metadata" => p_metadata,
        "timestamp" => timestamp);
    fields!(g, "NDIlib_audio_frame_v3_t", AudioFrameV3,
        "sample_rate" => sample_rate, "no_channels" => no_channels, "no_samples" => no_samples,
        "timecode" => timecode, "FourCC" => four_cc, "p_data" => p_data,
        "channel_stride_in_bytes" => channel_stride_in_bytes, "p_metadata" => p_metadata,
        "timestamp" => timestamp);
    fields!(g, "NDIlib_metadata_frame_t", MetadataFrame,
        "length" => length, "timecode" => timecode, "p_data" => p_data);
    fields!(g, "NDIlib_audio_frame_interleaved_16s_t", AudioFrameInterleaved16s,
        "sample_rate" => sample_rate, "no_channels" => no_channels, "no_samples" => no_samples,
        "timecode" => timecode, "reference_level" => reference_level, "p_data" => p_data);
    fields!(g, "NDIlib_audio_frame_interleaved_32s_t", AudioFrameInterleaved32s,
        "sample_rate" => sample_rate, "no_channels" => no_channels, "no_samples" => no_samples,
        "timecode" => timecode, "reference_level" => reference_level, "p_data" => p_data);
}

#[test]
fn enum_values_match_the_sdk_headers() {
    let g = &golden();
    expect(g, "value NDIlib_frame_type_none", frame_type::NONE);
    expect(g, "value NDIlib_frame_type_video", frame_type::VIDEO);
    expect(g, "value NDIlib_frame_type_audio", frame_type::AUDIO);
    expect(g, "value NDIlib_frame_type_metadata", frame_type::METADATA);
    expect(g, "value NDIlib_frame_type_error", frame_type::ERROR);
    expect(
        g,
        "value NDIlib_frame_type_status_change",
        frame_type::STATUS_CHANGE,
    );
    expect(
        g,
        "value NDIlib_frame_type_source_change",
        frame_type::SOURCE_CHANGE,
    );
    expect(
        g,
        "value NDIlib_recv_bandwidth_metadata_only",
        RecvBandwidth::MetadataOnly as i32,
    );
    expect(
        g,
        "value NDIlib_recv_bandwidth_audio_only",
        RecvBandwidth::AudioOnly as i32,
    );
    expect(
        g,
        "value NDIlib_recv_bandwidth_lowest",
        RecvBandwidth::Lowest as i32,
    );
    expect(
        g,
        "value NDIlib_recv_bandwidth_highest",
        RecvBandwidth::Highest as i32,
    );
    expect(
        g,
        "value NDIlib_recv_color_format_BGRX_BGRA",
        RECV_COLOR_FORMAT_BGRX_BGRA,
    );
    expect(g, "value NDIlib_FourCC_video_type_BGRA", FOURCC_VIDEO_BGRA);
    expect(g, "value NDIlib_FourCC_video_type_BGRX", FOURCC_VIDEO_BGRX);
    expect(g, "value NDIlib_FourCC_audio_type_FLTP", FOURCC_AUDIO_FLTP);
    expect(
        g,
        "value NDIlib_frame_format_type_progressive",
        FRAME_FORMAT_PROGRESSIVE,
    );
    expect(
        g,
        "value NDIlib_send_timecode_synthesize",
        TIMECODE_SYNTHESIZE,
    );
    expect(g, "name NDILIB_REDIST_FOLDER", REDIST_FOLDER);
    #[cfg(target_os = "linux")]
    expect(g, "name NDILIB_LIBRARY_NAME", LIBRARY_NAME);
}

#[test]
fn defaults_match_the_sdk_constructors() {
    let g = &golden();
    let flag = |b: bool| i32::from(b);

    let find = FindCreate::default();
    expect(
        g,
        "value find.show_local_sources",
        flag(find.show_local_sources),
    );
    expect(
        g,
        "value find.p_groups == nullptr",
        flag(find.p_groups.is_null()),
    );
    expect(
        g,
        "value find.p_extra_ips == nullptr",
        flag(find.p_extra_ips.is_null()),
    );

    let video = VideoFrameV2::default();
    expect(g, "value video.xres", video.xres);
    expect(g, "value video.yres", video.yres);
    expect(g, "value video.FourCC", video.four_cc);
    expect(g, "value video.frame_rate_N", video.frame_rate_n);
    expect(g, "value video.frame_rate_D", video.frame_rate_d);
    expect(g, "value video.frame_format_type", video.frame_format_type);
    expect(g, "value video.timecode", video.timecode);
    expect(
        g,
        "value video.p_data == nullptr",
        flag(video.p_data.is_null()),
    );
    expect(
        g,
        "value video.line_stride_in_bytes",
        video.line_stride_in_bytes,
    );
    expect(
        g,
        "value video.p_metadata == nullptr",
        flag(video.p_metadata.is_null()),
    );
    expect(g, "value video.timestamp", video.timestamp);

    let audio = AudioFrameV3::default();
    expect(g, "value audio.sample_rate", audio.sample_rate);
    expect(g, "value audio.no_channels", audio.no_channels);
    expect(g, "value audio.no_samples", audio.no_samples);
    expect(g, "value audio.timecode", audio.timecode);
    expect(g, "value audio.FourCC", audio.four_cc);
    expect(
        g,
        "value audio.p_data == nullptr",
        flag(audio.p_data.is_null()),
    );
    expect(
        g,
        "value audio.channel_stride_in_bytes",
        audio.channel_stride_in_bytes,
    );
    expect(
        g,
        "value audio.p_metadata == nullptr",
        flag(audio.p_metadata.is_null()),
    );
    expect(g, "value audio.timestamp", audio.timestamp);

    let metadata = MetadataFrame::default();
    expect(g, "value metadata.length", metadata.length);
    expect(g, "value metadata.timecode", metadata.timecode);
    expect(
        g,
        "value metadata.p_data == nullptr",
        flag(metadata.p_data.is_null()),
    );
}
