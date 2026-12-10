//! The template (CG) item, from `RundownTemplateWidget.cpp`, and the data
//! string it sends, from `TemplateCommand::getTemplateData`.
//!
//! A template has its own preview scheduler: Preview plays the template on
//! the preview channel after the delay and stops it after the duration, and
//! its timers fire `execute_play_preview` and `execute_stop_preview`. Update
//! is scheduled too, through `scheduleUpdate`, firing `execute_update`.

use super::transform::TransformData;
use super::Context;
use crate::effect::{Effect, Scheduler};
use crate::PlayoutType;
use caspar_amcp::commands as amcp;
use caspar_common::xml;

/// `TemplateData::DEFAULT_COMPONENT_DATA_XML`, quotes already escaped for
/// the AMCP string the data goes in.
pub const COMPONENT_DATA_XML: &str =
    "<componentData id=\\\"#KEY\\\"><data id=\\\"text\\\" value=\\\"#VALUE\\\"/></componentData>";

/// What a value's newlines become in the XML form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NewlineBehavior {
    /// 0: removed.
    Ignore,
    /// 1: kept, so `Xml::encode` writes them as `&#10;`.
    InnerText,
    /// 2: replaced with `<br>`; the default (`Template::DEFAULT_NEWLINE_BEHAVIOR`).
    #[default]
    InnerHtml,
}

impl NewlineBehavior {
    /// The stored number; anything but 0 and 2 leaves newlines alone, as the
    /// original's if/else-if does.
    pub fn from_index(index: i32) -> Self {
        match index {
            0 => NewlineBehavior::Ignore,
            2 => NewlineBehavior::InnerHtml,
            _ => NewlineBehavior::InnerText,
        }
    }
}

/// The template data settings of `TemplateCommand`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TemplateData {
    /// Key/value pairs in the order the user entered them.
    pub models: Vec<(String, String)>,
    /// Send the first value as-is (stored data on the server).
    pub use_stored_data: bool,
    /// Whether template data is sent as JSON.
    pub send_as_json: bool,
    /// Whether template data keys are sent in upper case.
    pub use_uppercase_data: bool,
    /// How newlines in template data are sent.
    pub newline_behavior: NewlineBehavior,
}

impl TemplateData {
    /// `getTemplateData`: the text sent after the template name, ready to go
    /// between AMCP quotes.
    pub fn text(&self) -> String {
        if self.use_stored_data {
            return self
                .models
                .first()
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
        }
        let upper = |s: String| {
            if self.use_uppercase_data {
                qtcompat::case::to_upper(&s)
            } else {
                s
            }
        };
        if self.send_as_json {
            // QJsonObject keeps its keys sorted (as UTF-16) and a repeated key
            // keeps the last value.
            let mut object: Vec<(Vec<u16>, &str, String)> = Vec::new();
            for (key, value) in &self.models {
                let sort_key: Vec<u16> = key.encode_utf16().collect();
                let value = upper(value.clone());
                match object.binary_search_by(|(k, _, _)| k.cmp(&sort_key)) {
                    Ok(i) => object[i].2 = value,
                    Err(i) => object.insert(i, (sort_key, key, value)),
                }
            }
            let mut json = String::from("{");
            for (i, (_, key, value)) in object.iter().enumerate() {
                if i > 0 {
                    json.push(',');
                }
                json_string(&mut json, key);
                json.push(':');
                json_string(&mut json, value);
            }
            json.push('}');
            // Every quote is escaped again for AMCP, the ones the JSON
            // escaped included.
            return json.replace('"', "\\\"");
        }
        let mut out = String::from("<templateData>");
        for (key, value) in &self.models {
            let value = match self.newline_behavior {
                NewlineBehavior::Ignore => value.replace("\r\n", "").replace(['\n', '\r'], ""),
                NewlineBehavior::InnerHtml => {
                    value.replace("\r\n", "<br>").replace(['\n', '\r'], "<br>")
                }
                NewlineBehavior::InnerText => value.clone(),
            };
            let value = xml::encode(&value).replace('\\', "\\\\");
            // Two QString::replace calls in a row: a key containing "#VALUE"
            // gets the value too. Kept.
            let component = COMPONENT_DATA_XML
                .replace("#KEY", key)
                .replace("#VALUE", &upper(value));
            out.push_str(&component);
        }
        out.push_str("</templateData>");
        out
    }
}

/// A string as `QJsonDocument::toJson` writes it.
fn json_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The fields of `TemplateCommand` this item plays with.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateCommand {
    /// Channel on the server.
    pub channel: i32,
    /// Video layer on the channel.
    pub videolayer: i32,
    /// Flash (template host) layer the template plays on.
    pub flashlayer: i32,
    /// Delay before the item fires.
    pub delay: i32,
    /// Duration of the item.
    pub duration: i32,
    /// Whether the item is skipped when the rundown plays.
    pub disabled: bool,
    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub trigger_on_next: bool,
    /// Whether the next item plays when this one ends.
    pub auto_play: bool,
    /// Template name.
    pub template_name: String,
    /// Data.
    pub data: TemplateData,
    /// The invoke labels; `invoke_hotkey_index` picks the one sent.
    pub invokes: Vec<String>,
    /// Hotkey index to invoke.
    pub invoke_hotkey_index: i32,
    /// A one-shot label set from outside (`setPendingInvokeOverride`),
    /// used by the next Invoke instead of the selected one.
    pub pending_invoke_override: String,
    /// Whether the item loops by itself.
    pub auto_loop: bool,
    /// Seconds between automatic loops.
    pub auto_loop_delay: i32,
    /// MIXER transform applied when the item goes to air.
    pub transform: TransformData,
}

impl Default for TemplateCommand {
    fn default() -> Self {
        TemplateCommand {
            channel: 1,
            videolayer: 20,
            flashlayer: 1,
            delay: 0,
            duration: 0,
            disabled: false,
            trigger_on_next: false,
            auto_play: false,
            template_name: String::new(),
            data: TemplateData::default(),
            invokes: vec![String::new()],
            invoke_hotkey_index: 0,
            pending_invoke_override: String::new(),
            auto_loop: false,
            auto_loop_delay: 5,
            transform: TransformData::default(),
        }
    }
}

impl TemplateCommand {
    /// `getInvoke`: the selected label, empty when the index is out of range.
    pub fn invoke(&self) -> &str {
        usize::try_from(self.invoke_hotkey_index)
            .ok()
            .and_then(|i| self.invokes.get(i))
            .map_or("", String::as_str)
    }

    /// `takePendingInvokeOverride`.
    pub fn take_pending_invoke_override(&mut self) -> String {
        std::mem::take(&mut self.pending_invoke_override)
    }
}

/// A template item as it plays out: its command, label and play state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Template {
    /// The item's command: the settings it plays with.
    pub command: TemplateCommand,
    /// Label shown in the rundown.
    pub label: String,
    /// Added (CG ADD with play off) and waiting for CG PLAY.
    pub loaded: bool,
    /// Autoplay fires when the duration timer stops the template.
    pub send_auto_play: bool,
}

impl Template {
    /// Creates a `Template` from the given parts.
    pub fn new(command: TemplateCommand) -> Self {
        Template {
            command,
            ..Default::default()
        }
    }

    /// CG ADD with play on, with the data when there is any.
    fn play_named(&self, channel: i32, data: &str) -> String {
        let c = &self.command;
        if data.is_empty() {
            amcp::play_template_name(channel, c.videolayer, c.flashlayer, &c.template_name)
        } else {
            amcp::play_template_data(channel, c.videolayer, c.flashlayer, &c.template_name, data)
        }
    }

    /// CG ADD with play off.
    fn add(&self, channel: i32, data: &str) -> String {
        let c = &self.command;
        if data.is_empty() {
            amcp::add_template(channel, c.videolayer, c.flashlayer, &c.template_name, false)
        } else {
            amcp::add_template_data(
                channel,
                c.videolayer,
                c.flashlayer,
                &c.template_name,
                false,
                data,
            )
        }
    }

    /// `executeCommand`.
    pub fn execute(&mut self, action: PlayoutType, ctx: &Context) -> Vec<Effect> {
        if self.command.disabled {
            return Vec::new();
        }
        let mut out = Vec::new();
        if action != PlayoutType::Play && action != PlayoutType::Update {
            out.push(Effect::Cancel(Scheduler::Main));
            out.push(Effect::Cancel(Scheduler::Preview));
        }
        let c = &self.command;
        match action {
            PlayoutType::Stop => {
                // A manual stop never fires autoplay, and ends the auto-loop.
                self.send_auto_play = false;
                out.push(Effect::AutoLoopStop);
                out.extend(self.execute_stop(ctx));
            }
            PlayoutType::Play if !c.trigger_on_next => {
                if c.delay < 0 {
                    return out;
                }
                if let Some(fps) = ctx.schedule_fps(c.channel) {
                    if c.duration > 0 && c.auto_play {
                        self.send_auto_play = true;
                    }
                    out.push(ctx.schedule_play_and_stop(Scheduler::Main, c.delay, c.duration, fps));
                }
            }
            PlayoutType::PlayNow => out.extend(self.execute_play(ctx)),
            PlayoutType::Update => {
                if c.delay < 0 {
                    return out;
                }
                if let Some(fps) = ctx.schedule_fps(c.channel) {
                    out.push(Effect::ScheduleUpdate {
                        delay: c.delay,
                        delay_type: ctx.delay_type.to_string(),
                        fps,
                    });
                }
            }
            PlayoutType::Load => out.extend(self.execute_load(ctx)),
            PlayoutType::Next => {
                if c.trigger_on_next {
                    out.extend(self.execute_play(ctx));
                } else {
                    out.extend(self.execute_next(ctx));
                }
            }
            PlayoutType::Invoke => out.extend(self.execute_invoke(ctx)),
            PlayoutType::Clear => out.extend(self.execute_clear(ctx)),
            PlayoutType::ClearVideoLayer => out.extend(self.execute_clear_videolayer(ctx)),
            PlayoutType::ClearChannel => out.extend(self.execute_clear_channel(ctx)),
            PlayoutType::Preview => {
                if c.delay < 0 || ctx.channel_fps.is_none() || ctx.targets.primary.is_none() {
                    return out;
                }
                // The preview channel must be one of the device's.
                let preview = ctx.targets.primary_preview_channel();
                if preview == 0 {
                    return out;
                }
                if let Some(fps) = ctx.schedule_fps(preview) {
                    out.push(ctx.schedule_play_and_stop(
                        Scheduler::Preview,
                        c.delay,
                        c.duration,
                        fps,
                    ));
                }
            }
            _ => {}
        }
        out
    }

    /// `executeStop`: always CG STOP, so the template's outro plays; with
    /// autoplay armed, autoplay fires right after so the next item overlaps
    /// the outro instead of going through black.
    pub fn execute_stop(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let mut out = vec![
            Effect::Cancel(Scheduler::Main),
            Effect::Cancel(Scheduler::Preview),
        ];
        out.extend(ctx.send_each(vec![amcp::stop_template(
            c.channel,
            c.videolayer,
            c.flashlayer,
        )]));
        if self.send_auto_play {
            out.push(Effect::FireAutoPlay);
            self.send_auto_play = false;
        }
        self.loaded = false;
        out
    }

    /// `executeStopPreview`.
    pub fn execute_stop_preview(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let mut out = vec![Effect::Cancel(Scheduler::Preview)];
        out.extend(ctx.send_preview(|preview| {
            vec![amcp::stop_template(preview, c.videolayer, c.flashlayer)]
        }));
        out
    }

    /// `executePlay`.
    pub fn execute_play(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let content = if self.loaded {
            amcp::play_template(c.channel, c.videolayer, c.flashlayer)
        } else {
            self.play_named(c.channel, &c.data.text())
        };
        let mut out = ctx.send(|_| {
            c.transform
                .wrap_play(c.channel, c.videolayer, vec![content.clone()])
        });
        if ctx.mark_used_items {
            out.push(Effect::MarkUsed);
        }
        self.loaded = false;
        if c.auto_loop {
            out.push(self.auto_loop_restart());
        }
        out
    }

    /// `executePlayPreview`: on each device's preview channel, added and
    /// held when `PreviewFreezeTemplate` is on, otherwise played.
    pub fn execute_play_preview(&mut self, ctx: &Context) -> Vec<Effect> {
        let data = self.command.data.text();
        ctx.send_preview(|preview| {
            vec![if ctx.preview_freeze_template {
                self.add(preview, &data)
            } else {
                self.play_named(preview, &data)
            }]
        })
    }

    /// `executeLoad`.
    pub fn execute_load(&mut self, ctx: &Context) -> Vec<Effect> {
        let out = ctx.send_each(vec![
            self.add(self.command.channel, &self.command.data.text())
        ]);
        self.loaded = true;
        out
    }

    /// `executeNext`.
    pub fn execute_next(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        ctx.send_each(vec![amcp::next_template(
            c.channel,
            c.videolayer,
            c.flashlayer,
        )])
    }

    /// `executeUpdate`; what the update scheduler calls.
    pub fn execute_update(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        ctx.send_each(vec![amcp::update_template(
            c.channel,
            c.videolayer,
            c.flashlayer,
            &c.data.text(),
        )])
    }

    /// `executeInvoke`: a pending override wins once, then the selected label.
    pub fn execute_invoke(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut label = self.command.take_pending_invoke_override();
        if label.is_empty() {
            label = self.command.invoke().to_string();
        }
        let c = &self.command;
        ctx.send_each(vec![amcp::invoke_template(
            c.channel,
            c.videolayer,
            c.flashlayer,
            &label,
        )])
    }

    /// `executeClear`: CG REMOVE.
    pub fn execute_clear(&mut self, ctx: &Context) -> Vec<Effect> {
        let c = &self.command;
        let mut out = Self::clear_timers();
        out.extend(ctx.send_each(vec![amcp::remove_template(
            c.channel,
            c.videolayer,
            c.flashlayer,
        )]));
        self.loaded = false;
        out
    }

    /// Runs the item's clear videolayer action and returns the effects to carry out.
    pub fn execute_clear_videolayer(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = Self::clear_timers();
        out.extend(super::layer::clear_videolayer(
            ctx,
            self.command.channel,
            self.command.videolayer,
        ));
        self.loaded = false;
        out
    }

    /// Runs the item's clear channel action and returns the effects to carry out.
    pub fn execute_clear_channel(&mut self, ctx: &Context) -> Vec<Effect> {
        let mut out = Self::clear_timers();
        out.extend(super::layer::clear_channel(ctx, self.command.channel));
        self.loaded = false;
        out
    }

    fn clear_timers() -> Vec<Effect> {
        vec![
            Effect::Cancel(Scheduler::Main),
            Effect::Cancel(Scheduler::Preview),
            Effect::AutoLoopStop,
        ]
    }

    /// `autoLoopChanged`.
    pub fn set_auto_loop(&mut self, auto_loop: bool) -> Vec<Effect> {
        self.command.auto_loop = auto_loop;
        if auto_loop {
            vec![self.auto_loop_restart()]
        } else {
            vec![Effect::AutoLoopStop]
        }
    }

    /// The auto-loop controller's `firePlay`.
    pub fn auto_loop_fired(&mut self, ctx: &Context) -> Vec<Effect> {
        if self.command.disabled || !self.command.auto_loop {
            return vec![Effect::AutoLoopStop];
        }
        self.execute_play(ctx)
    }

    fn auto_loop_restart(&self) -> Effect {
        Effect::AutoLoopRestart {
            channel: self.command.channel,
            videolayer: self.command.videolayer,
            label: self.label.clone(),
            item_type: "TEMPLATE",
            delay_seconds: self.command.auto_loop_delay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    fn lower_third() -> Template {
        Template::new(TemplateCommand {
            template_name: "LT/NAME".into(),
            data: TemplateData {
                models: vec![("f0".into(), "Anna".into()), ("f1".into(), "Host".into())],
                ..Default::default()
            },
            invokes: vec!["go".into(), "out".into()],
            ..Default::default()
        })
    }

    const XML: &str = "<templateData><componentData id=\\\"f0\\\"><data id=\\\"text\\\" value=\\\"Anna\\\"/></componentData><componentData id=\\\"f1\\\"><data id=\\\"text\\\" value=\\\"Host\\\"/></componentData></templateData>";

    #[test]
    fn play_sends_name_and_data_then_load_play_sends_cg_play() {
        let t = targets();
        let mut tp = lower_third();
        assert_eq!(
            lines(&tp.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            format!("main: CG 1-20 ADD 1 \"LT/NAME\" 1 \"{XML}\"")
        );
        assert_eq!(
            lines(&tp.execute(PlayoutType::Load, &ctx(&t)))[0],
            format!("main: CG 1-20 ADD 1 LT/NAME \"0\" \"{XML}\"")
        );
        assert_eq!(
            lines(&tp.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: CG 1-20 PLAY 1"
        );
    }

    #[test]
    fn no_data_plays_by_name_only() {
        let t = targets();
        let mut tp = lower_third();
        tp.command.data.models.clear();
        tp.command.data.use_stored_data = true;
        assert_eq!(
            lines(&tp.execute(PlayoutType::PlayNow, &ctx(&t)))[0],
            "main: CG 1-20 ADD 1 \"LT/NAME\" 1"
        );
        assert_eq!(
            lines(&tp.execute(PlayoutType::Load, &ctx(&t)))[0],
            "main: CG 1-20 ADD 1 \"LT/NAME\" 0"
        );
    }

    #[test]
    fn next_invoke_update_stop_clear() {
        let t = targets();
        let mut tp = lower_third();
        assert_eq!(
            lines(&tp.execute(PlayoutType::Next, &ctx(&t)))[0],
            "main: CG 1-20 NEXT 1"
        );
        tp.command.invoke_hotkey_index = 1;
        assert_eq!(
            lines(&tp.execute(PlayoutType::Invoke, &ctx(&t)))[0],
            "main: CG 1-20 INVOKE 1 \"out\""
        );
        tp.command.pending_invoke_override = "say(\"hi\")".into();
        assert_eq!(
            lines(&tp.execute(PlayoutType::Invoke, &ctx(&t)))[0],
            "main: CG 1-20 INVOKE 1 \"say(\\\"hi\\\")\""
        );
        assert_eq!(
            lines(&tp.execute(PlayoutType::Invoke, &ctx(&t)))[0],
            "main: CG 1-20 INVOKE 1 \"out\""
        );
        tp.command.invoke_hotkey_index = 5;
        assert_eq!(
            lines(&tp.execute(PlayoutType::Invoke, &ctx(&t)))[0],
            "main: CG 1-20 INVOKE 1 \"\""
        );
        assert_eq!(
            lines(&tp.execute_update(&ctx(&t)))[0],
            format!("main: CG 1-20 UPDATE 1 \"{XML}\"")
        );
        assert_eq!(
            lines(&tp.execute(PlayoutType::Stop, &ctx(&t)))[0],
            "main: CG 1-20 STOP 1"
        );
        assert_eq!(
            lines(&tp.execute(PlayoutType::Clear, &ctx(&t)))[0],
            "main: CG 1-20 REMOVE 1"
        );
        assert_eq!(
            lines(&tp.execute(PlayoutType::ClearVideoLayer, &ctx(&t)))[0],
            "main: CLEAR 1-20"
        );
    }

    #[test]
    fn update_is_scheduled() {
        let t = targets();
        let mut tp = lower_third();
        tp.command.delay = 3;
        assert_eq!(
            tp.execute(PlayoutType::Update, &ctx(&t)),
            [Effect::ScheduleUpdate {
                delay: 3,
                delay_type: "Frames".into(),
                fps: 25
            }]
        );
    }

    #[test]
    fn duration_autoplay_fires_after_the_stop_and_manual_stop_does_not() {
        let t = targets();
        let mut tp = lower_third();
        tp.command.duration = 100;
        tp.command.auto_play = true;
        tp.execute(PlayoutType::Play, &ctx(&t));
        let out = tp.execute_stop(&ctx(&t));
        assert_eq!(out.last().unwrap(), &Effect::FireAutoPlay);
        tp.execute(PlayoutType::Play, &ctx(&t));
        let out = tp.execute(PlayoutType::Stop, &ctx(&t));
        assert!(!out.contains(&Effect::FireAutoPlay));
    }

    #[test]
    fn preview_is_scheduled_on_the_preview_channel_and_played_or_frozen() {
        let t = targets();
        let mut tp = lower_third();
        tp.command.duration = 50;
        let out = tp.execute(PlayoutType::Preview, &ctx(&t));
        assert_eq!(
            out[2],
            Effect::SchedulePlayAndStop {
                scheduler: Scheduler::Preview,
                delay: 0,
                duration: 50,
                delay_type: "Frames".into(),
                fps: 29
            }
        );
        assert_eq!(
            lines(&tp.execute_play_preview(&ctx(&t))),
            [format!("main: CG 2-20 ADD 1 \"LT/NAME\" 1 \"{XML}\"")]
        );
        let frozen = Context {
            preview_freeze_template: true,
            ..ctx(&t)
        };
        assert_eq!(
            lines(&tp.execute_play_preview(&frozen)),
            [format!("main: CG 2-20 ADD 1 LT/NAME \"0\" \"{XML}\"")]
        );
        assert_eq!(
            lines(&tp.execute_stop_preview(&ctx(&t))),
            ["main: CG 2-20 STOP 1"]
        );
        // A preview channel the device does not have: nothing scheduled.
        let mut far = targets();
        far.primary.as_mut().unwrap().preview_channel = 3;
        assert_eq!(tp.execute(PlayoutType::Preview, &ctx(&far)).len(), 2);
    }

    // difference: playout/template-data-json-has-every-quote
    #[test]
    fn data_as_json_is_sorted_and_escaped_twice() {
        let data = TemplateData {
            models: vec![
                ("b".into(), "say \"hi\"\n".into()),
                ("a".into(), "x".into()),
                ("b".into(), "last".into()),
            ],
            send_as_json: true,
            ..Default::default()
        };
        assert_eq!(data.text(), "{\\\"a\\\":\\\"x\\\",\\\"b\\\":\\\"last\\\"}");
        let data = TemplateData {
            models: vec![("k".into(), "q\"\t".into())],
            ..data
        };
        assert_eq!(data.text(), "{\\\"k\\\":\\\"q\\\\\"\\t\\\"}");
    }

    #[test]
    fn data_as_xml_newlines_entities_and_uppercase() {
        let base = TemplateData {
            models: vec![("f0".into(), "a & b\r\nc\\".into())],
            newline_behavior: NewlineBehavior::InnerText,
            ..Default::default()
        };
        let value = |d: &TemplateData| {
            let t = d.text();
            let start = t.find("value=\\\"").unwrap() + 8;
            let end = t[start..].find("\\\"/>").unwrap() + start;
            t[start..end].to_string()
        };
        assert_eq!(value(&base), "a &amp; b&#13;&#10;c\\\\");
        let ignore = TemplateData {
            newline_behavior: NewlineBehavior::Ignore,
            ..base.clone()
        };
        assert_eq!(value(&ignore), "a &amp; bc\\\\");
        let html = TemplateData {
            newline_behavior: NewlineBehavior::InnerHtml,
            use_uppercase_data: true,
            ..base
        };
        assert_eq!(value(&html), "A &AMP; B&LT;BR&GT;C\\\\");
    }

    // difference: playout/template-data-xml-key-containing-value
    #[test]
    fn data_as_xml_puts_the_value_into_a_key_containing_value() {
        let data = TemplateData {
            models: vec![("f#VALUE".into(), "x".into())],
            ..Default::default()
        };
        assert!(
            data.text().contains("id=\\\"fx\\\""),
            "{}",
            data.text()
        );
    }
}
