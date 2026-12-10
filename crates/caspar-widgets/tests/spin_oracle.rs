//! Replays operator sessions on a real `QSpinBox`/`QDoubleSpinBox`
//! (`oracle/number_fields/spin_oracle.cpp`, run under nine system locales)
//! through [`SpinBox`] in a headless egui context: the same keys, typed
//! characters, wheel turns and focus changes, and after every one the same
//! text, value, cursor and selection. Regenerate with
//! `oracle/number_fields/build.sh`.

use caspar_widgets::{line_edit, set_number_locale, SpinBox};
use egui::{Event, Key, Modifiers, MouseWheelUnit, Pos2, RawInput, Rect, Vec2};
use qtcompat::locale::NumberLocale;

const LOCALES: [&str; 9] = [
    "C", "nl_NL", "de_DE", "fr_FR", "de_CH", "sv_SE", "ar_EG", "fa_IR", "en_US",
];

fn unescape(s: &str) -> String {
    let mut units = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'u') {
            chars.next();
            let hex: String = chars.by_ref().take(4).collect();
            units.push(u16::from_str_radix(&hex, 16).expect("hex"));
        } else {
            let mut buf = [0u16; 2];
            units.extend_from_slice(c.encode_utf16(&mut buf));
        }
    }
    String::from_utf16(&units).expect("whole characters")
}

#[derive(Clone)]
struct Case {
    kind_int: bool,
    min: f64,
    max: f64,
    step: f64,
    decimals: usize,
    prefix: String,
    suffix: String,
    special: String,
    value: f64,
    ops: Vec<String>,
}

fn cases() -> Vec<(String, Case)> {
    include_str!("golden/spin/cases.txt")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let p: Vec<&str> = l.split('|').map(str::trim).collect();
            let cfg: Vec<&str> = p[1].split(' ').collect();
            let kind_int = cfg[0] == "int";
            (
                p[0].to_string(),
                Case {
                    kind_int,
                    min: cfg[1].parse().unwrap(),
                    max: cfg[2].parse().unwrap(),
                    step: cfg[3].parse().unwrap(),
                    decimals: if kind_int { 0 } else { cfg[4].parse().unwrap() },
                    prefix: unescape(p[2]),
                    suffix: unescape(p[3]),
                    special: unescape(p[4]),
                    value: p[5].parse().unwrap(),
                    ops: p[6]
                        .split(' ')
                        .filter(|o| !o.is_empty())
                        .map(String::from)
                        .collect(),
                },
            )
        })
        .collect()
}

fn styled<'a>(b: SpinBox<'a>, c: &Case) -> SpinBox<'a> {
    b.prefix(&c.prefix)
        .suffix(&c.suffix)
        .special_value_text(&c.special)
        .step(c.step)
        .width(200.0)
}

struct Harness {
    ctx: egui::Context,
    case: Case,
    int: i32,
    double: f64,
    edit_id: Option<egui::Id>,
    rect: Rect,
}

impl Harness {
    fn new(case: Case, locale: &str) -> Self {
        let ctx = egui::Context::default();
        set_number_locale(&ctx, NumberLocale::named(locale));
        let mut h = Self {
            ctx,
            int: case.value as i32,
            double: case.value,
            case,
            edit_id: None,
            rect: Rect::NOTHING,
        };
        h.frame(vec![]);
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0))),
            events,
            ..Default::default()
        };
        let c = self.case.clone();
        let (int, double) = (&mut self.int, &mut self.double);
        let mut out = None;
        let o = self.ctx.run_ui(input, |ui| {
            let r = if c.kind_int {
                ui.add(styled(
                    SpinBox::new(int).range(c.min as i32..=c.max as i32),
                    &c,
                ))
            } else {
                ui.add(styled(
                    SpinBox::new(double)
                        .decimals(c.decimals)
                        .range(c.min..=c.max),
                    &c,
                ))
            };
            out = Some((r.id, r.rect));
        });
        let mut o = o;
        o.textures_delta.clear();
        let (id, rect) = out.expect("drawn");
        self.edit_id = Some(id);
        self.rect = rect;
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
    }

    fn state(&self) -> String {
        let (text, cursor, anchor) = line_edit(&self.ctx, self.edit_id.unwrap()).expect("shown");
        let value = if self.case.kind_int {
            self.int.to_string()
        } else {
            format!("{:?}", self.double)
        };
        format!("{text}|{value}|{cursor}|{anchor}")
    }

    fn run(&mut self, op: &str) {
        let id = self.edit_id.unwrap();
        match op {
            "sel" => self.key(Key::A, Modifiers::COMMAND),
            "bs" => self.key(Key::Backspace, Modifiers::NONE),
            "del" => self.key(Key::Delete, Modifiers::NONE),
            "left" => self.key(Key::ArrowLeft, Modifiers::NONE),
            "right" => self.key(Key::ArrowRight, Modifiers::NONE),
            "home" => self.key(Key::Home, Modifiers::NONE),
            "end" => self.key(Key::End, Modifiers::NONE),
            "up" => self.key(Key::ArrowUp, Modifiers::NONE),
            "down" => self.key(Key::ArrowDown, Modifiers::NONE),
            "pgup" => self.key(Key::PageUp, Modifiers::NONE),
            "pgdn" => self.key(Key::PageDown, Modifiers::NONE),
            "cup" => self.key(Key::ArrowUp, Modifiers::COMMAND),
            "cdown" => self.key(Key::ArrowDown, Modifiers::COMMAND),
            "enter" => self.key(Key::Enter, Modifiers::NONE),
            "out" => {
                self.ctx.memory_mut(|m| m.surrender_focus(id));
                self.frame(vec![]);
            }
            "in" => {
                self.ctx.memory_mut(|m| m.request_focus(id));
                self.frame(vec![]);
            }
            op if op.starts_with("t:") => {
                for c in unescape(&op[2..]).chars() {
                    self.frame(vec![Event::Text(c.to_string())]);
                }
            }
            op if op.starts_with("w:") || op.starts_with("cw:") => {
                let ctrl = op.starts_with('c');
                let angle: f32 = op[if ctrl { 3 } else { 2 }..].parse().unwrap();
                let over = self.rect.center();
                self.frame(vec![Event::PointerMoved(over)]);
                self.frame(vec![Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta: Vec2::new(0.0, angle / 120.0),
                    modifiers: if ctrl {
                        Modifiers::COMMAND
                    } else {
                        Modifiers::NONE
                    },
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                }]);
            }
            other => panic!("unknown op {other}"),
        }
    }
}

fn qt_value(kind_int: bool, s: &str) -> String {
    if kind_int {
        s.to_string()
    } else {
        // Qt prints %.17g; compare as numbers.
        format!("{:?}", s.parse::<f64>().unwrap())
    }
}

#[test]
fn spin_boxes_type_step_and_scroll_as_qt_does_in_every_locale() {
    let cases = cases();
    let mut failures = Vec::new();
    let mut checked = 0;
    for locale in LOCALES {
        let golden = match locale {
            "C" => include_str!("golden/spin/C.txt"),
            "nl_NL" => include_str!("golden/spin/nl_NL.txt"),
            "de_DE" => include_str!("golden/spin/de_DE.txt"),
            "fr_FR" => include_str!("golden/spin/fr_FR.txt"),
            "de_CH" => include_str!("golden/spin/de_CH.txt"),
            "sv_SE" => include_str!("golden/spin/sv_SE.txt"),
            "ar_EG" => include_str!("golden/spin/ar_EG.txt"),
            "fa_IR" => include_str!("golden/spin/fa_IR.txt"),
            _ => include_str!("golden/spin/en_US.txt"),
        };
        let mut lines = golden.lines().filter(|l| !l.starts_with('#'));
        for (id, case) in &cases {
            let head = lines.next().expect("case header");
            assert!(head.starts_with(&format!("== {id} |")), "{locale}: {head}");
            let mut h = Harness::new(case.clone(), locale);
            // Start where Qt's line edit started (focus put there by code).
            let want: Vec<&str> = head.splitn(2, " | ").nth(1).unwrap().split('|').collect();
            let id_ = h.edit_id.unwrap();
            h.ctx.memory_mut(|m| m.request_focus(id_));
            let mut state = egui::TextEdit::load_state(&h.ctx, id_).unwrap_or_default();
            let (c, a): (usize, usize) = (want[2].parse().unwrap(), want[3].parse().unwrap());
            state.cursor.set_char_range(Some(egui::text::CCursorRange {
                primary: egui::text::CCursor::new(c),
                secondary: egui::text::CCursor::new(a),
                h_pos: None,
            }));
            state.store(&h.ctx, id_);
            h.frame(vec![]);
            let mut broken = false;
            for op in &case.ops {
                let line = lines.next().expect("op line");
                let (gop, gstate) = line.split_once(" | ").unwrap();
                assert_eq!(gop, op, "{locale} case {id}");
                h.run(op);
                checked += 1;
                if broken {
                    continue;
                }
                let g: Vec<&str> = gstate.split('|').collect();
                let want = format!(
                    "{}|{}|{}|{}",
                    unescape(g[0]),
                    qt_value(case.kind_int, g[1]),
                    g[2],
                    g[3]
                );
                let got = h.state();
                if got != want {
                    failures.push(format!(
                        "{locale} case {id} after `{op}` (ops {:?}): want {want:?}, got {got:?}",
                        case.ops
                    ));
                    broken = true;
                }
            }
        }
    }
    assert!(checked > 1000, "only {checked} steps");
    assert!(
        failures.is_empty(),
        "{} sessions differ from Qt:\n{}",
        failures.len(),
        failures[..failures.len().min(25)].join("\n")
    );
}
