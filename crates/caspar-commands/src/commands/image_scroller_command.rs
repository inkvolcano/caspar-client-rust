//! `Core/Commands/ImageScrollerCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `ImageScrollerCommand`: the settings of an image scroller item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageScrollerCommand {
    pub(crate) base: CommandBase,
    image_scroller_name: String,
    blur: i32,
    speed: i32,
    premultiply: bool,
    progressive: bool,
    transform: TransformData,
}

impl Default for ImageScrollerCommand {
    fn default() -> Self {
        ImageScrollerCommand {
            base: CommandBase::default(),
            image_scroller_name: defaults::image_scroller::DEFAULT_NAME.to_string(),
            blur: defaults::image_scroller::DEFAULT_BLUR,
            speed: defaults::image_scroller::DEFAULT_SPEED,
            premultiply: defaults::image_scroller::DEFAULT_PREMULTIPLY,
            progressive: defaults::image_scroller::DEFAULT_PROGRESSIVE,
            transform: TransformData::default(),
        }
    }
}

impl ImageScrollerCommand {
    /// Creates an `ImageScrollerCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The image file to scroll.
    pub fn image_scroller_name(&self) -> &str {
        &self.image_scroller_name
    }

    /// The blur.
    pub fn blur(&self) -> i32 {
        self.blur
    }

    /// The speed.
    pub fn speed(&self) -> i32 {
        self.speed
    }

    /// Whether the image is premultiplied.
    pub fn premultiply(&self) -> bool {
        self.premultiply
    }

    /// Whether the output is progressive.
    pub fn progressive(&self) -> bool {
        self.progressive
    }

    /// Sets the image file to scroll.
    pub fn set_image_scroller_name(&mut self, value: &str) {
        self.image_scroller_name = value.to_string();
        self.base.signals.emit("imageScrollerNameChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the blur.
    pub fn set_blur(&mut self, value: i32) {
        self.blur = value;
        self.base.signals.emit("blurChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the speed.
    pub fn set_speed(&mut self, value: i32) {
        self.speed = value;
        self.base.signals.emit("speedChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the image is premultiplied.
    pub fn set_premultiply(&mut self, value: bool) {
        self.premultiply = value;
        self.base.signals.emit("premultiplyChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the output is progressive.
    pub fn set_progressive(&mut self, value: bool) {
        self.progressive = value;
        self.base.signals.emit("progressiveChanged");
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

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_blur(pt.get_i32("blur", defaults::image_scroller::DEFAULT_BLUR));
        self.set_speed(pt.get_i32("speed", defaults::image_scroller::DEFAULT_SPEED));
        self.set_premultiply(
            pt.get_bool("premultiply", defaults::image_scroller::DEFAULT_PREMULTIPLY),
        );
        self.set_progressive(
            pt.get_bool("progressive", defaults::image_scroller::DEFAULT_PROGRESSIVE),
        );
        if let Some(transform) = pt.child("transform") {
            self.transform.read_properties(transform)?;
        }
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("blur", &qt::number_i32(self.blur));
        writer.write_text_element("speed", &qt::number_i32(self.speed));
        writer.write_text_element("premultiply", qt::bool_text(self.premultiply));
        writer.write_text_element("progressive", qt::bool_text(self.progressive));
        self.transform.write_properties(writer);
    }
}
