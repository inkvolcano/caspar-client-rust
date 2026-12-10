//! `Core/Commands/BlendModeCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `BlendModeCommand`: the settings of a MIXER BLEND item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct BlendModeCommand {
    pub(crate) base: CommandBase,
    blend_mode: String,
}

impl Default for BlendModeCommand {
    fn default() -> Self {
        BlendModeCommand {
            base: CommandBase::default(),
            blend_mode: defaults::mixer::DEFAULT_BLENDMODE.to_string(),
        }
    }
}

impl BlendModeCommand {
    /// Creates a `BlendModeCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The blend mode.
    pub fn blend_mode(&self) -> &str {
        &self.blend_mode
    }

    /// Sets the blend mode.
    pub fn set_blend_mode(&mut self, value: &str) {
        self.blend_mode = value.to_string();
        self.base.signals.emit("blendModeChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_blend_mode(&pt.get_str("blendmode", defaults::mixer::DEFAULT_BLENDMODE));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("blendmode", &self.blend_mode);
    }
}
