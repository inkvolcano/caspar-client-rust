//! The Inspector's property names on caspar-commands' [`Command`]: what
//! `cx.get(item, "transitionDuration")` reads and `cx.set` writes. A name is
//! the C++ getter without `get` (`getTransitionDuration()` is
//! `"transitionDuration"`), on the command's own class first and then on
//! `AbstractCommand`.
//!
//! Generated from the command sources by `tools/gen-inspector-props.py`:
//! run it again when a command gains or loses a property.

use caspar_commands::{Command, CommandBase};

use crate::host::{KeyValue, Value};

/// caspar-commands keeps its own copy of `KeyValueModel` until it is
/// reconciled with caspar-db's; the panel works on caspar-db's.
fn to_panel(rows: &[caspar_commands::KeyValueModel]) -> Vec<KeyValue> {
    rows.iter()
        .map(|r| KeyValue::with_mode(r.key(), r.value(), r.mode(), r.cycle_values()))
        .collect()
}

fn to_command(rows: &[KeyValue]) -> Vec<caspar_commands::KeyValueModel> {
    rows.iter()
        .map(|r| {
            caspar_commands::KeyValueModel::with_mode(&r.key, &r.value, r.mode, &r.cycle_values)
        })
        .collect()
}

fn get_base(b: &CommandBase, property: &str) -> Value {
    match property {
        "allowGpi" => Value::Bool(b.allow_gpi()),
        "allowRemoteTriggering" => Value::Bool(b.allow_remote_triggering()),
        "baseChannel" => Value::Int(b.base_channel()),
        "channel" => Value::Int(b.channel()),
        "cloneGroupId" => Value::Text(b.clone_group_id().to_string()),
        "delay" => Value::Int(b.delay()),
        "disabled" => Value::Bool(b.disabled()),
        "duration" => Value::Int(b.duration()),
        "fireAt" => Value::Text(b.fire_at().to_string()),
        "note" => Value::Text(b.note().to_string()),
        "referenceImage" => Value::Text(b.reference_image().to_string()),
        "remoteTriggerId" => Value::Text(b.remote_trigger_id().to_string()),
        "showInSimpleMode" => Value::Bool(b.show_in_simple_mode()),
        "simpleModeGroupInvokes" => Value::Bool(b.simple_mode_group_invokes()),
        "simpleModeHeight" => Value::Int(b.simple_mode_height()),
        "simpleModeIcon" => Value::Text(b.simple_mode_icon().to_string()),
        "simpleModeLabelSize" => Value::Int(b.simple_mode_label_size()),
        "simpleModeNextButton" => Value::Bool(b.simple_mode_next_button()),
        "simpleModeSlot" => Value::Int(b.simple_mode_slot()),
        "simpleModeWidth" => Value::Int(b.simple_mode_width()),
        "storyId" => Value::Text(b.story_id().to_string()),
        "triggerBank" => Value::Int(b.trigger_bank()),
        "videolayer" => Value::Int(b.videolayer()),
        _ => Value::None,
    }
}

fn set_base(b: &mut CommandBase, property: &str, value: &Value) -> bool {
    match property {
        "allowGpi" => {
            b.set_allow_gpi(value.as_bool());
            true
        }
        "allowRemoteTriggering" => {
            b.set_allow_remote_triggering(value.as_bool());
            true
        }
        "channel" => {
            b.set_channel(value.as_int());
            true
        }
        "cloneGroupId" => {
            b.set_clone_group_id(&value.as_text());
            true
        }
        "delay" => {
            b.set_delay(value.as_int());
            true
        }
        "disabled" => {
            b.set_disabled(value.as_bool());
            true
        }
        "duration" => {
            b.set_duration(value.as_int());
            true
        }
        "fireAt" => {
            b.set_fire_at(&value.as_text());
            true
        }
        "note" => {
            b.set_note(&value.as_text());
            true
        }
        "referenceImage" => {
            b.set_reference_image(&value.as_text());
            true
        }
        "remoteTriggerId" => {
            b.set_remote_trigger_id(&value.as_text());
            true
        }
        "showInSimpleMode" => {
            b.set_show_in_simple_mode(value.as_bool());
            true
        }
        "simpleModeGroupInvokes" => {
            b.set_simple_mode_group_invokes(value.as_bool());
            true
        }
        "simpleModeHeight" => {
            b.set_simple_mode_height(value.as_int());
            true
        }
        "simpleModeIcon" => {
            b.set_simple_mode_icon(&value.as_text());
            true
        }
        "simpleModeLabelSize" => {
            b.set_simple_mode_label_size(value.as_int());
            true
        }
        "simpleModeNextButton" => {
            b.set_simple_mode_next_button(value.as_bool());
            true
        }
        "simpleModeSlot" => {
            b.set_simple_mode_slot(value.as_int());
            true
        }
        "simpleModeWidth" => {
            b.set_simple_mode_width(value.as_int());
            true
        }
        "storyId" => {
            b.set_story_id(&value.as_text());
            true
        }
        "triggerBank" => {
            b.set_trigger_bank(value.as_int());
            true
        }
        "videolayer" => {
            b.set_videolayer(value.as_int());
            true
        }
        _ => false,
    }
}

/// The property's value, or [`Value::None`] for a name the command does not have.
pub fn get(command: &Command, property: &str) -> Value {
    #[allow(unreachable_patterns)]
    let own = match command {
        Command::Anchor(c) => match property {
            "defer" => Value::Bool(c.defer()),
            "positionX" => Value::Float(c.position_x()),
            "positionY" => Value::Float(c.position_y()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::Audio(c) => match property {
            "audioName" => Value::Text(c.audio_name().to_string()),
            "direction" => Value::Text(c.direction().to_string()),
            "loop" => Value::Bool(c.looping()),
            "transform" => Value::Transform(Box::new(c.transform().clone())),
            "transition" => Value::Text(c.transition().to_string()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            "useAuto" => Value::Bool(c.use_auto()),
            _ => Value::None,
        },
        Command::BlendMode(c) => match property {
            "blendMode" => Value::Text(c.blend_mode().to_string()),
            _ => Value::None,
        },
        Command::Brightness(c) => match property {
            "brightness" => Value::Float(c.brightness()),
            "defer" => Value::Bool(c.defer()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::Chroma(c) => match property {
            "key" => Value::Text(c.key().to_string()),
            "spill" => Value::Float(c.spill()),
            "spread" => Value::Float(c.spread()),
            "threshold" => Value::Float(c.threshold()),
            _ => Value::None,
        },
        Command::ClearOutput(c) => match property {
            "clearChannel" => Value::Bool(c.clear_channel()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            _ => Value::None,
        },
        Command::Clip(c) => match property {
            "defer" => Value::Bool(c.defer()),
            "height" => Value::Float(c.height()),
            "left" => Value::Float(c.left()),
            "top" => Value::Float(c.top()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "tween" => Value::Text(c.tween().to_string()),
            "width" => Value::Float(c.width()),
            _ => Value::None,
        },
        Command::Contrast(c) => match property {
            "contrast" => Value::Float(c.contrast()),
            "defer" => Value::Bool(c.defer()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::Crop(c) => match property {
            "bottom" => Value::Float(c.bottom()),
            "defer" => Value::Bool(c.defer()),
            "left" => Value::Float(c.left()),
            "right" => Value::Float(c.right()),
            "top" => Value::Float(c.top()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::Custom(c) => match property {
            "clearChannelCommand" => Value::Text(c.clear_channel_command().to_string()),
            "clearCommand" => Value::Text(c.clear_command().to_string()),
            "clearVideolayerCommand" => Value::Text(c.clear_videolayer_command().to_string()),
            "invokeCommand" => Value::Text(c.invoke_command().to_string()),
            "loadCommand" => Value::Text(c.load_command().to_string()),
            "nextCommand" => Value::Text(c.next_command().to_string()),
            "pauseCommand" => Value::Text(c.pause_command().to_string()),
            "playCommand" => Value::Text(c.play_command().to_string()),
            "previewCommand" => Value::Text(c.preview_command().to_string()),
            "stopCommand" => Value::Text(c.stop_command().to_string()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "updateCommand" => Value::Text(c.update_command().to_string()),
            _ => Value::None,
        },
        Command::DeckLinkInput(c) => match property {
            "device" => Value::Int(c.device()),
            "direction" => Value::Text(c.direction().to_string()),
            "format" => Value::Text(c.format().to_string()),
            "transition" => Value::Text(c.transition().to_string()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::FadeToBlack(c) => match property {
            "color" => Value::Text(c.color().to_string()),
            "direction" => Value::Text(c.direction().to_string()),
            "transition" => Value::Text(c.transition().to_string()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            "useAuto" => Value::Bool(c.use_auto()),
            _ => Value::None,
        },
        Command::FileRecorder(c) => match property {
            "codec" => Value::Text(c.codec().to_string()),
            "output" => Value::Text(c.output().to_string()),
            "preset" => Value::Text(c.preset().to_string()),
            "withAlpha" => Value::Bool(c.with_alpha()),
            _ => Value::None,
        },
        Command::Fill(c) => match property {
            "defer" => Value::Bool(c.defer()),
            "positionX" => Value::Float(c.position_x()),
            "positionY" => Value::Float(c.position_y()),
            "scaleX" => Value::Float(c.scale_x()),
            "scaleY" => Value::Float(c.scale_y()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            "useMipmap" => Value::Bool(c.use_mipmap()),
            _ => Value::None,
        },
        Command::Gateway(c) => match property {
            "conditionEnabled" => Value::Bool(c.condition_enabled()),
            "conditionExitLabel" => Value::Text(c.condition_exit_label().to_string()),
            "conditionHour" => Value::Int(c.condition_hour()),
            "conditionMinute" => Value::Int(c.condition_minute()),
            "conditionOperator" => Value::Int(c.condition_operator()),
            "conditionSecond" => Value::Int(c.condition_second()),
            "exitLabel" => Value::Text(c.exit_label().to_string()),
            "gatewayId" => Value::Text(c.gateway_id().to_string()),
            "isExit" => Value::Bool(c.is_exit()),
            "selectedExitLabel" => Value::Text(c.selected_exit_label().to_string()),
            _ => Value::None,
        },
        Command::GpiOutput(c) => match property {
            "gpoPort" => Value::Int(c.gpo_port()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            _ => Value::None,
        },
        Command::Grid(c) => match property {
            "defer" => Value::Bool(c.defer()),
            "grid" => Value::Int(c.grid()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::Group(c) => match property {
            "autoLoop" => Value::Bool(c.auto_loop()),
            "autoLoopDelay" => Value::Int(c.auto_loop_delay()),
            "autoPlay" => Value::Bool(c.auto_play()),
            "dropdownIndex" => Value::Int(c.dropdown_index()),
            "loop" => Value::Bool(c.looping()),
            "notes" => Value::Text(c.notes().to_string()),
            "treatAsDropdown" => Value::Bool(c.treat_as_dropdown()),
            "treatAsShotbox" => Value::Bool(c.treat_as_shotbox()),
            "watchChannel" => Value::Int(c.watch_channel()),
            "watchEnabled" => Value::Bool(c.watch_enabled()),
            "watchFolder" => Value::Text(c.watch_folder().to_string()),
            "watchLayer" => Value::Int(c.watch_layer()),
            "watchSeen" => Value::TextList(c.watch_seen().to_vec()),
            "watchServer" => Value::Text(c.watch_server().to_string()),
            _ => Value::None,
        },
        Command::Html(c) => match property {
            "direction" => Value::Text(c.direction().to_string()),
            "freezeOnLoad" => Value::Bool(c.freeze_on_load()),
            "transform" => Value::Transform(Box::new(c.transform().clone())),
            "transition" => Value::Text(c.transition().to_string()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            "url" => Value::Text(c.url().to_string()),
            "useAuto" => Value::Bool(c.use_auto()),
            _ => Value::None,
        },
        Command::HttpGet(c) => match property {
            "httpDataModels" => Value::KeyValues(to_panel(c.http_data_models())),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "url" => Value::Text(c.url().to_string()),
            _ => Value::None,
        },
        Command::HttpPost(c) => match property {
            "httpDataModels" => Value::KeyValues(to_panel(c.http_data_models())),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "url" => Value::Text(c.url().to_string()),
            _ => Value::None,
        },
        Command::ImageScroller(c) => match property {
            "blur" => Value::Int(c.blur()),
            "imageScrollerName" => Value::Text(c.image_scroller_name().to_string()),
            "premultiply" => Value::Bool(c.premultiply()),
            "progressive" => Value::Bool(c.progressive()),
            "speed" => Value::Int(c.speed()),
            "transform" => Value::Transform(Box::new(c.transform().clone())),
            _ => Value::None,
        },
        Command::Keyer(c) => match property {
            "defer" => Value::Bool(c.defer()),
            _ => Value::None,
        },
        Command::Levels(c) => match property {
            "defer" => Value::Bool(c.defer()),
            "gamma" => Value::Float(c.gamma()),
            "maxIn" => Value::Float(c.max_in()),
            "maxOut" => Value::Float(c.max_out()),
            "minIn" => Value::Float(c.min_in()),
            "minOut" => Value::Float(c.min_out()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::Movie(c) => match property {
            "autoLoop" => Value::Bool(c.auto_loop()),
            "autoLoopDelay" => Value::Int(c.auto_loop_delay()),
            "autoPlay" => Value::Bool(c.auto_play()),
            "direction" => Value::Text(c.direction().to_string()),
            "freezeOnLoad" => Value::Bool(c.freeze_on_load()),
            "length" => Value::Int(c.length()),
            "loop" => Value::Bool(c.looping()),
            "seek" => Value::Int(c.seek()),
            "transform" => Value::Transform(Box::new(c.transform().clone())),
            "transition" => Value::Text(c.transition().to_string()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            "videoName" => Value::Text(c.video_name().to_string()),
            _ => Value::None,
        },
        Command::NdiInput(c) => match property {
            "direction" => Value::Text(c.direction().to_string()),
            "lowBandwidth" => Value::Bool(c.low_bandwidth()),
            "source" => Value::Text(c.source().to_string()),
            "transition" => Value::Text(c.transition().to_string()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::Opacity(c) => match property {
            "defer" => Value::Bool(c.defer()),
            "opacity" => Value::Float(c.opacity()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::OscOutput(c) => match property {
            "message" => Value::Text(c.message().to_string()),
            "output" => Value::Text(c.output().to_string()),
            "path" => Value::Text(c.path().to_string()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "type" => Value::Text(c.osc_type().to_string()),
            "useBundle" => Value::Bool(c.use_bundle()),
            _ => Value::None,
        },
        Command::Perspective(c) => match property {
            "defer" => Value::Bool(c.defer()),
            "lowerLeftX" => Value::Float(c.lower_left_x()),
            "lowerLeftY" => Value::Float(c.lower_left_y()),
            "lowerRightX" => Value::Float(c.lower_right_x()),
            "lowerRightY" => Value::Float(c.lower_right_y()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            "upperLeftX" => Value::Float(c.upper_left_x()),
            "upperLeftY" => Value::Float(c.upper_left_y()),
            "upperRightX" => Value::Float(c.upper_right_x()),
            "upperRightY" => Value::Float(c.upper_right_y()),
            "useMipmap" => Value::Bool(c.use_mipmap()),
            _ => Value::None,
        },
        Command::Playout(c) => match property {
            "playoutCommand" => Value::Text(c.playout_command().to_string()),
            _ => Value::None,
        },
        Command::Print(c) => match property {
            "output" => Value::Text(c.output().to_string()),
            _ => Value::None,
        },
        Command::Rotation(c) => match property {
            "defer" => Value::Bool(c.defer()),
            "rotation" => Value::Float(c.rotation()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::RouteChannel(c) => match property {
            "fromChannel" => Value::Int(c.from_channel()),
            "outputDelay" => Value::Int(c.output_delay()),
            _ => Value::None,
        },
        Command::RouteVideolayer(c) => match property {
            "fromChannel" => Value::Int(c.from_channel()),
            "fromVideolayer" => Value::Int(c.from_videolayer()),
            "outputDelay" => Value::Int(c.output_delay()),
            _ => Value::None,
        },
        Command::Saturation(c) => match property {
            "defer" => Value::Bool(c.defer()),
            "saturation" => Value::Float(c.saturation()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "tween" => Value::Text(c.tween().to_string()),
            _ => Value::None,
        },
        Command::Shell(c) => match property {
            "commandLine" => Value::Text(c.command_line().to_string()),
            "timeout" => Value::Int(c.timeout()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "waitForFinish" => Value::Bool(c.wait_for_finish()),
            "workingDirectory" => Value::Text(c.working_directory().to_string()),
            _ => Value::None,
        },
        Command::SolidColor(c) => match property {
            "color" => Value::Text(c.color().to_string()),
            "direction" => Value::Text(c.direction().to_string()),
            "premultipliedColor" => Value::Text(c.premultiplied_color().to_string()),
            "transition" => Value::Text(c.transition().to_string()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            "useAuto" => Value::Bool(c.use_auto()),
            _ => Value::None,
        },
        Command::Still(c) => match property {
            "autoLoop" => Value::Bool(c.auto_loop()),
            "autoLoopDelay" => Value::Int(c.auto_loop_delay()),
            "autoPlay" => Value::Bool(c.auto_play()),
            "direction" => Value::Text(c.direction().to_string()),
            "imageName" => Value::Text(c.image_name().to_string()),
            "transform" => Value::Transform(Box::new(c.transform().clone())),
            "transition" => Value::Text(c.transition().to_string()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "tween" => Value::Text(c.tween().to_string()),
            "useAuto" => Value::Bool(c.use_auto()),
            _ => Value::None,
        },
        Command::Template(c) => match property {
            "autoLoop" => Value::Bool(c.auto_loop()),
            "autoLoopDelay" => Value::Int(c.auto_loop_delay()),
            "autoPlay" => Value::Bool(c.auto_play()),
            "flashlayer" => Value::Int(c.flashlayer()),
            "invoke" => Value::Text(c.invoke().to_string()),
            "invokeCount" => Value::Int(c.invoke_count()),
            "invokeHotkeyIndex" => Value::Int(c.invoke_hotkey_index()),
            "invokeLabels" => Value::TextList(c.invoke_labels().to_vec()),
            "invokes" => Value::TextList(c.invokes().to_vec()),
            "newlineBehavior" => Value::Int(c.newline_behavior()),
            "sendAsJson" => Value::Bool(c.send_as_json()),
            "templateData" => Value::Text(c.template_data().to_string()),
            "templateDataModels" => Value::KeyValues(to_panel(c.template_data_models())),
            "templateName" => Value::Text(c.template_name().to_string()),
            "transform" => Value::Transform(Box::new(c.transform().clone())),
            "triggerOnNext" => Value::Bool(c.trigger_on_next()),
            "useStoredData" => Value::Bool(c.use_stored_data()),
            "useUppercaseData" => Value::Bool(c.use_uppercase_data()),
            _ => Value::None,
        },
        Command::Volume(c) => match property {
            "defer" => Value::Bool(c.defer()),
            "transitionDuration" => Value::Int(c.transition_duration()),
            "tween" => Value::Text(c.tween().to_string()),
            "volume" => Value::Float(c.volume()),
            _ => Value::None,
        },
        _ => Value::None,
    };
    match own {
        Value::None => get_base(command.base(), property),
        own => own,
    }
}

/// Writes the property through its setter, so the command's change signals
/// fire as in the C++. False for a name the command does not have.
pub fn set(command: &mut Command, property: &str, value: &Value) -> bool {
    #[allow(unreachable_patterns)]
    let own = match command {
        Command::Anchor(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "positionX" => {
                c.set_position_x(value.as_float());
                true
            }
            "positionY" => {
                c.set_position_y(value.as_float());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Audio(c) => match property {
            "audioName" => {
                c.set_audio_name(&value.as_text());
                true
            }
            "direction" => {
                c.set_direction(&value.as_text());
                true
            }
            "loop" => {
                c.set_loop(value.as_bool());
                true
            }
            "transform" => {
                if let Value::Transform(t) = value {
                    *c.transform_mut() = (**t).clone();
                }
                true
            }
            "transition" => {
                c.set_transition(&value.as_text());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            "useAuto" => {
                c.set_use_auto(value.as_bool());
                true
            }
            _ => false,
        },
        Command::BlendMode(c) => match property {
            "blendMode" => {
                c.set_blend_mode(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Brightness(c) => match property {
            "brightness" => {
                c.set_brightness(value.as_float());
                true
            }
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Chroma(c) => match property {
            "key" => {
                c.set_key(&value.as_text());
                true
            }
            "spill" => {
                c.set_spill(value.as_float());
                true
            }
            "spread" => {
                c.set_spread(value.as_float());
                true
            }
            "threshold" => {
                c.set_threshold(value.as_float());
                true
            }
            _ => false,
        },
        Command::ClearOutput(c) => match property {
            "clearChannel" => {
                c.set_clear_channel(value.as_bool());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            _ => false,
        },
        Command::Clip(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "height" => {
                c.set_height(value.as_float());
                true
            }
            "left" => {
                c.set_left(value.as_float());
                true
            }
            "top" => {
                c.set_top(value.as_float());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            "width" => {
                c.set_width(value.as_float());
                true
            }
            _ => false,
        },
        Command::Contrast(c) => match property {
            "contrast" => {
                c.set_contrast(value.as_float());
                true
            }
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Crop(c) => match property {
            "bottom" => {
                c.set_bottom(value.as_float());
                true
            }
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "left" => {
                c.set_left(value.as_float());
                true
            }
            "right" => {
                c.set_right(value.as_float());
                true
            }
            "top" => {
                c.set_top(value.as_float());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Custom(c) => match property {
            "clearChannelCommand" => {
                c.set_clear_channel_command(&value.as_text());
                true
            }
            "clearCommand" => {
                c.set_clear_command(&value.as_text());
                true
            }
            "clearVideolayerCommand" => {
                c.set_clear_videolayer_command(&value.as_text());
                true
            }
            "invokeCommand" => {
                c.set_invoke_command(&value.as_text());
                true
            }
            "loadCommand" => {
                c.set_load_command(&value.as_text());
                true
            }
            "nextCommand" => {
                c.set_next_command(&value.as_text());
                true
            }
            "pauseCommand" => {
                c.set_pause_command(&value.as_text());
                true
            }
            "playCommand" => {
                c.set_play_command(&value.as_text());
                true
            }
            "previewCommand" => {
                c.set_preview_command(&value.as_text());
                true
            }
            "stopCommand" => {
                c.set_stop_command(&value.as_text());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "updateCommand" => {
                c.set_update_command(&value.as_text());
                true
            }
            _ => false,
        },
        Command::DeckLinkInput(c) => match property {
            "device" => {
                c.set_device(value.as_int());
                true
            }
            "direction" => {
                c.set_direction(&value.as_text());
                true
            }
            "format" => {
                c.set_format(&value.as_text());
                true
            }
            "transition" => {
                c.set_transition(&value.as_text());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::FadeToBlack(c) => match property {
            "direction" => {
                c.set_direction(&value.as_text());
                true
            }
            "transition" => {
                c.set_transition(&value.as_text());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            "useAuto" => {
                c.set_use_auto(value.as_bool());
                true
            }
            _ => false,
        },
        Command::FileRecorder(c) => match property {
            "codec" => {
                c.set_codec(&value.as_text());
                true
            }
            "output" => {
                c.set_output(&value.as_text());
                true
            }
            "preset" => {
                c.set_preset(&value.as_text());
                true
            }
            "withAlpha" => {
                c.set_with_alpha(value.as_bool());
                true
            }
            _ => false,
        },
        Command::Fill(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "positionX" => {
                c.set_position_x(value.as_float());
                true
            }
            "positionY" => {
                c.set_position_y(value.as_float());
                true
            }
            "scaleX" => {
                c.set_scale_x(value.as_float());
                true
            }
            "scaleY" => {
                c.set_scale_y(value.as_float());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            "useMipmap" => {
                c.set_use_mipmap(value.as_bool());
                true
            }
            _ => false,
        },
        Command::Gateway(c) => match property {
            "conditionEnabled" => {
                c.set_condition_enabled(value.as_bool());
                true
            }
            "conditionExitLabel" => {
                c.set_condition_exit_label(&value.as_text());
                true
            }
            "conditionHour" => {
                c.set_condition_hour(value.as_int());
                true
            }
            "conditionMinute" => {
                c.set_condition_minute(value.as_int());
                true
            }
            "conditionOperator" => {
                c.set_condition_operator(value.as_int());
                true
            }
            "conditionSecond" => {
                c.set_condition_second(value.as_int());
                true
            }
            "exitLabel" => {
                c.set_exit_label(&value.as_text());
                true
            }
            "gatewayId" => {
                c.set_gateway_id(&value.as_text());
                true
            }
            "isExit" => {
                c.set_is_exit(value.as_bool());
                true
            }
            "selectedExitLabel" => {
                c.set_selected_exit_label(&value.as_text());
                true
            }
            _ => false,
        },
        Command::GpiOutput(c) => match property {
            "gpoPort" => {
                c.set_gpo_port(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            _ => false,
        },
        Command::Grid(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "grid" => {
                c.set_grid(value.as_int());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Group(c) => match property {
            "autoLoop" => {
                c.set_auto_loop(value.as_bool());
                true
            }
            "autoLoopDelay" => {
                c.set_auto_loop_delay(value.as_int());
                true
            }
            "autoPlay" => {
                c.set_auto_play(value.as_bool());
                true
            }
            "dropdownIndex" => {
                c.set_dropdown_index(value.as_int());
                true
            }
            "loop" => {
                c.set_loop(value.as_bool());
                true
            }
            "notes" => {
                c.set_notes(&value.as_text());
                true
            }
            "treatAsDropdown" => {
                c.set_treat_as_dropdown(value.as_bool());
                true
            }
            "treatAsShotbox" => {
                c.set_treat_as_shotbox(value.as_bool());
                true
            }
            "watchChannel" => {
                c.set_watch_channel(value.as_int());
                true
            }
            "watchEnabled" => {
                c.set_watch_enabled(value.as_bool());
                true
            }
            "watchFolder" => {
                c.set_watch_folder(&value.as_text());
                true
            }
            "watchLayer" => {
                c.set_watch_layer(value.as_int());
                true
            }
            "watchSeen" => {
                c.set_watch_seen(value.as_text_list());
                true
            }
            "watchServer" => {
                c.set_watch_server(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Html(c) => match property {
            "direction" => {
                c.set_direction(&value.as_text());
                true
            }
            "freezeOnLoad" => {
                c.set_freeze_on_load(value.as_bool());
                true
            }
            "transform" => {
                if let Value::Transform(t) = value {
                    *c.transform_mut() = (**t).clone();
                }
                true
            }
            "transition" => {
                c.set_transition(&value.as_text());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            "url" => {
                c.set_url(&value.as_text());
                true
            }
            "useAuto" => {
                c.set_use_auto(value.as_bool());
                true
            }
            _ => false,
        },
        Command::HttpGet(c) => match property {
            "httpDataModels" => {
                c.set_http_data_models(to_command(&value.as_key_values()));
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "url" => {
                c.set_url(&value.as_text());
                true
            }
            _ => false,
        },
        Command::HttpPost(c) => match property {
            "httpDataModels" => {
                c.set_http_data_models(to_command(&value.as_key_values()));
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "url" => {
                c.set_url(&value.as_text());
                true
            }
            _ => false,
        },
        Command::ImageScroller(c) => match property {
            "blur" => {
                c.set_blur(value.as_int());
                true
            }
            "imageScrollerName" => {
                c.set_image_scroller_name(&value.as_text());
                true
            }
            "premultiply" => {
                c.set_premultiply(value.as_bool());
                true
            }
            "progressive" => {
                c.set_progressive(value.as_bool());
                true
            }
            "speed" => {
                c.set_speed(value.as_int());
                true
            }
            "transform" => {
                if let Value::Transform(t) = value {
                    *c.transform_mut() = (**t).clone();
                }
                true
            }
            _ => false,
        },
        Command::Keyer(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            _ => false,
        },
        Command::Levels(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "gamma" => {
                c.set_gamma(value.as_float());
                true
            }
            "maxIn" => {
                c.set_max_in(value.as_float());
                true
            }
            "maxOut" => {
                c.set_max_out(value.as_float());
                true
            }
            "minIn" => {
                c.set_min_in(value.as_float());
                true
            }
            "minOut" => {
                c.set_min_out(value.as_float());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Movie(c) => match property {
            "autoLoop" => {
                c.set_auto_loop(value.as_bool());
                true
            }
            "autoLoopDelay" => {
                c.set_auto_loop_delay(value.as_int());
                true
            }
            "autoPlay" => {
                c.set_auto_play(value.as_bool());
                true
            }
            "direction" => {
                c.set_direction(&value.as_text());
                true
            }
            "freezeOnLoad" => {
                c.set_freeze_on_load(value.as_bool());
                true
            }
            "length" => {
                c.set_length(value.as_int());
                true
            }
            "loop" => {
                c.set_loop(value.as_bool());
                true
            }
            "seek" => {
                c.set_seek(value.as_int());
                true
            }
            "transform" => {
                if let Value::Transform(t) = value {
                    *c.transform_mut() = (**t).clone();
                }
                true
            }
            "transition" => {
                c.set_transition(&value.as_text());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            "videoName" => {
                c.set_video_name(&value.as_text());
                true
            }
            _ => false,
        },
        Command::NdiInput(c) => match property {
            "direction" => {
                c.set_direction(&value.as_text());
                true
            }
            "lowBandwidth" => {
                c.set_low_bandwidth(value.as_bool());
                true
            }
            "source" => {
                c.set_source(&value.as_text());
                true
            }
            "transition" => {
                c.set_transition(&value.as_text());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Opacity(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "opacity" => {
                c.set_opacity(value.as_float());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::OscOutput(c) => match property {
            "message" => {
                c.set_message(&value.as_text());
                true
            }
            "output" => {
                c.set_output(&value.as_text());
                true
            }
            "path" => {
                c.set_path(&value.as_text());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "type" => {
                c.set_type(&value.as_text());
                true
            }
            "useBundle" => {
                c.set_use_bundle(value.as_bool());
                true
            }
            _ => false,
        },
        Command::Perspective(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "lowerLeftX" => {
                c.set_lower_left_x(value.as_float());
                true
            }
            "lowerLeftY" => {
                c.set_lower_left_y(value.as_float());
                true
            }
            "lowerRightX" => {
                c.set_lower_right_x(value.as_float());
                true
            }
            "lowerRightY" => {
                c.set_lower_right_y(value.as_float());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            "upperLeftX" => {
                c.set_upper_left_x(value.as_float());
                true
            }
            "upperLeftY" => {
                c.set_upper_left_y(value.as_float());
                true
            }
            "upperRightX" => {
                c.set_upper_right_x(value.as_float());
                true
            }
            "upperRightY" => {
                c.set_upper_right_y(value.as_float());
                true
            }
            "useMipmap" => {
                c.set_use_mipmap(value.as_bool());
                true
            }
            _ => false,
        },
        Command::Playout(c) => match property {
            "playoutCommand" => {
                c.set_playout_command(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Print(c) => match property {
            "output" => {
                c.set_output(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Rotation(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "rotation" => {
                c.set_rotation(value.as_float());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::RouteChannel(c) => match property {
            "fromChannel" => {
                c.set_from_channel(value.as_int());
                true
            }
            "outputDelay" => {
                c.set_output_delay(value.as_int());
                true
            }
            _ => false,
        },
        Command::RouteVideolayer(c) => match property {
            "fromChannel" => {
                c.set_from_channel(value.as_int());
                true
            }
            "fromVideolayer" => {
                c.set_from_videolayer(value.as_int());
                true
            }
            "outputDelay" => {
                c.set_output_delay(value.as_int());
                true
            }
            _ => false,
        },
        Command::Saturation(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "saturation" => {
                c.set_saturation(value.as_float());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            _ => false,
        },
        Command::Shell(c) => match property {
            "commandLine" => {
                c.set_command_line(&value.as_text());
                true
            }
            "timeout" => {
                c.set_timeout(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "waitForFinish" => {
                c.set_wait_for_finish(value.as_bool());
                true
            }
            "workingDirectory" => {
                c.set_working_directory(&value.as_text());
                true
            }
            _ => false,
        },
        Command::SolidColor(c) => match property {
            "color" => {
                c.set_color(&value.as_text());
                true
            }
            "direction" => {
                c.set_direction(&value.as_text());
                true
            }
            "transition" => {
                c.set_transition(&value.as_text());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            "useAuto" => {
                c.set_use_auto(value.as_bool());
                true
            }
            _ => false,
        },
        Command::Still(c) => match property {
            "autoLoop" => {
                c.set_auto_loop(value.as_bool());
                true
            }
            "autoLoopDelay" => {
                c.set_auto_loop_delay(value.as_int());
                true
            }
            "autoPlay" => {
                c.set_auto_play(value.as_bool());
                true
            }
            "direction" => {
                c.set_direction(&value.as_text());
                true
            }
            "imageName" => {
                c.set_image_name(&value.as_text());
                true
            }
            "transform" => {
                if let Value::Transform(t) = value {
                    *c.transform_mut() = (**t).clone();
                }
                true
            }
            "transition" => {
                c.set_transition(&value.as_text());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            "useAuto" => {
                c.set_use_auto(value.as_bool());
                true
            }
            _ => false,
        },
        Command::Template(c) => match property {
            "autoLoop" => {
                c.set_auto_loop(value.as_bool());
                true
            }
            "autoLoopDelay" => {
                c.set_auto_loop_delay(value.as_int());
                true
            }
            "autoPlay" => {
                c.set_auto_play(value.as_bool());
                true
            }
            "flashlayer" => {
                c.set_flashlayer(value.as_int());
                true
            }
            "invoke" => {
                c.set_invoke(&value.as_text());
                true
            }
            "invokeHotkeyIndex" => {
                c.set_invoke_hotkey_index(value.as_int());
                true
            }
            "invokeLabels" => {
                c.set_invoke_labels(value.as_text_list());
                true
            }
            "invokes" => {
                c.set_invokes(value.as_text_list());
                true
            }
            "newlineBehavior" => {
                c.set_newline_behavior(value.as_int());
                true
            }
            "pendingInvokeOverride" => {
                c.set_pending_invoke_override(&value.as_text());
                true
            }
            "sendAsJson" => {
                c.set_send_as_json(value.as_bool());
                true
            }
            "templateDataModels" => {
                c.set_template_data_models(to_command(&value.as_key_values()));
                true
            }
            "templateName" => {
                c.set_template_name(&value.as_text());
                true
            }
            "transform" => {
                if let Value::Transform(t) = value {
                    *c.transform_mut() = (**t).clone();
                }
                true
            }
            "triggerOnNext" => {
                c.set_trigger_on_next(value.as_bool());
                true
            }
            "useStoredData" => {
                c.set_use_stored_data(value.as_bool());
                true
            }
            "useUppercaseData" => {
                c.set_use_uppercase_data(value.as_bool());
                true
            }
            _ => false,
        },
        Command::Volume(c) => match property {
            "defer" => {
                c.set_defer(value.as_bool());
                true
            }
            "transitionDuration" => {
                c.set_transition_duration(value.as_int());
                true
            }
            "tween" => {
                c.set_tween(&value.as_text());
                true
            }
            "volume" => {
                c.set_volume(value.as_float());
                true
            }
            _ => false,
        },
        _ => false,
    };
    own || set_base(command.base_mut(), property, value)
}
