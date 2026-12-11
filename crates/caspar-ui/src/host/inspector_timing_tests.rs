//! When an Inspector edit takes effect, against the original (item 399).
//!
//! Every case in `oracle/inspector_window/timing.txt` is played the way
//! `inspector_timing_oracle.cpp` plays it in the C++ window: a key, a click
//! or a drag at a time, the rundown saved after every step and the
//! properties that changed since the step before written down. So the
//! transcript says whether a value lands on each keystroke, on Return, when
//! the field loses focus, or not at all, and how many undo steps the gesture
//! made. It must match `tests/golden/inspector_timing.golden` except for the
//! cases in `tests/golden/inspector_timing.known`, which give the reason.
//!
//! `INSPECTOR_TIMING_OUT=<dir>` writes the window's transcript there;
//! `INSPECTOR_TIMING=<text>` plays only the cases whose line contains it.

use super::*;

/// "tag: value" for every leaf line of a saved item, repeats numbered.
fn leaves(item: &str) -> Vec<(String, String)> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for line in item.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix('<') else {
            continue;
        };
        let Some(close) = rest.find('>') else {
            continue;
        };
        let tag = &rest[..close];
        if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let Some(value) = rest[close + 1..].strip_suffix(&format!("</{tag}>")) else {
            continue;
        };
        let count = seen.entry(tag.to_string()).or_insert(0);
        let name = if *count > 0 {
            format!("{tag}#{count}")
        } else {
            tag.to_string()
        };
        *count += 1;
        out.push((name, value.to_string()));
    }
    out
}

/// What changed between two saves of the item, as the oracle writes it.
fn changes(before: &str, after: &str) -> String {
    let a = leaves(before);
    let b = leaves(after);
    let old: BTreeMap<&str, &str> = a.iter().map(|(t, v)| (t.as_str(), v.as_str())).collect();
    let mut out = Vec::new();
    for (tag, value) in &b {
        match old.get(tag.as_str()) {
            None => out.push(format!("{tag} (new) {value}")),
            Some(was) if *was != value => out.push(format!("{tag} {was} -> {value}")),
            _ => {}
        }
    }
    for (tag, _) in &a {
        if !b.iter().any(|(t, _)| t == tag) {
            out.push(format!("{tag} (gone)"));
        }
    }
    if out.is_empty() {
        "-".to_string()
    } else {
        out.join("; ")
    }
}

fn key_name(c: char) -> String {
    if c == ' ' {
        "\"space\"".to_string()
    } else {
        format!("\"{c}\"")
    }
}

struct Timing<'a> {
    window: &'a mut Window,
    last: String,
    out: Vec<String>,
}

impl Timing<'_> {
    fn step(&mut self, what: &str) {
        self.window.idle(2);
        let now = item_of(&self.window.save());
        self.out
            .push(format!("{what}: {}", changes(&self.last, &now)));
        self.last = now;
    }

    /// Focus leaves the field: a click where the Inspector has nothing.
    fn leave(&mut self) {
        self.window.click(Pos2::new(WIDTH - 3.0, HEIGHT - 3.0));
        self.step("leave");
    }

    fn slider_of(&self, section: &str, label: &str) -> Result<Seen, String> {
        let (top, bottom) = self.window.section_span(section)?;
        let anchor = self
            .window
            .seen
            .iter()
            .filter(|s| s.rect.center().y > top && s.rect.center().y < bottom)
            .find(|s| s.role == Role::Label && s.text == label)
            .ok_or_else(|| format!("no row \"{label}\""))?;
        self.window
            .seen
            .iter()
            .filter(|s| s.role == Role::Slider)
            .find(|s| (s.rect.center().y - anchor.rect.center().y).abs() < 6.0)
            .cloned()
            .ok_or_else(|| format!("no slider on the row \"{label}\""))
    }

    /// The slider's handle rect: caspar_widgets::Slider's geometry (its left
    /// edge travels the width less the handle).
    fn handle(slider: &Seen) -> Rect {
        let (min, max, value) = slider.slider.unwrap_or((0.0, 1.0, 0.0));
        let r = slider.rect.height() / 2.5;
        let span = slider.rect.width() - 2.0 * r;
        let left = slider.rect.min.x + Self::position(min, max, value, span);
        Rect::from_min_size(
            Pos2::new(left, slider.rect.center().y - r),
            egui::vec2(2.0 * r, 2.0 * r),
        )
    }

    fn position(min: f64, max: f64, value: f64, span: f32) -> f32 {
        if max > min {
            (((value - min) / (max - min)) as f32 * span).round()
        } else {
            0.0
        }
    }

    fn play(&mut self, e: &Edit) -> Result<(), String> {
        self.window.expand(&e.section)?;
        match e.action.as_str() {
            "keys" | "leave" | "plain" | "arrows" => {
                let inputs = self.window.row_inputs(&e.section, &e.label)?;
                let field = inputs
                    .get(e.nth)
                    .cloned()
                    .ok_or_else(|| format!("no field {} on the row \"{}\"", e.nth, e.label))?;
                self.window
                    .click(Pos2::new(field.rect.min.x + 4.0, field.rect.center().y));
                self.step("click");
                if e.action == "arrows" {
                    for _ in 0..e.value.parse::<usize>().unwrap_or(0) {
                        self.window.key(Key::ArrowUp, Modifiers::NONE);
                        self.step("Up");
                    }
                    self.window.key(Key::ArrowDown, Modifiers::NONE);
                    self.step("Down");
                } else {
                    self.window.key(Key::A, Modifiers::COMMAND);
                    self.step("Ctrl+A");
                    if e.value.is_empty() {
                        self.window.key(Key::Delete, Modifiers::NONE);
                        self.step("Delete");
                    }
                    for c in e.value.chars() {
                        if c == '\n' {
                            self.window.key(Key::Enter, Modifiers::NONE);
                            self.step("Return");
                            continue;
                        }
                        self.window
                            .frame(vec![Event::Text(c.to_string())], Modifiers::NONE);
                        self.step(&format!("key {}", key_name(c)));
                    }
                    if e.action == "keys" {
                        self.window.key(Key::Enter, Modifiers::NONE);
                        self.step("Return");
                    }
                }
                self.leave();
            }
            "check" => {
                let inputs = self.window.row_inputs(&e.section, &e.label)?;
                let field = inputs
                    .get(e.nth)
                    .cloned()
                    .ok_or_else(|| format!("no field {} on the row \"{}\"", e.nth, e.label))?;
                self.window.click(field.rect.center());
                self.step("click");
                self.leave();
            }
            "combo" => {
                self.window.edit(e)?;
                self.step("picked");
                self.leave();
            }
            "slider-click" => {
                let slider = self.slider_of(&e.section, &e.label)?;
                let handle = Self::handle(&slider);
                let at = Pos2::new(handle.right() + 40.0, handle.center().y);
                self.window.click(at);
                self.step("click right of the handle");
                self.leave();
            }
            "slider-drag" => {
                let slider = self.slider_of(&e.section, &e.label)?;
                let handle = Self::handle(&slider);
                let mut at = handle.center();
                let offset = at.x - handle.left();
                self.window
                    .frame(vec![Event::PointerMoved(at)], Modifiers::NONE);
                self.window.frame(
                    vec![Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    }],
                    Modifiers::NONE,
                );
                self.step("press on the handle");
                let (min, max, _) = slider.slider.unwrap_or((0.0, 1.0, 0.0));
                let span = slider.rect.width() - handle.width();
                for percent in [50, 60, 70] {
                    // Integer division, as the oracle works the value out.
                    let wanted = min + ((max - min) as i64 * percent / 100) as f64;
                    at.x = slider.rect.min.x + Self::position(min, max, wanted, span) + offset;
                    self.window
                        .frame(vec![Event::PointerMoved(at)], Modifiers::NONE);
                    self.step(&format!("drag to {percent} %"));
                }
                self.window.frame(
                    vec![Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    }],
                    Modifiers::NONE,
                );
                self.step("let go");
                self.leave();
            }
            "slider-key" => {
                let slider = self.slider_of(&e.section, &e.label)?;
                // Focus without a step, as the oracle's setFocus gives it.
                self.window.click(Self::handle(&slider).center());
                self.window.idle(1);
                self.last = item_of(&self.window.save());
                self.window.key(Key::ArrowRight, Modifiers::NONE);
                self.step("Right");
                self.window.key(Key::ArrowRight, Modifiers::NONE);
                self.step("Right");
                self.window.key(Key::PageUp, Modifiers::NONE);
                self.step("Page Up");
                self.window.key(Key::End, Modifiers::NONE);
                self.step("End");
                self.leave();
            }
            other => return Err(format!("unknown action {other}")),
        }
        Ok(())
    }
}

fn run(window: &mut Window, case: &Case, defaults: &BTreeMap<String, String>) -> String {
    let Some(item) = defaults.get(&case.item_type) else {
        return format!("error: no item of type {} in defaults.xml", case.item_type);
    };
    let mut opened = window.open(item);
    // A case's earlier edits (+ lines) set the field up; the timing is of
    // the last one.
    let (setup, timed) = case.edits.split_at(case.edits.len() - 1);
    for e in setup {
        if let Err(problem) = window.edit(e) {
            return format!("error: {problem}");
        }
        window.idle(2);
    }
    if !setup.is_empty() {
        crate::host::undo::commit_inspector_edit(&mut window.vm);
        opened = window.save();
    }
    let steps_before = window.vm.rundown().undo_stack().count();
    let mut timing = Timing {
        last: item_of(&opened),
        window,
        out: Vec::new(),
    };
    let e = timed[0].clone();
    if let Err(problem) = timing.play(&e) {
        timing.out.push(format!("error: {problem}"));
        return timing.out.join("\n");
    }
    let mut out = std::mem::take(&mut timing.out);
    crate::host::undo::commit_inspector_edit(&mut window.vm);
    out.push(format!(
        "undo steps: {}",
        window.vm.rundown().undo_stack().count() - steps_before
    ));
    out.join("\n")
}

fn read_timing_cases() -> Vec<Case> {
    let text = std::fs::read_to_string(format!("{ROOT}/oracle/inspector_window/timing.txt"))
        .expect("timing.txt");
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('+') {
            let parts: Vec<&str> = rest.split('|').collect();
            assert_eq!(parts.len(), 4, "bad edit {line}");
            let case = cases.last_mut().expect("an edit after a case");
            case.edits.push(read_edit(&parts));
            case.line.push('\n');
            case.line.push_str(line);
            continue;
        }
        let parts: Vec<&str> = line.split('|').collect();
        assert_eq!(parts.len(), 5, "bad case {line}");
        cases.push(Case {
            item_type: parts[0].trim().to_string(),
            edits: vec![read_edit(&parts[1..])],
            line: line.to_string(),
        });
    }
    cases
}

fn read_text_golden(name: &str) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(format!("{ROOT}/crates/caspar-ui/tests/golden/{name}"))
        .unwrap_or_default();
    split_transcript(&text)
}

/// Case lines the window answers differently on purpose, with the reason.
fn read_timing_known() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(format!(
        "{ROOT}/crates/caspar-ui/tests/golden/inspector_timing.known"
    ))
    .unwrap_or_default();
    let mut out = BTreeMap::new();
    let mut reason = String::new();
    for line in text.lines() {
        if let Some(r) = line.strip_prefix("# ") {
            reason = r.to_string();
        } else if !line.trim().is_empty() {
            out.insert(line.trim().to_string(), reason.clone());
        }
    }
    out
}

#[test]
fn every_inspector_edit_takes_effect_when_the_original_s_does() {
    let only = std::env::var("INSPECTOR_TIMING").ok();
    let cases: Vec<Case> = read_timing_cases()
        .into_iter()
        .filter(|c| only.as_deref().is_none_or(|o| c.line.contains(o)))
        .collect();
    let golden = read_text_golden("inspector_timing.golden");
    let known = read_timing_known();
    let defaults = read_defaults();
    let mut window = Window::new();
    let mut transcript = String::from("# The Rust window, same cases.\n");
    for case in &cases {
        transcript.push_str(&format!(
            "\n== {}\n{}\n",
            case.line,
            run(&mut window, case, &defaults)
        ));
    }
    if let Ok(dir) = std::env::var("INSPECTOR_TIMING_OUT") {
        std::fs::write(format!("{dir}/inspector_timing.rust.txt"), &transcript).ok();
    }
    let ours = split_transcript(&transcript);
    let mut differ = Vec::new();
    let mut stale = Vec::new();
    for (key, got) in &ours {
        let expected = golden
            .get(key)
            .map(String::as_str)
            .unwrap_or("(not in the golden)");
        let listed = known.contains_key(key.as_str());
        if got != expected && !listed {
            differ.push(format!(
                "== {key}\n--- original\n{expected}\n--- window\n{got}"
            ));
        } else if got == expected && listed {
            stale.push(key.clone());
        }
    }
    if only.is_none() {
        assert_eq!(ours.len(), golden.len(), "every case of the golden is run");
    }
    assert!(
        differ.is_empty(),
        "{} of {} cases take effect at another time than in the original:\n\n{}",
        differ.len(),
        ours.len(),
        differ.join("\n\n")
    );
    assert!(
        stale.is_empty(),
        "listed as known differences but now the same: {stale:?}"
    );
}
