//! `Core/Commands/BlendModeCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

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
    pub fn new() -> Self {
        Self::default()
    }

    pub fn blend_mode(&self) -> &str {
        &self.blend_mode
    }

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
