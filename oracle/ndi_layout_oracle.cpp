// NDI SDK layout oracle for crates/caspar-ndi.
//
// The Rust client loads the NDI runtime the way the C++ client does: it resolves
// NDIlib_v5_load and reads the function table and frame structs it returns. Those
// are C structs whose layout the Rust side redeclares by hand, so this program
// prints, from the SDK headers the C++ client vendors (src/lib/ndi/include), the
// size of every struct the client touches, the offset of each field and each
// function-table slot, the enum values it passes, and the values the C++ default
// constructors give the structs the client declares without initialising
// (NdiManager.cpp's NDIlib_find_create_t, NdiReceiver.cpp's frames). The Rust
// test tests/layout.rs compares against the golden file this writes.
//
// oracle/build.sh builds and runs it (no Qt needed; 64-bit Linux, where the
// layout is the same as on 64-bit Windows and macOS).

#include <cstddef>
#include <cstdint>
#include <cstdio>

#include <Processing.NDI.Lib.h>

#pragma GCC diagnostic ignored "-Wdeprecated-declarations"
#pragma GCC diagnostic ignored "-Winvalid-offsetof"

#define FIELD(S, F) std::printf("offset %s.%s %zu\n", #S, #F, offsetof(S, F))
#define SIZE(S) std::printf("size %s %zu\n", #S, sizeof(S))
#define VALUE(N) std::printf("value %s %lld\n", #N, static_cast<long long>(N))

int main()
{
    SIZE(NDIlib_v5);
    FIELD(NDIlib_v5, initialize);
    FIELD(NDIlib_v5, destroy);
    FIELD(NDIlib_v5, version);
    FIELD(NDIlib_v5, is_supported_CPU);
    FIELD(NDIlib_v5, find_create);
    FIELD(NDIlib_v5, find_create_v2);
    FIELD(NDIlib_v5, find_destroy);
    FIELD(NDIlib_v5, find_get_sources);
    FIELD(NDIlib_v5, send_create);
    FIELD(NDIlib_v5, send_destroy);
    FIELD(NDIlib_v5, send_send_video);
    FIELD(NDIlib_v5, send_send_video_async);
    FIELD(NDIlib_v5, send_send_audio);
    FIELD(NDIlib_v5, send_send_metadata);
    FIELD(NDIlib_v5, send_capture);
    FIELD(NDIlib_v5, send_free_metadata);
    FIELD(NDIlib_v5, send_get_tally);
    FIELD(NDIlib_v5, send_get_no_connections);
    FIELD(NDIlib_v5, send_clear_connection_metadata);
    FIELD(NDIlib_v5, send_add_connection_metadata);
    FIELD(NDIlib_v5, send_set_failover);
    FIELD(NDIlib_v5, recv_create_v2);
    FIELD(NDIlib_v5, recv_create);
    FIELD(NDIlib_v5, recv_destroy);
    FIELD(NDIlib_v5, recv_capture);
    FIELD(NDIlib_v5, recv_free_video);
    FIELD(NDIlib_v5, recv_free_audio);
    FIELD(NDIlib_v5, recv_free_metadata);
    FIELD(NDIlib_v5, recv_send_metadata);
    FIELD(NDIlib_v5, recv_set_tally);
    FIELD(NDIlib_v5, recv_get_performance);
    FIELD(NDIlib_v5, recv_get_queue);
    FIELD(NDIlib_v5, recv_clear_connection_metadata);
    FIELD(NDIlib_v5, recv_add_connection_metadata);
    FIELD(NDIlib_v5, recv_get_no_connections);
    FIELD(NDIlib_v5, routing_create);
    FIELD(NDIlib_v5, routing_destroy);
    FIELD(NDIlib_v5, routing_change);
    FIELD(NDIlib_v5, routing_clear);
    FIELD(NDIlib_v5, util_send_send_audio_interleaved_16s);
    FIELD(NDIlib_v5, util_audio_to_interleaved_16s);
    FIELD(NDIlib_v5, util_audio_from_interleaved_16s);
    FIELD(NDIlib_v5, find_wait_for_sources);
    FIELD(NDIlib_v5, find_get_current_sources);
    FIELD(NDIlib_v5, util_audio_to_interleaved_32f);
    FIELD(NDIlib_v5, util_audio_from_interleaved_32f);
    FIELD(NDIlib_v5, util_send_send_audio_interleaved_32f);
    FIELD(NDIlib_v5, recv_free_video_v2);
    FIELD(NDIlib_v5, recv_free_audio_v2);
    FIELD(NDIlib_v5, recv_capture_v2);
    FIELD(NDIlib_v5, send_send_video_v2);
    FIELD(NDIlib_v5, send_send_video_async_v2);
    FIELD(NDIlib_v5, send_send_audio_v2);
    FIELD(NDIlib_v5, util_audio_to_interleaved_16s_v2);
    FIELD(NDIlib_v5, util_audio_from_interleaved_16s_v2);
    FIELD(NDIlib_v5, util_audio_to_interleaved_32f_v2);
    FIELD(NDIlib_v5, util_audio_from_interleaved_32f_v2);
    FIELD(NDIlib_v5, recv_free_string);
    FIELD(NDIlib_v5, recv_ptz_is_supported);
    FIELD(NDIlib_v5, recv_recording_is_supported);
    FIELD(NDIlib_v5, recv_get_web_control);
    FIELD(NDIlib_v5, recv_ptz_zoom);
    FIELD(NDIlib_v5, recv_ptz_zoom_speed);
    FIELD(NDIlib_v5, recv_ptz_pan_tilt);
    FIELD(NDIlib_v5, recv_ptz_pan_tilt_speed);
    FIELD(NDIlib_v5, recv_ptz_store_preset);
    FIELD(NDIlib_v5, recv_ptz_recall_preset);
    FIELD(NDIlib_v5, recv_ptz_auto_focus);
    FIELD(NDIlib_v5, recv_ptz_focus);
    FIELD(NDIlib_v5, recv_ptz_focus_speed);
    FIELD(NDIlib_v5, recv_ptz_white_balance_auto);
    FIELD(NDIlib_v5, recv_ptz_white_balance_indoor);
    FIELD(NDIlib_v5, recv_ptz_white_balance_outdoor);
    FIELD(NDIlib_v5, recv_ptz_white_balance_oneshot);
    FIELD(NDIlib_v5, recv_ptz_white_balance_manual);
    FIELD(NDIlib_v5, recv_ptz_exposure_auto);
    FIELD(NDIlib_v5, recv_ptz_exposure_manual);
    FIELD(NDIlib_v5, recv_recording_start);
    FIELD(NDIlib_v5, recv_recording_stop);
    FIELD(NDIlib_v5, recv_recording_set_audio_level);
    FIELD(NDIlib_v5, recv_recording_is_recording);
    FIELD(NDIlib_v5, recv_recording_get_filename);
    FIELD(NDIlib_v5, recv_recording_get_error);
    FIELD(NDIlib_v5, recv_recording_get_times);
    FIELD(NDIlib_v5, recv_create_v3);
    FIELD(NDIlib_v5, recv_connect);
    FIELD(NDIlib_v5, framesync_create);
    FIELD(NDIlib_v5, framesync_destroy);
    FIELD(NDIlib_v5, framesync_capture_audio);
    FIELD(NDIlib_v5, framesync_free_audio);
    FIELD(NDIlib_v5, framesync_capture_video);
    FIELD(NDIlib_v5, framesync_free_video);
    FIELD(NDIlib_v5, util_send_send_audio_interleaved_32s);
    FIELD(NDIlib_v5, util_audio_to_interleaved_32s_v2);
    FIELD(NDIlib_v5, util_audio_from_interleaved_32s_v2);
    FIELD(NDIlib_v5, send_get_source_name);
    FIELD(NDIlib_v5, send_send_audio_v3);
    FIELD(NDIlib_v5, util_V210_to_P216);
    FIELD(NDIlib_v5, util_P216_to_V210);
    FIELD(NDIlib_v5, routing_get_no_connections);
    FIELD(NDIlib_v5, routing_get_source_name);
    FIELD(NDIlib_v5, recv_capture_v3);
    FIELD(NDIlib_v5, recv_free_audio_v3);
    FIELD(NDIlib_v5, framesync_capture_audio_v2);
    FIELD(NDIlib_v5, framesync_free_audio_v2);
    FIELD(NDIlib_v5, framesync_audio_queue_depth);
    FIELD(NDIlib_v5, recv_ptz_exposure_manual_v2);
    FIELD(NDIlib_v5, util_audio_to_interleaved_16s_v3);
    FIELD(NDIlib_v5, util_audio_from_interleaved_16s_v3);
    FIELD(NDIlib_v5, util_audio_to_interleaved_32s_v3);
    FIELD(NDIlib_v5, util_audio_from_interleaved_32s_v3);
    FIELD(NDIlib_v5, util_audio_to_interleaved_32f_v3);
    FIELD(NDIlib_v5, util_audio_from_interleaved_32f_v3);
    FIELD(NDIlib_v5, recv_get_source_name);
    FIELD(NDIlib_v5, recv_advertiser_create);
    FIELD(NDIlib_v5, recv_advertiser_destroy);
    FIELD(NDIlib_v5, recv_advertiser_add_receiver);
    FIELD(NDIlib_v5, recv_advertiser_del_receiver);
    FIELD(NDIlib_v5, recv_listener_create);
    FIELD(NDIlib_v5, recv_listener_destroy);
    FIELD(NDIlib_v5, recv_listener_is_connected);
    FIELD(NDIlib_v5, recv_listener_get_server_url);
    FIELD(NDIlib_v5, recv_listener_get_receivers);
    FIELD(NDIlib_v5, recv_listener_wait_for_receivers);
    FIELD(NDIlib_v5, send_advertiser_create);
    FIELD(NDIlib_v5, send_advertiser_destroy);
    FIELD(NDIlib_v5, send_advertiser_add_sender);
    FIELD(NDIlib_v5, send_advertiser_del_sender);
    FIELD(NDIlib_v5, send_listener_create);
    FIELD(NDIlib_v5, send_listener_destroy);
    FIELD(NDIlib_v5, send_listener_is_connected);
    FIELD(NDIlib_v5, send_listener_get_server_url);
    FIELD(NDIlib_v5, send_listener_get_senders);
    FIELD(NDIlib_v5, send_listener_wait_for_senders);
    SIZE(NDIlib_source_t);
    FIELD(NDIlib_source_t, p_ndi_name);
    FIELD(NDIlib_source_t, p_url_address);
    SIZE(NDIlib_find_create_t);
    FIELD(NDIlib_find_create_t, show_local_sources);
    FIELD(NDIlib_find_create_t, p_groups);
    FIELD(NDIlib_find_create_t, p_extra_ips);
    SIZE(NDIlib_recv_create_v3_t);
    FIELD(NDIlib_recv_create_v3_t, source_to_connect_to);
    FIELD(NDIlib_recv_create_v3_t, color_format);
    FIELD(NDIlib_recv_create_v3_t, bandwidth);
    FIELD(NDIlib_recv_create_v3_t, allow_video_fields);
    FIELD(NDIlib_recv_create_v3_t, p_ndi_recv_name);
    SIZE(NDIlib_video_frame_v2_t);
    FIELD(NDIlib_video_frame_v2_t, xres);
    FIELD(NDIlib_video_frame_v2_t, yres);
    FIELD(NDIlib_video_frame_v2_t, FourCC);
    FIELD(NDIlib_video_frame_v2_t, frame_rate_N);
    FIELD(NDIlib_video_frame_v2_t, frame_rate_D);
    FIELD(NDIlib_video_frame_v2_t, picture_aspect_ratio);
    FIELD(NDIlib_video_frame_v2_t, frame_format_type);
    FIELD(NDIlib_video_frame_v2_t, timecode);
    FIELD(NDIlib_video_frame_v2_t, p_data);
    FIELD(NDIlib_video_frame_v2_t, line_stride_in_bytes);
    FIELD(NDIlib_video_frame_v2_t, p_metadata);
    FIELD(NDIlib_video_frame_v2_t, timestamp);
    SIZE(NDIlib_audio_frame_v3_t);
    FIELD(NDIlib_audio_frame_v3_t, sample_rate);
    FIELD(NDIlib_audio_frame_v3_t, no_channels);
    FIELD(NDIlib_audio_frame_v3_t, no_samples);
    FIELD(NDIlib_audio_frame_v3_t, timecode);
    FIELD(NDIlib_audio_frame_v3_t, FourCC);
    FIELD(NDIlib_audio_frame_v3_t, p_data);
    FIELD(NDIlib_audio_frame_v3_t, channel_stride_in_bytes);
    FIELD(NDIlib_audio_frame_v3_t, p_metadata);
    FIELD(NDIlib_audio_frame_v3_t, timestamp);
    SIZE(NDIlib_metadata_frame_t);
    FIELD(NDIlib_metadata_frame_t, length);
    FIELD(NDIlib_metadata_frame_t, timecode);
    FIELD(NDIlib_metadata_frame_t, p_data);
    SIZE(NDIlib_audio_frame_interleaved_16s_t);
    FIELD(NDIlib_audio_frame_interleaved_16s_t, sample_rate);
    FIELD(NDIlib_audio_frame_interleaved_16s_t, no_channels);
    FIELD(NDIlib_audio_frame_interleaved_16s_t, no_samples);
    FIELD(NDIlib_audio_frame_interleaved_16s_t, timecode);
    FIELD(NDIlib_audio_frame_interleaved_16s_t, reference_level);
    FIELD(NDIlib_audio_frame_interleaved_16s_t, p_data);
    SIZE(NDIlib_audio_frame_interleaved_32s_t);
    FIELD(NDIlib_audio_frame_interleaved_32s_t, sample_rate);
    FIELD(NDIlib_audio_frame_interleaved_32s_t, no_channels);
    FIELD(NDIlib_audio_frame_interleaved_32s_t, no_samples);
    FIELD(NDIlib_audio_frame_interleaved_32s_t, timecode);
    FIELD(NDIlib_audio_frame_interleaved_32s_t, reference_level);
    FIELD(NDIlib_audio_frame_interleaved_32s_t, p_data);

    VALUE(NDIlib_frame_type_none);
    VALUE(NDIlib_frame_type_video);
    VALUE(NDIlib_frame_type_audio);
    VALUE(NDIlib_frame_type_metadata);
    VALUE(NDIlib_frame_type_error);
    VALUE(NDIlib_frame_type_status_change);
    VALUE(NDIlib_frame_type_source_change);
    VALUE(NDIlib_recv_bandwidth_metadata_only);
    VALUE(NDIlib_recv_bandwidth_audio_only);
    VALUE(NDIlib_recv_bandwidth_lowest);
    VALUE(NDIlib_recv_bandwidth_highest);
    VALUE(NDIlib_recv_color_format_BGRX_BGRA);
    VALUE(NDIlib_FourCC_video_type_BGRA);
    VALUE(NDIlib_FourCC_video_type_BGRX);
    VALUE(NDIlib_FourCC_audio_type_FLTP);
    VALUE(NDIlib_frame_format_type_progressive);
    VALUE(NDIlib_send_timecode_synthesize);

    // What the client's default-constructed structs hold.
    NDIlib_find_create_t find;
    VALUE(find.show_local_sources);
    VALUE(find.p_groups == nullptr);
    VALUE(find.p_extra_ips == nullptr);

    NDIlib_video_frame_v2_t video;
    VALUE(video.xres);
    VALUE(video.yres);
    VALUE(video.FourCC);
    VALUE(video.frame_rate_N);
    VALUE(video.frame_rate_D);
    VALUE(video.frame_format_type);
    VALUE(video.timecode);
    VALUE(video.p_data == nullptr);
    VALUE(video.line_stride_in_bytes);
    VALUE(video.p_metadata == nullptr);
    VALUE(video.timestamp);

    NDIlib_audio_frame_v3_t audio;
    VALUE(audio.sample_rate);
    VALUE(audio.no_channels);
    VALUE(audio.no_samples);
    VALUE(audio.timecode);
    VALUE(audio.FourCC);
    VALUE(audio.p_data == nullptr);
    VALUE(audio.channel_stride_in_bytes);
    VALUE(audio.p_metadata == nullptr);
    VALUE(audio.timestamp);

    NDIlib_metadata_frame_t metadata;
    VALUE(metadata.length);
    VALUE(metadata.timecode);
    VALUE(metadata.p_data == nullptr);

    std::printf("name NDILIB_LIBRARY_NAME %s\n", NDILIB_LIBRARY_NAME);
    std::printf("name NDILIB_REDIST_FOLDER %s\n", NDILIB_REDIST_FOLDER);
    return 0;
}
