//! Every property the Inspector's forms read and write exists on the real
//! command of that kind, and writes through to it.

use caspar_commands::item_types;
use caspar_commands::Command;
use caspar_panel_inspector::command_props::{get, set};
use caspar_panel_inspector::form::{specs, Row};
use caspar_panel_inspector::host::{ItemKind, TransformData, TransformFill, Value};

fn command_of(kind: ItemKind) -> Command {
    item_types::ALL
        .iter()
        .filter_map(|t| Command::for_item_type(t))
        .find(|c| ItemKind::of(c) == kind)
        .unwrap_or_else(|| panic!("no command for {kind:?}"))
}

fn prop(row: &Row) -> Option<&'static str> {
    match row {
        Row::Combo { prop, .. }
        | Row::Spin { prop, .. }
        | Row::Check { prop, .. }
        | Row::Ratio { prop, .. }
        | Row::Rotation { prop, .. }
        | Row::Scaled { prop, .. }
        | Row::Text { prop, .. }
        | Row::Color { prop, .. } => Some(prop),
        Row::AutoLoop { .. } => None,
    }
}

// difference: panel-inspector/properties-read-name
#[test]
fn every_form_row_reads_a_real_property() {
    let mut missing = Vec::new();
    for spec in specs() {
        let command = command_of(spec.kind);
        for row in &spec.rows {
            let Some(p) = prop(row) else {
                for p in ["autoLoop", "autoLoopDelay"] {
                    if get(&command, p) == Value::None {
                        missing.push(format!("{:?}.{p}", spec.kind));
                    }
                }
                continue;
            };
            if get(&command, p) == Value::None {
                missing.push(format!("{:?}.{p}", spec.kind));
            }
        }
    }
    assert!(missing.is_empty(), "no such property: {missing:?}");
}

#[test]
fn every_form_row_writes_its_property() {
    for spec in specs() {
        for row in &spec.rows {
            let Some(p) = prop(row) else { continue };
            let mut command = command_of(spec.kind);
            let value = match get(&command, p) {
                Value::Bool(b) => Value::Bool(!b),
                Value::Int(i) => Value::Int(i + 1),
                Value::Float(f) => Value::Float(f + 0.25),
                Value::Text(t) => Value::Text(format!("{t}x")),
                other => panic!("{:?}.{p} is {other:?}", spec.kind),
            };
            assert!(set(&mut command, p, &value), "{:?}.{p}", spec.kind);
            assert_eq!(get(&command, p), value, "{:?}.{p}", spec.kind);
        }
    }
}

#[test]
fn base_properties_reach_every_command() {
    let mut movie = Command::for_item_type("MOVIE").unwrap();
    assert!(set(&mut movie, "channel", &Value::Int(3)));
    assert!(set(&mut movie, "note", &Value::Text("check audio".into())));
    assert_eq!(get(&movie, "channel"), Value::Int(3));
    assert_eq!(get(&movie, "baseChannel"), Value::Int(3));
    assert_eq!(get(&movie, "note"), Value::Text("check audio".into()));
    assert_eq!(get(&movie, "noSuchThing"), Value::None);
    assert!(!set(&mut movie, "noSuchThing", &Value::Int(1)));
}

// difference: panel-inspector/properties-read-name
#[test]
fn renamed_getters_answer_to_the_cpp_names() {
    let mut group = Command::for_item_type("GROUP").unwrap();
    assert!(set(&mut group, "loop", &Value::Bool(true)));
    assert_eq!(get(&group, "loop"), Value::Bool(true));
    let mut osc = Command::for_item_type("OSCOUTPUT").unwrap();
    assert!(set(&mut osc, "type", &Value::Text("Float".into())));
    assert_eq!(get(&osc, "type"), Value::Text("Float".into()));
}

#[test]
fn transform_round_trips() {
    let mut still = Command::for_item_type("STILL").unwrap();
    let td = TransformData {
        fill: Some(TransformFill {
            x: 0.25,
            ..TransformFill::default()
        }),
        opacity: Some(0.5),
        ..TransformData::default()
    };
    assert!(set(
        &mut still,
        "transform",
        &Value::Transform(Box::new(td.clone()))
    ));
    assert_eq!(get(&still, "transform"), Value::Transform(Box::new(td)));
}
