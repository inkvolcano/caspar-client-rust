//! `Core/Commands/ChromaCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `ChromaCommand`: the settings of a MIXER CHROMA (chroma key) item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct ChromaCommand {
    pub(crate) base: CommandBase,
    key: String,
    spread: f32,
    spill: f32,
    threshold: f32,
}

impl Default for ChromaCommand {
    fn default() -> Self {
        ChromaCommand {
            base: CommandBase::default(),
            key: defaults::mixer::DEFAULT_CHROMAKEY.to_string(),
            spread: defaults::mixer::DEFAULT_CHROMABLENDSTOP,
            spill: defaults::mixer::DEFAULT_CHROMASPILL,
            threshold: defaults::mixer::DEFAULT_CHROMABLENDSTART,
        }
    }
}

impl ChromaCommand {
    /// Creates a `ChromaCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The key.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The chroma key spread.
    pub fn spread(&self) -> f32 {
        self.spread
    }

    /// The chroma key spill suppression.
    pub fn spill(&self) -> f32 {
        self.spill
    }

    /// The threshold.
    pub fn threshold(&self) -> f32 {
        self.threshold
    }

    /// Sets the key.
    pub fn set_key(&mut self, value: &str) {
        self.key = value.to_string();
        self.base.signals.emit("keyChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the chroma key spread.
    pub fn set_spread(&mut self, value: f32) {
        self.spread = value;
        self.base.signals.emit("spreadChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the chroma key spill suppression.
    pub fn set_spill(&mut self, value: f32) {
        self.spill = value;
        self.base.signals.emit("spillChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the threshold.
    pub fn set_threshold(&mut self, value: f32) {
        self.threshold = value;
        self.base.signals.emit("thresholdChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_key(&pt.get_str("key", defaults::mixer::DEFAULT_CHROMAKEY));
        self.set_spread(pt.get_f32("spread", defaults::mixer::DEFAULT_CHROMABLENDSTOP));
        self.set_spill(pt.get_f32("spill", defaults::mixer::DEFAULT_CHROMASPILL));
        self.set_threshold(pt.get_f32("threshold", defaults::mixer::DEFAULT_CHROMABLENDSTART));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("key", &self.key);
        writer.write_text_element("spread", &qtcompat::fmt_g(f64::from(self.spread)));
        writer.write_text_element("spill", &qtcompat::fmt_g(f64::from(self.spill)));
        writer.write_text_element("threshold", &qtcompat::fmt_g(f64::from(self.threshold)));
    }
}
