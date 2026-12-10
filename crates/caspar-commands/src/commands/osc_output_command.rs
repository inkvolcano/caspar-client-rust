//! `Core/Commands/OscOutputCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `OscOutputCommand`: the settings of an OSC output item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct OscOutputCommand {
    pub(crate) base: CommandBase,
    output: String,
    path: String,
    message: String,
    osc_type: String,
    trigger_on_next: bool,
    use_bundle: bool,
}

impl Default for OscOutputCommand {
    fn default() -> Self {
        OscOutputCommand {
            base: CommandBase::default(),
            output: defaults::osc::DEFAULT_OUTPUT.to_string(),
            path: String::new(),
            message: String::new(),
            osc_type: defaults::osc::DEFAULT_TYPE.to_string(),
            trigger_on_next: defaults::osc::DEFAULT_TRIGGER_ON_NEXT,
            use_bundle: defaults::osc::DEFAULT_USE_BUNDLE,
        }
    }
}

impl OscOutputCommand {
    /// Creates an `OscOutputCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The output.
    pub fn output(&self) -> &str {
        &self.output
    }

    /// The path.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The OSC type.
    pub fn osc_type(&self) -> &str {
        &self.osc_type
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// Whether messages are sent as an OSC bundle.
    pub fn use_bundle(&self) -> bool {
        self.use_bundle
    }

    /// Sets the output.
    pub fn set_output(&mut self, value: &str) {
        self.output = value.to_string();
        self.base.signals.emit("outputChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the path.
    pub fn set_path(&mut self, value: &str) {
        self.path = value.to_string();
        self.base.signals.emit("pathChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the message.
    pub fn set_message(&mut self, value: &str) {
        self.message = value.to_string();
        self.base.signals.emit("messageChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the type.
    pub fn set_type(&mut self, value: &str) {
        self.osc_type = value.to_string();
        self.base.signals.emit("typeChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether messages are sent as an OSC bundle.
    pub fn set_use_bundle(&mut self, value: bool) {
        self.use_bundle = value;
        self.base.signals.emit("useBundleChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_output(&pt.get_str("output", defaults::osc::DEFAULT_OUTPUT));
        self.set_path(&pt.get_str("path", ""));
        self.set_message(&pt.get_str("message", ""));
        self.set_type(&pt.get_str("osctype", defaults::osc::DEFAULT_TYPE));
        self.set_trigger_on_next(
            pt.get_bool("triggeronnext", defaults::osc::DEFAULT_TRIGGER_ON_NEXT),
        );
        self.set_use_bundle(pt.get_bool("usebundle", defaults::osc::DEFAULT_USE_BUNDLE));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("output", &self.output);
        writer.write_text_element("path", &self.path);
        writer.write_text_element("message", &self.message);
        writer.write_text_element("osctype", &self.osc_type);
        writer.write_text_element("triggeronnext", text::bool_text(self.trigger_on_next));
        writer.write_text_element("usebundle", text::bool_text(self.use_bundle));
    }
}
