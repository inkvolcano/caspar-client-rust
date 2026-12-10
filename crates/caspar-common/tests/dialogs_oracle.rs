//! `button_box` against Qt: every QMessageBox / QDialogButtonBox set-up the
//! C++ client uses (tests/golden/dialogs.cases), in all four platform
//! layouts, compared with what Qt 6 itself lays out and answers
//! (tests/golden/dialogs.golden, written by oracle/dialogs/build.sh).

use caspar_common::button_box::{
    arrange, keys, message_box_escape, BoxButton, ButtonLayout, ButtonRole, FixedRow, MessageSpec,
    Slot, StandardButton,
};

fn standard(name: &str) -> StandardButton {
    use StandardButton::*;
    match name {
        "Ok" => Ok,
        "Save" => Save,
        "SaveAll" => SaveAll,
        "Open" => Open,
        "Yes" => Yes,
        "YesToAll" => YesToAll,
        "No" => No,
        "NoToAll" => NoToAll,
        "Abort" => Abort,
        "Retry" => Retry,
        "Ignore" => Ignore,
        "Close" => Close,
        "Cancel" => Cancel,
        "Discard" => Discard,
        "Help" => Help,
        "Apply" => Apply,
        "Reset" => Reset,
        "RestoreDefaults" => RestoreDefaults,
        other => panic!("unknown button {other}"),
    }
}

fn role(name: &str) -> ButtonRole {
    match name {
        "Accept" => ButtonRole::Accept,
        "Reject" => ButtonRole::Reject,
        "Destructive" => ButtonRole::Destructive,
        "Action" => ButtonRole::Action,
        "Help" => ButtonRole::Help,
        "Yes" => ButtonRole::Yes,
        "No" => ButtonRole::No,
        "Apply" => ButtonRole::Apply,
        "Reset" => ButtonRole::Reset,
        other => panic!("unknown role {other}"),
    }
}

#[derive(Default)]
struct Case {
    kind: String,
    name: String,
    std: Vec<String>,
    custom: Vec<(String, String)>,
    default: String,
    escape: String,
    nofocus: bool,
    rename: Option<(String, String)>,
    field: bool,
    details: bool,
    row: Vec<String>,
}

fn parse(line: &str) -> Case {
    let mut parts = line.splitn(3, ' ');
    let mut c = Case {
        kind: parts.next().unwrap().into(),
        name: parts.next().unwrap().into(),
        ..Case::default()
    };
    for kv in parts
        .next()
        .unwrap_or("")
        .split(';')
        .filter(|s| !s.is_empty())
    {
        let (k, v) = kv.split_once('=').unwrap();
        let (k, v) = (k.trim(), v.trim());
        match k {
            "std" => {
                c.std = v
                    .split('|')
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            }
            "custom" => {
                c.custom = v
                    .split(',')
                    .map(|p| {
                        let (t, r) = p.split_once(':').unwrap();
                        (t.to_string(), r.to_string())
                    })
                    .collect()
            }
            "default" => c.default = v.into(),
            "escape" => c.escape = v.into(),
            "nofocus" => c.nofocus = v == "all",
            "rename" => {
                let (b, t) = v.split_once('=').unwrap();
                c.rename = Some((b.into(), t.into()));
            }
            "field" => c.field = v == "1",
            "details" => c.details = v == "1",
            "row" => c.row = v.split(',').map(String::from).collect(),
            other => panic!("unknown key {other}"),
        }
    }
    c
}

fn row_text(buttons: &[BoxButton], slots: &[Slot]) -> String {
    slots
        .iter()
        .map(|s| match s {
            Slot::Button(i) => buttons[*i].text.clone(),
            Slot::Stretch => "~".into(),
            Slot::Gap => "_".into(),
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn label(buttons: &[BoxButton], i: Option<usize>, none: &str) -> String {
    i.map(|i| buttons[i].text.clone())
        .unwrap_or_else(|| none.into())
}

// The oracle prints Qt's generic button texts in every layout (it forces the
// layout through the style, not the platform theme), so the rows are compared
// with the generic texts here too; the per-theme texts are tested below.
fn line(c: &Case, layout: ButtonLayout) -> String {
    let texts = ButtonLayout::Win;
    if c.kind == "fx" {
        let mut row = FixedRow::new();
        for t in &c.row {
            row = match t.as_str() {
                "~" => row.stretch(),
                t if t.ends_with('!') => row.no_focus_button(&t[..t.len() - 1]),
                t => row.button(t),
            };
        }
        let k = row.keys(c.field);
        let focus = if c.field {
            "QLineEdit".to_string()
        } else {
            label(&row.buttons, k.focus, "-")
        };
        return format!(
            "{} {} order={} default={} focus={} enter={} esc=closed",
            c.name,
            layout.name(),
            row_text(&row.buttons, &row.slots),
            label(&row.buttons, k.default, "-"),
            focus,
            label(&row.buttons, k.enter, "nothing"),
        );
    }
    if c.kind == "mb" {
        let mut spec = if c.name.starts_with("static-") {
            let std: Vec<_> = c.std.iter().map(|s| standard(s)).collect();
            let default = (!c.default.is_empty()).then(|| standard(&c.default));
            let mut spec = MessageSpec::with_layout("t", texts);
            let mut sorted = std.clone();
            sorted.sort();
            for b in sorted {
                let i = spec.add_standard(b);
                if spec.default.is_none()
                    && ((default.is_none() && b.role() == ButtonRole::Accept) || default == Some(b))
                {
                    spec.default = Some(i);
                }
            }
            spec
        } else {
            let std: Vec<_> = c.std.iter().map(|s| standard(s)).collect();
            let mut spec = MessageSpec::with_layout("t", texts).standard_buttons(&std);
            let mut customs = Vec::new();
            for (t, r) in &c.custom {
                customs.push((t.clone(), spec.add_button(t.clone(), role(r))));
            }
            if let Some((b, t)) = &c.rename {
                spec = spec.rename(standard(b), t.clone());
            }
            let find = |spec: &MessageSpec, name: &str| {
                customs
                    .iter()
                    .find(|(t, _)| t == name)
                    .map(|(_, i)| *i)
                    .or_else(|| spec.find(standard(name)))
            };
            if !c.default.is_empty() {
                spec.default = find(&spec, &c.default);
            }
            if !c.escape.is_empty() {
                spec.escape = find(&spec, &c.escape);
            }
            if c.nofocus {
                spec = spec.no_focus();
            }
            spec
        };
        if c.details {
            spec = spec.detailed("details");
        }
        spec.layout = layout;
        let settled = spec.settle();
        let b = &settled.buttons;
        // "closed": the box closes without a button of the list (only the
        // automatically added OK, which the oracle cannot connect to).
        let auto_ok = spec.buttons.is_empty();
        let pressed = |i: Option<usize>, none: &str| {
            if auto_ok && i.is_some() {
                "closed".to_string()
            } else {
                label(b, i, none)
            }
        };
        format!(
            "{} {} order={} default={} focus={} enter={} esc={}",
            c.name,
            layout.name(),
            row_text(b, &settled.slots),
            label(b, settled.keys.default, "-"),
            label(b, settled.keys.focus, "-"),
            pressed(settled.keys.enter, "nothing"),
            pressed(settled.escape, "nothing"),
        )
    } else {
        let mut buttons: Vec<BoxButton> = {
            let mut std: Vec<_> = c.std.iter().map(|s| standard(s)).collect();
            std.sort();
            std.into_iter()
                .map(|b| BoxButton::standard(b, texts))
                .collect()
        };
        for (t, r) in &c.custom {
            buttons.push(BoxButton::custom(t.clone(), role(r)));
        }
        let slots = arrange(&buttons, layout);
        let k = keys(&buttons, &slots, None, c.field);
        let focus = if c.field {
            "QLineEdit".to_string()
        } else {
            label(&buttons, k.focus, "-")
        };
        // Esc rejects a QDialog whatever its buttons.
        format!(
            "{} {} order={} default={} focus={} enter={} esc=closed",
            c.name,
            layout.name(),
            row_text(&buttons, &slots),
            label(&buttons, k.default, "-"),
            focus,
            label(&buttons, k.enter, "nothing"),
        )
    }
}

#[test]
fn every_client_button_set_up_matches_qt() {
    let cases = include_str!("golden/dialogs.cases");
    let golden = include_str!("golden/dialogs.golden");
    let mut ours = Vec::new();
    for l in cases
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let c = parse(l);
        for layout in ButtonLayout::ALL {
            ours.push(line(&c, layout));
        }
    }
    let theirs: Vec<&str> = golden.lines().collect();
    assert_eq!(ours.len(), theirs.len(), "case count");
    let mut wrong = Vec::new();
    for (o, t) in ours.iter().zip(&theirs) {
        if o != t {
            wrong.push(format!("  qt:   {t}\n  rust: {o}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} lines differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn escape_rules() {
    let yes_no = [
        BoxButton::standard(StandardButton::Yes, ButtonLayout::Win),
        BoxButton::standard(StandardButton::No, ButtonLayout::Win),
    ];
    assert_eq!(message_box_escape(&yes_no, None, None), Some(1));
    // Two reject buttons: neither is the escape button.
    let two = [
        BoxButton::custom("A", ButtonRole::Reject),
        BoxButton::custom("B", ButtonRole::Reject),
    ];
    assert_eq!(message_box_escape(&two, None, None), None);
}

#[test]
fn theme_texts() {
    let spec = MessageSpec::with_layout("t", ButtonLayout::Gnome).standard_buttons(&[
        StandardButton::Save,
        StandardButton::Discard,
        StandardButton::Cancel,
    ]);
    let texts: Vec<_> = spec.buttons.iter().map(|b| b.text.as_str()).collect();
    assert_eq!(texts, ["Save", "Cancel", "Close without Saving"]);
    let spec = MessageSpec::with_layout("t", ButtonLayout::Mac)
        .standard_buttons(&[StandardButton::Discard]);
    assert_eq!(spec.buttons[0].text, "Don't Save");
    assert_eq!(
        FixedRow::new().stretch().no_focus_button("&OK").mnemonic(0),
        Some('O')
    );
}
