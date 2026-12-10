//! The Qt style sheet box model, rasterised: one `QScrollBar` part (the bar,
//! a page, the handle) as `QStyleSheetStyle` paints it. A box is its border
//! rectangle; `border-radius` rounds its outer corners and the inner corners
//! by the radius less the side widths; the background fills the whole
//! border rectangle (Qt's default `background-clip: border`) and the border
//! is painted over it.
//!
//! Pixels are computed at the centre of each device pixel, as Qt's raster
//! engine samples gradients; rounded edges use a 4 by 4 grid of samples per
//! pixel for coverage, which agrees with Qt's antialiasing to a few levels
//! (see `crates/caspar-ui/tests/qt_chrome.rs`).

/// A colour, straight (not premultiplied) RGBA.
pub type Rgba = [u8; 4];

/// A box's `background-color`.
#[derive(Clone, Debug, PartialEq)]
pub enum Brush {
    /// No background (`transparent` or unset).
    None,
    /// One colour.
    Solid(Rgba),
    /// `qlineargradient`, in the box's 0..1 coordinates (Qt's
    /// `ObjectBoundingMode`): start, end and stops.
    Linear {
        /// Where `t` is 0.
        start: [f32; 2],
        /// Where `t` is 1.
        end: [f32; 2],
        /// Position and colour, in order.
        stops: Vec<(f32, Rgba)>,
    },
}

impl Brush {
    /// Folds the brush into a fingerprint.
    pub fn fingerprint(&self, mix: &mut impl FnMut(i64)) {
        match self {
            Brush::None => mix(0),
            Brush::Solid(c) => {
                mix(1);
                c.iter().for_each(|v| mix(i64::from(*v)));
            }
            Brush::Linear { start, end, stops } => {
                mix(2);
                for v in start.iter().chain(end) {
                    mix((v * 4096.0) as i64);
                }
                for (t, c) in stops {
                    mix((t * 4096.0) as i64);
                    c.iter().for_each(|v| mix(i64::from(*v)));
                }
            }
        }
    }

    /// The colour at a point of the unit box.
    pub fn at(&self, x: f32, y: f32) -> Option<Rgba> {
        match self {
            Brush::None => None,
            Brush::Solid(c) => Some(*c),
            Brush::Linear { start, end, stops } => {
                let d = [end[0] - start[0], end[1] - start[1]];
                let len2 = d[0] * d[0] + d[1] * d[1];
                let t = if len2 <= f32::EPSILON {
                    0.0
                } else {
                    ((x - start[0]) * d[0] + (y - start[1]) * d[1]) / len2
                };
                Some(sample(stops, t.clamp(0.0, 1.0)))
            }
        }
    }
}

fn sample(stops: &[(f32, Rgba)], t: f32) -> Rgba {
    let Some(first) = stops.first() else {
        return [0, 0, 0, 0];
    };
    if t <= first.0 {
        return first.1;
    }
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if t <= b.0 {
            let span = b.0 - a.0;
            let f = if span <= f32::EPSILON {
                1.0
            } else {
                (t - a.0) / span
            };
            let mut out = [0u8; 4];
            for (i, o) in out.iter_mut().enumerate() {
                let v = f32::from(a.1[i]) + (f32::from(b.1[i]) - f32::from(a.1[i])) * f;
                *o = v.round().clamp(0.0, 255.0) as u8;
            }
            return out;
        }
    }
    stops[stops.len() - 1].1
}

/// One style sheet box: background, border and corner radius.
#[derive(Clone, Debug, PartialEq)]
pub struct QtBox {
    /// `background-color`.
    pub fill: Brush,
    /// Border widths, top, right, bottom, left, in logical pixels; zero
    /// where `border-style` is not `solid`.
    pub border: [f32; 4],
    /// `border-color`.
    pub border_color: Rgba,
    /// `border-radius`.
    pub radius: f32,
}

impl Default for QtBox {
    fn default() -> Self {
        Self {
            fill: Brush::None,
            border: [0.0; 4],
            border_color: [0, 0, 0, 0],
            radius: 0.0,
        }
    }
}

impl QtBox {
    /// Folds the box into a fingerprint.
    pub fn fingerprint(&self, mix: &mut impl FnMut(i64)) {
        self.fill.fingerprint(mix);
        for w in self.border {
            mix((w * 16.0) as i64);
        }
        self.border_color.iter().for_each(|v| mix(i64::from(*v)));
        mix((self.radius * 16.0) as i64);
    }

    /// Paints the box into `img` (`stride` pixels wide) at device-pixel
    /// rectangle `x, y, w, h`, `scale` device pixels per logical pixel,
    /// blending over what is there.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &self,
        img: &mut [Rgba],
        stride: usize,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        scale: f32,
    ) {
        if w <= 0 || h <= 0 {
            return;
        }
        let rows = (img.len() / stride.max(1)) as i32;
        let (wf, hf) = (w as f32, h as f32);
        let [bt, br, bb, bl] = self.border.map(|b| (b * scale).round());
        let r = (self.radius * scale).min(wf / 2.0).min(hf / 2.0).max(0.0);
        let outer = RoundRect {
            x0: 0.0,
            y0: 0.0,
            x1: wf,
            y1: hf,
            rx: [r; 4],
            ry: [r; 4],
        };
        // Inner corners: the outer radius less the adjacent side widths
        // (corners: top-left, top-right, bottom-right, bottom-left).
        let inner = RoundRect {
            x0: bl,
            y0: bt,
            x1: wf - br,
            y1: hf - bb,
            rx: [
                (r - bl).max(0.0),
                (r - br).max(0.0),
                (r - br).max(0.0),
                (r - bl).max(0.0),
            ],
            ry: [
                (r - bt).max(0.0),
                (r - bt).max(0.0),
                (r - bb).max(0.0),
                (r - bb).max(0.0),
            ],
        };
        let has_border = bt + br + bb + bl > 0.0 && self.border_color[3] > 0;
        for py in 0..h {
            let gy = y + py;
            if gy < 0 || gy >= rows {
                continue;
            }
            for px in 0..w {
                let gx = x + px;
                if gx < 0 || gx as usize >= stride {
                    continue;
                }
                let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
                let c_out = outer.coverage(px as f32, py as f32);
                if c_out <= 0.0 {
                    continue;
                }
                let c_in = if has_border {
                    inner.coverage(px as f32, py as f32)
                } else {
                    c_out
                };
                let mut acc = [0.0f32; 4];
                if let Some(f) = self.fill.at(cx / wf, cy / hf) {
                    add(&mut acc, f, c_out);
                }
                if has_border && c_out > c_in {
                    // the border, over the background, where the inner box is not
                    over(&mut acc, self.border_color, c_out - c_in);
                }
                let dst = &mut img[gy as usize * stride + gx as usize];
                *dst = composite(*dst, acc);
            }
        }
    }
}

/// `acc` premultiplied; adds `c` at coverage `k` as a first layer.
fn add(acc: &mut [f32; 4], c: Rgba, k: f32) {
    let a = f32::from(c[3]) / 255.0 * k;
    for i in 0..3 {
        acc[i] += f32::from(c[i]) * a;
    }
    acc[3] += a;
}

/// Source-over of `c` at coverage `k` onto the premultiplied `acc`.
fn over(acc: &mut [f32; 4], c: Rgba, k: f32) {
    let a = f32::from(c[3]) / 255.0 * k;
    for i in 0..3 {
        acc[i] = f32::from(c[i]) * a + acc[i] * (1.0 - a);
    }
    acc[3] = a + acc[3] * (1.0 - a);
}

/// Source-over of the premultiplied `src` onto the straight `dst`.
fn composite(dst: Rgba, src: [f32; 4]) -> Rgba {
    let da = f32::from(dst[3]) / 255.0;
    let out_a = src[3] + da * (1.0 - src[3]);
    if out_a <= 0.0 {
        return [0, 0, 0, 0];
    }
    let mut out = [0u8; 4];
    for i in 0..3 {
        let v = (src[i] + f32::from(dst[i]) * da * (1.0 - src[3])) / out_a;
        out[i] = v.round().clamp(0.0, 255.0) as u8;
    }
    out[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    out
}

struct RoundRect {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    rx: [f32; 4],
    ry: [f32; 4],
}

impl RoundRect {
    fn contains(&self, x: f32, y: f32) -> bool {
        if x < self.x0 || x >= self.x1 || y < self.y0 || y >= self.y1 {
            return false;
        }
        // corner index and its centre
        let left = x < (self.x0 + self.x1) / 2.0;
        let top = y < (self.y0 + self.y1) / 2.0;
        let i = match (top, left) {
            (true, true) => 0,
            (true, false) => 1,
            (false, false) => 2,
            (false, true) => 3,
        };
        let (rx, ry) = (self.rx[i], self.ry[i]);
        if rx <= 0.0 || ry <= 0.0 {
            return true;
        }
        let cx = if left { self.x0 + rx } else { self.x1 - rx };
        let cy = if top { self.y0 + ry } else { self.y1 - ry };
        let outside_x = if left { x < cx } else { x > cx };
        let outside_y = if top { y < cy } else { y > cy };
        if !(outside_x && outside_y) {
            return true;
        }
        let dx = (x - cx) / rx;
        let dy = (y - cy) / ry;
        dx * dx + dy * dy <= 1.0
    }

    /// The part of pixel `px, py` inside, from a 4 by 4 grid of samples.
    fn coverage(&self, px: f32, py: f32) -> f32 {
        // Whole pixels well inside the straight parts need no sampling.
        if self.contains(px + 0.001, py + 0.001)
            && self.contains(px + 0.999, py + 0.001)
            && self.contains(px + 0.001, py + 0.999)
            && self.contains(px + 0.999, py + 0.999)
            && self.contains(px + 0.5, py + 0.5)
        {
            let near_corner = self.rx.iter().chain(self.ry.iter()).any(|r| *r > 0.0);
            if !near_corner {
                return 1.0;
            }
        }
        let mut n = 0;
        for sy in 0..4 {
            for sx in 0..4 {
                if self.contains(px + (sx as f32 + 0.5) / 4.0, py + (sy as f32 + 0.5) / 4.0) {
                    n += 1;
                }
            }
        }
        n as f32 / 16.0
    }
}
