//! `Core/Commands/TemplateCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `TemplateCommand`: the settings of a template item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateCommand {
    pub(crate) base: CommandBase,
    flashlayer: i32,
    invokes: Vec<String>,
    invoke_labels: Vec<String>,
    invoke_hotkey_index: i32,
    pending_invoke_override: String,
    use_stored_data: bool,
    use_uppercase_data: bool,
    template_name: String,
    models: Vec<KeyValueModel>,
    trigger_on_next: bool,
    auto_play: bool,
    send_as_json: bool,
    newline_behavior: i32,
    auto_loop: bool,
    auto_loop_delay: i32,
    transform: TransformData,
}

impl Default for TemplateCommand {
    fn default() -> Self {
        TemplateCommand {
            base: CommandBase::on_videolayer(
                caspar_common::global::output::DEFAULT_FLASH_VIDEOLAYER,
            ),
            flashlayer: defaults::template::DEFAULT_FLASHLAYER,
            invokes: vec![defaults::template::DEFAULT_INVOKE.to_string()],
            invoke_labels: vec![String::new()],
            invoke_hotkey_index: 0,
            pending_invoke_override: String::new(),
            use_stored_data: defaults::template::DEFAULT_USE_STORED_DATA,
            use_uppercase_data: defaults::template::DEFAULT_USE_UPPERCASE_DATA,
            template_name: defaults::template::DEFAULT_TEMPLATENAME.to_string(),
            models: Vec::new(),
            trigger_on_next: defaults::template::DEFAULT_TRIGGER_ON_NEXT,
            auto_play: false,
            send_as_json: defaults::template::DEFAULT_SEND_AS_JSON,
            newline_behavior: defaults::template::DEFAULT_NEWLINE_BEHAVIOR,
            auto_loop: defaults::template::DEFAULT_AUTO_LOOP,
            auto_loop_delay: defaults::template::DEFAULT_AUTO_LOOP_DELAY,
            transform: TransformData::default(),
        }
    }
}

impl TemplateCommand {
    /// Creates a `TemplateCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The flash (template host) layer the template plays on.
    pub fn flashlayer(&self) -> i32 {
        self.flashlayer
    }

    /// The template functions it can invoke.
    pub fn invokes(&self) -> &[String] {
        &self.invokes
    }

    /// The labels of those functions.
    pub fn invoke_labels(&self) -> &[String] {
        &self.invoke_labels
    }

    /// The hotkey index to invoke.
    pub fn invoke_hotkey_index(&self) -> i32 {
        self.invoke_hotkey_index
    }

    /// Whether the template uses data stored on the server.
    pub fn use_stored_data(&self) -> bool {
        self.use_stored_data
    }

    /// Whether template data keys are sent in upper case.
    pub fn use_uppercase_data(&self) -> bool {
        self.use_uppercase_data
    }

    /// The template name.
    pub fn template_name(&self) -> &str {
        &self.template_name
    }

    /// The template data rows sent to the template.
    pub fn template_data_models(&self) -> &[KeyValueModel] {
        &self.models
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// Whether the next item plays when this one ends.
    pub fn auto_play(&self) -> bool {
        self.auto_play
    }

    /// Whether template data is sent as JSON.
    pub fn send_as_json(&self) -> bool {
        self.send_as_json
    }

    /// The how newlines in template data are sent.
    pub fn newline_behavior(&self) -> i32 {
        self.newline_behavior
    }

    /// Whether the item loops by itself.
    pub fn auto_loop(&self) -> bool {
        self.auto_loop
    }

    /// The seconds between automatic loops.
    pub fn auto_loop_delay(&self) -> i32 {
        self.auto_loop_delay
    }

    /// Sets the flash (template host) layer the template plays on.
    pub fn set_flashlayer(&mut self, value: i32) {
        self.flashlayer = value;
        self.base.signals.emit("flashlayerChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the template uses data stored on the server.
    pub fn set_use_stored_data(&mut self, value: bool) {
        self.use_stored_data = value;
        self.base.signals.emit("useStoredDataChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether template data is sent as JSON.
    pub fn set_send_as_json(&mut self, value: bool) {
        self.send_as_json = value;
        self.base.signals.emit("sendAsJsonChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether template data keys are sent in upper case.
    pub fn set_use_uppercase_data(&mut self, value: bool) {
        self.use_uppercase_data = value;
        self.base.signals.emit("useUppercaseDataChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the template name.
    pub fn set_template_name(&mut self, value: &str) {
        self.template_name = value.to_string();
        self.base.signals.emit("templateNameChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the template data rows sent to the template.
    pub fn set_template_data_models(&mut self, value: Vec<KeyValueModel>) {
        self.models = value;
        self.base.signals.emit("templateDataChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the next item plays when this one ends.
    pub fn set_auto_play(&mut self, value: bool) {
        self.auto_play = value;
        self.base.signals.emit("autoPlayChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item loops by itself.
    pub fn set_auto_loop(&mut self, value: bool) {
        self.auto_loop = value;
        self.base.signals.emit("autoLoopChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the seconds between automatic loops.
    pub fn set_auto_loop_delay(&mut self, value: i32) {
        self.auto_loop_delay = value;
        self.base.signals.emit("autoLoopDelayChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the how newlines in template data are sent.
    pub fn set_newline_behavior(&mut self, value: i32) {
        self.newline_behavior = value;
        self.base.signals.emit("newlineBehaviorChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// The MIXER transform applied when the item goes to air.
    pub fn transform(&self) -> &TransformData {
        &self.transform
    }

    /// The MIXER transform applied when the item goes to air, for changing.
    pub fn transform_mut(&mut self) -> &mut TransformData {
        &mut self.transform
    }

    /// `getInvoke`: the invoke the hotkey fires, or empty.
    pub fn invoke(&self) -> &str {
        usize::try_from(self.invoke_hotkey_index)
            .ok()
            .and_then(|i| self.invokes.get(i))
            .map(String::as_str)
            .unwrap_or("")
    }

    /// The template function at `index`, or empty when there is none.
    pub fn invoke_at(&self, index: i32) -> String {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.invokes.get(i))
            .cloned()
            .unwrap_or_default()
    }

    /// Number of template functions.
    pub fn invoke_count(&self) -> i32 {
        self.invokes.len() as i32
    }

    /// The label of the template function at `index`, or empty when there is none.
    pub fn invoke_label_at(&self, index: i32) -> String {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.invoke_labels.get(i))
            .cloned()
            .unwrap_or_default()
    }

    /// `setInvoke`: replaces the first invoke and points the hotkey at it.
    pub fn set_invoke(&mut self, invoke: &str) {
        if self.invokes.is_empty() {
            self.invokes.push(invoke.to_string());
        } else {
            self.invokes[0] = invoke.to_string();
        }
        self.invoke_hotkey_index = 0;
        self.base.signals.emit("invokesChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Never empty: no invokes is one empty invoke. Labels stay parallel.
    pub fn set_invokes(&mut self, invokes: Vec<String>) {
        self.invokes = invokes;
        if self.invokes.is_empty() {
            self.invokes
                .push(defaults::template::DEFAULT_INVOKE.to_string());
        }
        if self.invoke_hotkey_index >= self.invokes.len() as i32 {
            self.invoke_hotkey_index = 0;
        }
        self.invoke_labels.resize(self.invokes.len(), String::new());
        self.base.signals.emit("invokesChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Ignored, though still announced, when out of range.
    pub fn set_invoke_hotkey_index(&mut self, index: i32) {
        if index >= 0 && index < self.invokes.len() as i32 {
            self.invoke_hotkey_index = index;
        }
        self.base.signals.emit("propertyChanged");
    }

    /// Padded or cut to the number of invokes.
    pub fn set_invoke_labels(&mut self, labels: Vec<String>) {
        self.invoke_labels = labels;
        self.invoke_labels.resize(self.invokes.len(), String::new());
        self.base.signals.emit("invokeLabelsChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// An invoke to fire once instead of the hotkey's, consumed by the next take.
    pub fn set_pending_invoke_override(&mut self, invoke: &str) {
        self.pending_invoke_override = invoke.to_string();
    }

    /// The pending override, left in place: what the next Invoke will fire
    /// instead of the hotkey's, empty when there is none.
    pub fn pending_invoke_override(&self) -> &str {
        &self.pending_invoke_override
    }

    /// The take pending invoke override.
    pub fn take_pending_invoke_override(&mut self) -> String {
        std::mem::take(&mut self.pending_invoke_override)
    }

    /// `getTemplateData`: what CG ADD and CG UPDATE send, already escaped for
    /// the AMCP quotes it goes between.
    pub fn template_data(&self) -> String {
        if self.use_stored_data {
            return self
                .models
                .first()
                .map(|m| m.value().to_string())
                .unwrap_or_default();
        }
        if self.send_as_json {
            let pairs: Vec<(String, String)> = self
                .models
                .iter()
                .map(|m| {
                    let value = if self.use_uppercase_data {
                        qtcompat::case::to_upper(m.value())
                    } else {
                        m.value().to_string()
                    };
                    (m.key().to_string(), value)
                })
                .collect();
            let object: caspar_common::qt_json::JsonObject = pairs.into_iter().collect();
            return caspar_common::qt_json::to_compact(&object.into()).replace('"', "\\\"");
        }
        let mut data = String::from("<templateData>");
        for model in &self.models {
            let component =
                defaults::template_data::DEFAULT_COMPONENT_DATA_XML.replace("#KEY", model.key());
            let mut value = model.value().to_string();
            match self.newline_behavior {
                // Ignore: newlines dropped.
                0 => value = value.replace("\r\n", "").replace(['\n', '\r'], ""),
                // innerHTML: newlines become <br>.
                2 => value = value.replace("\r\n", "<br>").replace(['\n', '\r'], "<br>"),
                // innerText: left for Xml::encode to write as &#10;.
                _ => {}
            }
            let value = caspar_common::xml::encode(&value).replace('\\', "\\\\");
            let value = if self.use_uppercase_data {
                qtcompat::case::to_upper(&value)
            } else {
                value
            };
            data.push_str(&component.replace("#VALUE", &value));
        }
        data.push_str("</templateData>");
        data
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_flashlayer(pt.get_i32("flashlayer", defaults::template::DEFAULT_FLASHLAYER));

        // The invokes list, or the single invoke rundowns had before it.
        if let Some(invokes) = pt.child("invokes") {
            self.set_invokes(
                invokes
                    .children
                    .iter()
                    .map(|(_, v)| crate::ptree::from_std_wstring(&v.data))
                    .collect(),
            );
            self.set_invoke_hotkey_index(pt.get_i32("invokehotkeyindex", 0));
        } else {
            let single = pt.get_str("invoke", defaults::template::DEFAULT_INVOKE);
            self.set_invokes(vec![single]);
            self.set_invoke_hotkey_index(0);
        }

        // Optional per-invoke labels; older rundowns have none.
        if let Some(labels) = pt.child("invokelabels") {
            self.set_invoke_labels(
                labels
                    .children
                    .iter()
                    .map(|(_, v)| crate::ptree::from_std_wstring(&v.data))
                    .collect(),
            );
        }

        self.set_use_stored_data(
            pt.get_bool("usestoreddata", defaults::template::DEFAULT_USE_STORED_DATA),
        );
        self.set_use_uppercase_data(pt.get_bool(
            "useuppercasedata",
            defaults::template::DEFAULT_USE_UPPERCASE_DATA,
        ));
        self.set_trigger_on_next(
            pt.get_bool("triggeronnext", defaults::template::DEFAULT_TRIGGER_ON_NEXT),
        );
        // Straight into the field, without the setter's signals.
        self.auto_play = pt.get_bool("autoplay", false);
        self.set_send_as_json(pt.get_bool("sendasjson", defaults::template::DEFAULT_SEND_AS_JSON));
        self.set_newline_behavior(pt.get_i32(
            "newlinebehavior",
            defaults::template::DEFAULT_NEWLINE_BEHAVIOR,
        ));
        self.set_auto_loop_delay(
            pt.get_i32("autoloopdelay", defaults::template::DEFAULT_AUTO_LOOP_DELAY),
        );
        self.set_auto_loop(pt.get_bool("autoloop", defaults::template::DEFAULT_AUTO_LOOP));

        // Read in place of the rows already there (nick's decision Q2a; the
        // original appends, so a clone-group sync repeated them, known issue
        // 29). A source with no rows writes no `templatedata`, so the clear
        // also empties a synced sibling.
        self.models.clear();
        if let Some(data) = pt.child("templatedata") {
            for (_, value) in &data.children {
                self.models.push(KeyValueModel::with_mode(
                    &value.get_str("id", ""),
                    &value.get_str("value", ""),
                    value.get_i32("mode", 0),
                    &value.get_str("cyclevalues", ""),
                ));
            }
        }

        if let Some(transform) = pt.child("transform") {
            self.transform.read_properties(transform)?;
        }
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("flashlayer", &self.flashlayer.to_string());

        writer.write_start_element("invokes");
        for invoke in &self.invokes {
            writer.write_text_element("invoke", invoke);
        }
        writer.write_end_element();
        writer.write_text_element("invokehotkeyindex", &self.invoke_hotkey_index.to_string());

        writer.write_start_element("invokelabels");
        for label in &self.invoke_labels {
            writer.write_text_element("invokelabel", label);
        }
        writer.write_end_element();

        writer.write_text_element("usestoreddata", text::bool_text(self.use_stored_data));
        writer.write_text_element("useuppercasedata", text::bool_text(self.use_uppercase_data));
        writer.write_text_element("triggeronnext", text::bool_text(self.trigger_on_next));
        writer.write_text_element("autoplay", text::bool_text(self.auto_play));
        writer.write_text_element("sendasjson", text::bool_text(self.send_as_json));
        writer.write_text_element("newlinebehavior", &self.newline_behavior.to_string());
        writer.write_text_element("autoloop", text::bool_text(self.auto_loop));
        writer.write_text_element("autoloopdelay", &self.auto_loop_delay.to_string());

        if !self.models.is_empty() {
            writer.write_start_element("templatedata");
            for model in &self.models {
                writer.write_start_element("componentdata");
                writer.write_text_element("id", model.key());
                writer.write_text_element("value", model.value());
                if model.mode() != 0 {
                    writer.write_text_element("mode", &model.mode().to_string());
                }
                if !model.cycle_values().is_empty() {
                    writer.write_text_element("cyclevalues", model.cycle_values());
                }
                writer.write_end_element();
            }
            writer.write_end_element();
        }

        self.transform.write_properties(writer);
    }
}
