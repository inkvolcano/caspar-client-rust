//! Sub-pixel ("ClearType") text for the glow painter.
//!
//! **Patch for the CasparCG client** (see `PATCHES.md`): not part of upstream egui_glow.
//!
//! `epaint::text::lcd` stores sub-pixel glyphs in the font atlas as one coverage value per
//! colour channel. Drawing them needs a blend factor per channel, which OpenGL gives with
//! dual-source blending (OpenGL 3.3): the fragment shader writes the colour to output 0 and
//! the per-channel opacity to output 1, and the blend unit computes
//! `dst = src0 + dst * (1 - src1)` for each channel.
//!
//! The shader also turns each channel's coverage into the opacity that gives the same result
//! as Qt's gamma-corrected blend (`qt_alphargbblit_argb32`: blend in the gamma given by the
//! ClearType contrast, over an assumed background; see `epaint::text::lcd::LcdText`).

#![expect(unsafe_code)]

use glow::HasContext as _;

use crate::misc_util::compile_shader;

/// Can this context draw sub-pixel text, i.e. does it have dual-source blending
/// (desktop OpenGL 3.3 or newer)?
///
/// Turn on `epaint::text::lcd` only when this is `true`.
pub fn supports_lcd_text(gl: &glow::Context) -> bool {
    let version = gl.version();
    !cfg!(target_arch = "wasm32")
        && !version.is_embedded
        && (version.major, version.minor) >= (3, 3)
}

/// The program used while sub-pixel text is on.
pub(crate) struct LcdProgram {
    pub program: glow::Program,
    pub u_screen_size: glow::UniformLocation,
    pub u_sampler: glow::UniformLocation,
    pub u_lcd: glow::UniformLocation,
    pub u_gamma: glow::UniformLocation,
    pub u_bg_light: glow::UniformLocation,
    pub u_bg_dark: glow::UniformLocation,
}

impl LcdProgram {
    /// Build the program, with the vertex attributes at `attribute_locations` (those of the
    /// normal program, so that the same vertex array object serves both).
    pub unsafe fn new(
        gl: &glow::Context,
        shader_prefix: &str,
        dithering: bool,
        attribute_locations: [(u32, &str); 3],
    ) -> Result<Self, String> {
        unsafe {
            let header = "#version 330\n#define NEW_SHADER_INTERFACE 1\n";
            let vert = compile_shader(
                gl,
                glow::VERTEX_SHADER,
                &format!(
                    "{header}{shader_prefix}\n{}",
                    crate::painter::VERT_SRC_FOR_LCD
                ),
            )?;
            let frag = compile_shader(
                gl,
                glow::FRAGMENT_SHADER,
                &format!(
                    "{header}#define LCD 1\n#define DITHERING {}\n{shader_prefix}\n{}",
                    dithering as i32,
                    crate::painter::FRAG_SRC_FOR_LCD
                ),
            )?;
            let program = link_with_locations(gl, &[vert, frag], &attribute_locations)?;
            gl.detach_shader(program, vert);
            gl.detach_shader(program, frag);
            gl.delete_shader(vert);
            gl.delete_shader(frag);
            let uniform = |name: &str| {
                gl.get_uniform_location(program, name)
                    .ok_or_else(|| format!("sub-pixel text shader has no {name}"))
            };
            Ok(Self {
                u_screen_size: uniform("u_screen_size")?,
                u_sampler: uniform("u_sampler")?,
                u_lcd: uniform("u_lcd")?,
                u_gamma: uniform("u_gamma")?,
                u_bg_light: uniform("u_bg_light")?,
                u_bg_dark: uniform("u_bg_dark")?,
                program,
            })
        }
    }
}

unsafe fn link_with_locations(
    gl: &glow::Context,
    shaders: &[glow::Shader],
    attribute_locations: &[(u32, &str); 3],
) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program()?;
        for shader in shaders {
            gl.attach_shader(program, *shader);
        }
        for (location, name) in attribute_locations {
            gl.bind_attrib_location(program, *location, name);
        }
        gl.link_program(program);
        if gl.get_program_link_status(program) {
            Ok(program)
        } else {
            let log = gl.get_program_info_log(program);
            gl.delete_program(program);
            Err(log)
        }
    }
}

/// The opacity that, blended linearly, gives what Qt's gamma-corrected blend gives:
/// `(s^g * c + d^g * (1 - c))^(1/g)`, for text channel `s` over background `d` (both 0-1,
/// gamma encoded) at coverage `c`. The fragment shader computes the same.
pub fn qt_blend_opacity(s: f32, d: f32, c: f32, gamma: f32) -> f32 {
    if (s - d).abs() < 0.5 / 255.0 {
        return c;
    }
    let blended = (s.powf(gamma) * c + d.powf(gamma) * (1.0 - c)).powf(1.0 / gamma);
    ((blended - d) / (s - d)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::qt_blend_opacity;

    #[test]
    fn gamma_one_is_linear() {
        for c in [0.0, 0.25, 0.5, 1.0] {
            assert!((qt_blend_opacity(1.0, 0.0, c, 1.0) - c).abs() < 1e-6);
            assert!((qt_blend_opacity(0.0, 1.0, c, 1.0) - c).abs() < 1e-6);
        }
    }

    #[test]
    fn ends_stay_put() {
        for g in [1.0, 1.2, 1.4, 2.2] {
            assert!(qt_blend_opacity(0.9, 0.1, 0.0, g).abs() < 1e-6);
            assert!((qt_blend_opacity(0.9, 0.1, 1.0, g) - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn higher_gamma_makes_light_text_on_dark_heavier_and_dark_on_light_lighter() {
        // Light on black: c^(1/g) > c. Black on white: 1 - (1-c)^(1/g) < c.
        let light = qt_blend_opacity(1.0, 0.0, 0.5, 2.0);
        let dark = qt_blend_opacity(0.0, 1.0, 0.5, 2.0);
        assert!((light - 0.5_f32.sqrt()).abs() < 1e-6);
        assert!((dark - (1.0 - 0.5_f32.sqrt())).abs() < 1e-6);
    }

    #[test]
    fn matches_qt_tables_at_eight_bits() {
        // Qt: dst = fromLinear(toLinear(s) * c + toLinear(d) * (1 - c)), tables of 4081
        // entries; here white text (255) on #2b2b2b at coverage 128/255, gamma 1.2.
        let (s, d, c, g): (f32, f32, f32, f32) = (1.0, 43.0 / 255.0, 128.0 / 255.0, 1.2);
        let qt = (s.powf(g) * c + d.powf(g) * (1.0 - c)).powf(1.0 / g);
        let ours = d + (s - d) * qt_blend_opacity(s, d, c, g);
        assert!((qt - ours).abs() * 255.0 < 0.01);
    }
}
