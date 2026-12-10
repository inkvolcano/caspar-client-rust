//! The splash screen: `Shell/Main.cpp`'s
//! `QSplashScreen splashScreen(QPixmap(":/Graphics/Images/SplashScreen.png"))`.
//!
//! The original shows its splash after the startup guard and before the
//! database opens, and `splashScreen.finish(&window)` takes it down once the
//! main window is built and shown. [`crate::app::run`] keeps that order: the
//! first pass of the (still hidden) main viewport shows the splash as an
//! immediate viewport, builds the window behind it, and the splash is gone
//! from the next pass, once the window is on screen.
//!
//! The picture is the original's own `SplashScreen.png`, drawn in grayscale
//! so a Rust build is told apart from the C++ one at a glance (as the
//! " - RUST" in the title bar does). DIFFERENCES.md: `ui/splash-in-grayscale`.

use eframe::egui::{
    self, Color32, ColorImage, TextureHandle, TextureOptions, Vec2, ViewportBuilder, ViewportId,
};

/// The C++ client's `src/Widgets/Images/SplashScreen.png`, byte for byte.
pub const SPLASH_PNG: &[u8] = include_bytes!("../assets/SplashScreen.png");

/// The splash's size in logical pixels: the picture's own (512 x 512), as a
/// `QSplashScreen` sizes itself to its pixmap.
pub const SIZE: Vec2 = Vec2::splat(512.0);

/// The splash window's viewport id.
pub fn viewport_id() -> ViewportId {
    ViewportId::from_hash_of("caspar-splash-screen")
}

/// Qt's `qGray`: `(r * 11 + g * 16 + b * 5) / 32`, the grey
/// `QImage::convertToFormat(Format_Grayscale8)` would not keep alpha for, so
/// the alpha is kept as is (the splash is see-through around the picture).
pub fn q_gray(r: u8, g: u8, b: u8) -> u8 {
    ((u32::from(r) * 11 + u32::from(g) * 16 + u32::from(b) * 5) / 32) as u8
}

/// [`SPLASH_PNG`] in grayscale, alpha kept.
pub fn grayscale_image() -> ColorImage {
    let rgba = match image::load_from_memory_with_format(SPLASH_PNG, image::ImageFormat::Png) {
        Ok(decoded) => decoded.to_rgba8(),
        Err(error) => {
            log::warn!("Unable to read the splash screen picture: {error}");
            return ColorImage::filled([SIZE.x as usize, SIZE.y as usize], Color32::TRANSPARENT);
        }
    };
    let size = [rgba.width() as usize, rgba.height() as usize];
    let pixels = rgba
        .pixels()
        .map(|p| {
            let [r, g, b, a] = p.0;
            let grey = q_gray(r, g, b);
            Color32::from_rgba_unmultiplied(grey, grey, grey, a)
        })
        .collect();
    ColorImage::new(size, pixels)
}

/// Where the splash goes on a screen of `monitor` logical pixels:
/// `QSplashScreen` centres itself on the primary screen's geometry.
pub fn position(monitor: Vec2) -> egui::Pos2 {
    (((monitor - SIZE) / 2.0).max(Vec2::ZERO)).to_pos2()
}

/// The splash window: frameless, see-through around the picture and off the
/// task bar (`Qt::SplashScreen | Qt::FramelessWindowHint`, and
/// `WA_TranslucentBackground` for a pixmap with alpha). Not kept above other
/// windows: the original passes no `Qt::WindowStaysOnTopHint`. Centred on
/// `monitor` when its size is known.
pub fn builder(monitor: Option<Vec2>) -> ViewportBuilder {
    let builder = ViewportBuilder::default()
        .with_title(crate::shell::APPLICATION_NAME)
        .with_inner_size(SIZE)
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_taskbar(false);
    match monitor {
        Some(monitor) => builder.with_position(position(monitor)),
        None => builder,
    }
}

/// The splash while the window is built: shown by [`show`] for one pass.
#[derive(Default)]
pub struct Splash {
    texture: Option<TextureHandle>,
}

impl Splash {
    /// Shows the splash window now (an immediate viewport is painted before
    /// this returns), centred on the screen of `ctx`'s current viewport.
    pub fn show(&mut self, ctx: &egui::Context) {
        let monitor = ctx.input(|i| i.viewport().monitor_size);
        let texture = &mut self.texture;
        ctx.show_viewport_immediate(viewport_id(), builder(monitor), |ui, _class| {
            // Loaded inside the splash's own pass, so the picture goes up
            // with the splash's first paint rather than the main window's.
            let texture = texture.get_or_insert_with(|| {
                ui.ctx()
                    .load_texture("splash-screen", grayscale_image(), TextureOptions::LINEAR)
            });
            let rect = ui.ctx().content_rect();
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: ui/splash-in-grayscale
    #[test]
    fn the_splash_is_the_original_picture_in_grayscale() {
        let image = grayscale_image();
        assert_eq!(image.resolution(), [512, 512]);
        let original = image::load_from_memory(SPLASH_PNG).unwrap().to_rgba8();
        let mut coloured = 0;
        for (p, o) in image.pixels().iter().zip(original.pixels()) {
            let [r, g, b, a] = p.to_srgba_unmultiplied();
            assert_eq!((r, r), (g, b), "every pixel is grey");
            assert_eq!(a, o.0[3], "alpha kept");
            if a == 255 {
                assert_eq!(r, q_gray(o.0[0], o.0[1], o.0[2]));
            }
            if o.0[0] != o.0[1] || o.0[1] != o.0[2] {
                coloured += 1;
            }
        }
        assert!(coloured > 10_000, "the original is in colour");
        // See-through around the picture, as the original's corners are.
        assert_eq!(image.pixels()[0].a(), 0);
    }

    #[test]
    fn q_gray_is_qts() {
        assert_eq!(q_gray(255, 255, 255), 255);
        assert_eq!(q_gray(0, 0, 0), 0);
        assert_eq!(q_gray(255, 0, 0), 87);
        assert_eq!(q_gray(0, 255, 0), 127);
        assert_eq!(q_gray(0, 0, 255), 39);
    }

    #[test]
    fn the_splash_is_centred_on_the_screen() {
        assert_eq!(
            position(Vec2::new(1920.0, 1080.0)),
            egui::pos2(704.0, 284.0)
        );
        assert_eq!(position(Vec2::new(400.0, 300.0)), egui::pos2(0.0, 0.0));
        let b = builder(Some(Vec2::new(1920.0, 1080.0)));
        assert_eq!(b.inner_size, Some(SIZE));
        assert_eq!(b.decorations, Some(false));
        assert_eq!(b.transparent, Some(true));
        // No Qt::WindowStaysOnTopHint in the original.
        assert_eq!(b.window_level, None);
    }
}
