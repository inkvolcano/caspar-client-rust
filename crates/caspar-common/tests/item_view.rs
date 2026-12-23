//! Replays `oracle/item_view_keys`'s random key and click sequences, which
//! were recorded on real Qt 6.4 `QTreeWidget`s and `QListWidget`s, on
//! `caspar_common::item_view` and checks the current row, the selection, the
//! expanded and ticked rows, `activated` and whether the key was taken after
//! every step (work item 395).

use caspar_common::item_view::{Config, ItemView, Key, Kind, Mode, Model, Mods, Row, Rows};

const GOLDEN: &str = include_str!("golden/item_view/keys.golden");

#[derive(Debug)]
struct Case {
    name: String,
    cfg: Config,
    rows: Rows<usize>,
    steps: Vec<(String, String)>,
}

fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    let mut case: Option<Case> = None;
    let mut step: Option<String> = None;
    for line in GOLDEN.lines() {
        if line.starts_with('#') {
            continue;
        }
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "case" => {
                let tree = rest.contains("kind=tree");
                let mode = if rest.contains("mode=extended") {
                    Mode::Extended
                } else {
                    Mode::Single
                };
                let mut cfg = Config::new(if tree { Kind::Tree } else { Kind::List }, mode);
                // Recorded with the Fusion style (Windows answers the same).
                cfg.arrows_into_children = true;
                cfg.movement_without_selection = true;
                cfg.enter_activates = true;
                if rest.contains("drag=1") {
                    cfg = cfg.with_drag();
                }
                case = Some(Case {
                    name: rest.to_string(),
                    cfg,
                    rows: Rows::default(),
                    steps: Vec::new(),
                });
            }
            "row" => {
                let mut f = rest.splitn(5, ' ');
                let depth = f.next().unwrap().parse().unwrap();
                let enabled = f.next().unwrap() == "1";
                let checked: i32 = f.next().unwrap().parse().unwrap();
                let expanded = f.next().unwrap() == "1";
                let text = f.next().unwrap_or("").to_string();
                let c = case.as_mut().unwrap();
                let key = c.rows.rows.len();
                // A QTreeWidgetItem under a disabled one is disabled too.
                let parent_enabled = c.rows.rows[..key]
                    .iter()
                    .rev()
                    .find(|r| r.depth < depth)
                    .is_none_or(|p| p.enabled);
                let enabled = enabled && parent_enabled;
                c.rows.rows.push(Row {
                    key,
                    depth,
                    text,
                    enabled,
                    checked: (checked >= 0 && enabled).then_some(checked == 1),
                    expanded,
                });
            }
            "key" | "text" | "click" | "pause" => step = Some(line.to_string()),
            "state" => {
                let c = case.as_mut().unwrap();
                c.steps.push((step.take().unwrap(), rest.to_string()));
            }
            "end" => out.push(case.take().unwrap()),
            _ => panic!("{line}"),
        }
    }
    out
}

fn mods(m: &str) -> Mods {
    match m {
        "S" => Mods::SHIFT,
        "C" => Mods::CTRL,
        _ => Mods::NONE,
    }
}

#[test]
fn every_recorded_step_matches_qt() {
    let cases = cases();
    assert!(cases.len() >= 200, "{}", cases.len());
    let mut failures = Vec::new();
    let mut steps = 0;
    for (n, case) in cases.into_iter().enumerate() {
        let mut rows = case.rows.clone();
        let mut view: ItemView<usize> = ItemView::new();
        // The oracle gives the view the focus (not by mouse) first.
        view.focus_in(&rows, &case.cfg, false);
        let mut now = 0.0;
        let mut history = Vec::new();
        for (step, expected) in &case.steps {
            steps += 1;
            now += 0.001;
            let f: Vec<&str> = step.split(' ').collect();
            let out = match f[0] {
                "pause" => {
                    now += 1.0;
                    None
                }
                "click" => {
                    let key = f[1].parse::<usize>().ok();
                    Some(view.click(&rows, &case.cfg, key.as_ref(), mods(f[2])))
                }
                "key" => {
                    let key = match f[1] {
                        "Up" => Key::Up,
                        "Down" => Key::Down,
                        "Left" => Key::Left,
                        "Right" => Key::Right,
                        "Home" => Key::Home,
                        "End" => Key::End,
                        "Space" => Key::Space,
                        "Enter" => Key::Enter,
                        "SelectAll" => Key::SelectAll,
                        other => panic!("{other}"),
                    };
                    Some(view.key(&mut rows, &case.cfg, &key, mods(f[2]), now))
                }
                "text" => {
                    let key = if f[1] == "_" {
                        Key::Space
                    } else if f[1] == "a" && f[2] == "C" {
                        // Ctrl+A is QKeySequence::SelectAll (take_keys too).
                        Key::SelectAll
                    } else {
                        Key::Text(f[1].to_string())
                    };
                    Some(view.key(&mut rows, &case.cfg, &key, mods(f[2]), now))
                }
                other => panic!("{other}"),
            };
            if let Some(o) = &out {
                if let Some((k, ticked)) = o.checked {
                    rows.rows[k].checked = Some(ticked);
                }
            }
            let mut sel: Vec<usize> = view.selected().to_vec();
            sel.sort_unstable();
            let exp: Vec<usize> = (0..rows.len()).filter(|&i| rows.rows[i].expanded).collect();
            let chk: Vec<usize> = (0..rows.len())
                .filter(|&i| rows.rows[i].checked == Some(true))
                .collect();
            let field = |v: &[usize]| {
                if v.is_empty() {
                    "-".to_string()
                } else {
                    v.iter().map(|n| format!("{n},")).collect()
                }
            };
            let act = out
                .as_ref()
                .and_then(|o| o.activated)
                .map_or(-1, |a| a as i64);
            let acc = out.as_ref().is_none_or(|o| o.accepted);
            let got = format!(
                "cur={} sel={} exp={} chk={} act={act} acc={}",
                view.current().map_or(-1, |&c| c as i64),
                field(&sel),
                if case.cfg.kind == Kind::Tree {
                    field(&exp)
                } else {
                    "-".into()
                },
                field(&chk),
                u8::from(acc),
            );
            history.push(format!("{step}\n    qt:   {expected}\n    rust: {got}"));
            if &got != expected {
                failures.push(format!(
                    "case {n} ({}), rows:\n{}\n{}",
                    case.name,
                    case.rows
                        .rows
                        .iter()
                        .map(|r| format!(
                            "  {}{} en={} chk={:?} exp={}",
                            "  ".repeat(r.depth),
                            r.text,
                            r.enabled,
                            r.checked,
                            r.expanded
                        ))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    history.join("\n")
                ));
                break;
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of the cases differ ({steps} steps); first:\n{}",
        failures.len(),
        failures[0]
    );
}
