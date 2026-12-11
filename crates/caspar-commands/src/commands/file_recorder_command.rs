//! `Core/Commands/FileRecorderCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `FileRecorderCommand`: the settings of a file recorder item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct FileRecorderCommand {
    pub(crate) base: CommandBase,
    output: String,
    codec: String,
    preset: String,
    with_alpha: bool,
}

impl Default for FileRecorderCommand {
    fn default() -> Self {
        FileRecorderCommand {
            base: CommandBase::default(),
            output: defaults::file_recorder::DEFAULT_OUTPUT.to_string(),
            codec: defaults::file_recorder::DEFAULT_CODEC.to_string(),
            preset: defaults::file_recorder::DEFAULT_PRESET.to_string(),
            with_alpha: defaults::file_recorder::DEFAULT_WITH_ALPHA,
        }
    }
}

impl FileRecorderCommand {
    /// Creates a `FileRecorderCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The output.
    pub fn output(&self) -> &str {
        &self.output
    }

    /// The codec.
    pub fn codec(&self) -> &str {
        &self.codec
    }

    /// The preset.
    pub fn preset(&self) -> &str {
        &self.preset
    }

    /// Whether the alpha channel is kept.
    pub fn with_alpha(&self) -> bool {
        self.with_alpha
    }

    /// Sets the output.
    pub fn set_output(&mut self, value: &str) {
        self.output = value.to_string();
        self.base.signals.emit("outputChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the codec.
    pub fn set_codec(&mut self, value: &str) {
        self.codec = value.to_string();
        self.base.signals.emit("codecChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the preset.
    pub fn set_preset(&mut self, value: &str) {
        self.preset = value.to_string();
        self.base.signals.emit("presetChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the alpha channel is kept.
    pub fn set_with_alpha(&mut self, value: bool) {
        self.with_alpha = value;
        self.base.signals.emit("withAlphaChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_output(&pt.get_str("output", defaults::file_recorder::DEFAULT_OUTPUT));
        self.set_codec(&pt.get_str("codec", defaults::file_recorder::DEFAULT_CODEC));
        self.set_preset(&pt.get_str("preset", defaults::file_recorder::DEFAULT_PRESET));
        self.set_with_alpha(pt.get_bool("withalpha", defaults::file_recorder::DEFAULT_WITH_ALPHA));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("output", &self.output);
        writer.write_text_element("codec", &self.codec);
        writer.write_text_element("preset", &self.preset);
        writer.write_text_element("withalpha", text::bool_text(self.with_alpha));
    }
}
