//! `Core/Commands/GridCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `GridCommand`: the settings of a MIXER GRID item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct GridCommand {
    pub(crate) base: CommandBase,
    grid: i32,
    transition_duration: i32,
    tween: String,
    defer: bool,
}

impl Default for GridCommand {
    fn default() -> Self {
        GridCommand {
            base: CommandBase::default(),
            grid: defaults::mixer::DEFAULT_GRID as i32,
            transition_duration: defaults::mixer::DEFAULT_DURATION,
            tween: defaults::mixer::DEFAULT_TWEEN.to_string(),
            defer: defaults::mixer::DEFAULT_DEFER,
        }
    }
}

impl GridCommand {
    /// Creates a `GridCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The grid size.
    pub fn grid(&self) -> i32 {
        self.grid
    }

    /// The transition duration, in frames.
    pub fn transition_duration(&self) -> i32 {
        self.transition_duration
    }

    /// The tween (easing curve) of the transition.
    pub fn tween(&self) -> &str {
        &self.tween
    }

    /// Whether the MIXER change waits for a `MIXER COMMIT`.
    pub fn defer(&self) -> bool {
        self.defer
    }

    /// Sets the grid size.
    pub fn set_grid(&mut self, value: i32) {
        self.grid = value;
        self.base.signals.emit("gridChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the transition duration, in frames.
    pub fn set_transition_duration(&mut self, value: i32) {
        self.transition_duration = value;
        self.base.signals.emit("transitionDurationChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the tween (easing curve) of the transition.
    pub fn set_tween(&mut self, value: &str) {
        self.tween = value.to_string();
        self.base.signals.emit("tweenChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the MIXER change waits for a `MIXER COMMIT`.
    pub fn set_defer(&mut self, value: bool) {
        self.defer = value;
        self.base.signals.emit("deferChanged");
        self.base.signals.emit("propertyChanged");
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_grid(float_to_int(
            pt.get_f32("grid", defaults::mixer::DEFAULT_GRID),
        ));
        self.set_transition_duration(
            pt.get_i32("transitionDuration", defaults::mixer::DEFAULT_DURATION),
        );
        self.set_tween(&pt.get_str("tween", defaults::mixer::DEFAULT_TWEEN));
        self.set_defer(pt.get_bool("defer", defaults::mixer::DEFAULT_DEFER));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("grid", &qt::number_i32(self.grid));
        writer.write_text_element(
            "transitionDuration",
            &qt::number_i32(self.transition_duration),
        );
        writer.write_text_element("tween", &self.tween);
        writer.write_text_element("defer", qt::bool_text(self.defer));
    }
}

/// `setGrid(pt.get(L"grid", DEFAULT_GRID))`: the default is a float, so Boost
/// reads a float and C++ converts it to `int`. Out of range that conversion
/// is undefined; on x86-64 (`cvttss2si`), where the client ships, it gives
/// `INT_MIN`, where Rust's `as` would saturate. The original's arm64 builds
/// saturate; the port follows x86-64 everywhere (DIFFERENCES.md). Found by the rundown XML
/// differential test (item 166) with `<grid>2147483648</grid>`.
fn float_to_int(value: f32) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&value) {
        value as i32
    } else {
        i32::MIN
    }
}
