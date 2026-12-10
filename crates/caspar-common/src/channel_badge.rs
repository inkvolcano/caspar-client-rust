//! `Common/ChannelBadge.h`: how a channel number is coloured on a badge.
//!
//! The Activity panel and the Trigger Banks panel both draw one, and they have
//! to agree, so the rule lives in one place.
//!
//! The colour goes through `QColor::fromHslF(..).name()` in the original, which
//! quantises to 16-bit HSL, converts with single-precision arithmetic and then
//! rounds to 8 bits. [`hsl_f_name`] reproduces that step for step, so the hex
//! text is the one Qt writes; the oracle compares it over every channel the
//! client can have and a spread of settings.

use crate::global::channel_color;

/// `ChannelBadge::style(channel, bigBold)`: the style sheet for a badge.
///
/// `big_bold` is the display setting both panels honour; it changes the text
/// size and nothing else.
pub fn style(channel: i32, big_bold: bool) -> String {
    let colour = hsl_f_name(
        channel_color::hue(channel) / 360.0,
        channel_color::saturation(),
        channel_color::lightness(),
    );
    format!(
        "background-color: {}; color: white; font-size: {}px; font-weight: bold;",
        colour,
        if big_bold { 14 } else { 10 }
    )
}

const USHRT_MAX: f32 = 65535.0;

/// `qRound(float)` as Qt 6 builds it with GCC and Clang: round half away from
/// zero.
fn q_round(value: f32) -> i32 {
    value.round() as i32
}

/// `qt_div_257` (qdrawhelper_p.h): a 16-bit component to 8 bits, as
/// `qt_div_257_floor(x + 128)`.
fn div_257(value: i32) -> i32 {
    let x = value + 128;
    (x - (x >> 8)) >> 8
}


/// `QColor::fromHslF(h, s, l).name()`, the `#rrggbb` text Qt gives.
///
/// The arguments are `double` at the call site and `float` in Qt 6's
/// signature, so they are narrowed first, as the compiler does. Out-of-range
/// values make Qt return an invalid colour, whose name is `#000000`.
pub fn hsl_f_name(h: f64, s: f64, l: f64) -> String {
    let (h, s, l) = (h as f32, s as f32, l as f32);
    if ((!(0.0..=1.0).contains(&h)) && h != -1.0)
        || !(0.0..=1.0).contains(&s)
        || !(0.0..=1.0).contains(&l)
    {
        return "#000000".to_string();
    }

    // fromHslF: quantise to the 16-bit HSL Qt stores.
    let mut hue = if h == -1.0 {
        65535
    } else {
        q_round(h * 36000.0)
    };
    if hue == 36000 {
        hue = 0;
    }
    let saturation = q_round(s * USHRT_MAX);
    let lightness = q_round(l * USHRT_MAX);

    // toRgb, the Hsl case.
    let mut rgb = [0i32; 3];
    if saturation == 0 || hue == 65535 {
        rgb = [lightness; 3];
    } else if lightness == 0 {
        rgb = [0; 3];
    } else {
        let h = if hue == 36000 {
            0.0f32
        } else {
            hue as f32 / 36000.0
        };
        let s = saturation as f32 / USHRT_MAX;
        let l = lightness as f32 / USHRT_MAX;

        let temp2 = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - (l * s)
        };
        let temp1 = (2.0 * l) - temp2;
        let mut temp3 = [h + (1.0 / 3.0), h, h - (1.0 / 3.0)];

        for (i, t) in temp3.iter_mut().enumerate() {
            if *t < 0.0 {
                *t += 1.0;
            } else if *t > 1.0 {
                *t -= 1.0;
            }
            let sixtemp3 = *t * 6.0;
            rgb[i] = if sixtemp3 < 1.0 {
                q_round((temp1 + (temp2 - temp1) * sixtemp3) * USHRT_MAX)
            } else if (*t * 2.0) < 1.0 {
                q_round(temp2 * USHRT_MAX)
            } else if (*t * 3.0) < 2.0 {
                q_round((temp1 + (temp2 - temp1) * (2.0 / 3.0 - *t) * 6.0) * USHRT_MAX)
            } else {
                q_round(temp1 * USHRT_MAX)
            };
        }
        for c in rgb.iter_mut() {
            if *c == 1 {
                *c = 0;
            }
        }
    }

    // The components are stored as quint16.
    let [r, g, b] = rgb.map(|c| div_257(c & 0xffff));
    format!("#{r:02x}{g:02x}{b:02x}")
}
