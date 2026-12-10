//! One test per entry of DIFFERENCES.md that no oracle case already pins
//! (work item 219). Each names its entry with a `// difference:` comment;
//! `tools/differences-index.py` lists them in docs/differences-index.md.

use std::collections::HashMap;

use caspar_commands::active_animation::{ActiveAnimation, DURATION_MS};
use caspar_commands::clone_group::CloneGroupRegistry;
use caspar_commands::ptree::{self, Ptree};
use caspar_commands::rundown_xml::read_items;
use caspar_commands::xml_writer::XmlWriter;
use caspar_commands::{
    ClipCommand, Command, GridCommand, HttpGetCommand, HttpPostCommand, KeyValueModel, PlayoutCommand,
    TemplateCommand,
};

fn properties(inner: &str) -> Ptree {
    ptree::read_xml(&format!("<properties>{inner}</properties>"))
        .unwrap()
        .get_child("properties")
        .unwrap()
        .clone()
}

fn written(command: &Command) -> Ptree {
    let mut writer = XmlWriter::to_string_target();
    writer.write_start_document();
    writer.write_start_element("properties");
    command.write_properties(&mut writer);
    writer.write_end_element();
    writer.write_end_document();
    ptree::read_xml(&writer.into_string())
        .unwrap()
        .get_child("properties")
        .unwrap()
        .clone()
}

fn item(item_type: &str, label: &str) -> String {
    format!("<item><type>{item_type}</type><label>{label}</label></item>")
}

// difference: commands/unknown-item-type-skipped
#[test]
fn an_unknown_item_type_is_left_out_and_the_rest_is_read() {
    let xml = format!(
        "<items>{}{}{}</items>",
        item("MOVIE", "first"),
        item("HOLOGRAM", "from a newer client"),
        item("STILL", "last")
    );
    let read = read_items(&xml);
    assert_eq!(read.error, None);
    let labels: Vec<_> = read.items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, ["first", "last"]);
}

// difference: commands/registries-not-global
#[test]
fn two_registries_do_not_share_groups() {
    let mut one = CloneGroupRegistry::<u32>::new();
    let two = CloneGroupRegistry::<u32>::new();
    one.register("g", 1);
    one.register("g", 2);
    assert_eq!(one.members("g"), [1, 2]);
    assert!(two.members("g").is_empty());
    assert_eq!(two.group_ids().count(), 0);
}

// difference: commands/group-members-sync-order-they-joined
#[test]
fn group_members_are_kept_in_the_order_they_joined() {
    let mut registry = CloneGroupRegistry::<u32>::new();
    for key in [30, 10, 20] {
        registry.register("g", key);
    }
    assert_eq!(registry.members("g"), [30, 10, 20]);
}

// difference: commands/signals-queue
#[test]
fn signals_wait_in_a_queue_until_the_owner_takes_them() {
    let mut command: Command = PlayoutCommand::new().into();
    if let Command::Playout(p) = &mut command {
        p.set_channel(3);
    }
    let copy = command.clone();
    let pending = command.take_signals();
    assert!(pending.contains(&"propertyChanged"), "{pending:?}");
    assert!(command.take_signals().is_empty(), "taken once");
    let mut copy = copy;
    assert!(copy.take_signals().is_empty(), "a clone starts with none");

    command.base_mut().signals.set_blocked(true);
    if let Command::Playout(p) = &mut command {
        p.set_channel(4);
    }
    assert!(command.take_signals().is_empty(), "blocked");
}

// difference: commands/parser-reads-unicode-scalar-values
#[test]
fn a_character_outside_the_bmp_reads_as_one_character() {
    let read = read_items(&format!("<items>{}</items>", item("MOVIE", "a😀b")));
    assert_eq!(read.items[0].label, "a😀b");
    assert_eq!(read.items[0].label.chars().count(), 3);
}

// difference: commands/active-animation-driven-caller-s-clock
#[test]
fn the_active_animation_answers_for_the_time_it_is_given() {
    let mut animation = ActiveAnimation::new();
    animation.start(1);
    assert!(animation.style_at(0).is_some());
    assert_eq!(animation.value(), 255);
    assert!(animation.style_at(DURATION_MS / 2).is_some());
    assert!(animation.is_running());
    animation.style_at(DURATION_MS);
    assert_eq!(animation.value(), 0);
    assert!(!animation.is_running(), "done after one round of its clock");
    assert_eq!(animation.style_at(DURATION_MS * 2), None);
}

// difference: commands/reading-template-http-rows-replaces-rows-there
#[test]
fn reading_rows_replaces_the_rows_already_there() {
    let mut http = HttpGetCommand::new();
    http.set_http_data_models(vec![KeyValueModel::new("a", "1")]);
    let source: Command = http.clone().into();
    let mut target: Command = http.into();
    target.read_properties(&written(&source)).unwrap();
    let Command::HttpGet(target) = target else {
        unreachable!()
    };
    assert_eq!(target.http_data_models().len(), 1);

    // A source with no rows empties the sibling.
    let empty: Command = HttpGetCommand::new().into();
    let mut target: Command = Command::HttpGet(target);
    target.read_properties(&written(&empty)).unwrap();
    let Command::HttpGet(target) = target else {
        unreachable!()
    };
    assert!(target.http_data_models().is_empty());

    let mut post = HttpPostCommand::new();
    post.set_http_data_models(vec![KeyValueModel::new("a", "1")]);
    let source: Command = post.clone().into();
    let mut target: Command = post.into();
    target.read_properties(&written(&source)).unwrap();
    let Command::HttpPost(target) = target else {
        unreachable!()
    };
    assert_eq!(target.http_data_models().len(), 1);

    let mut template = TemplateCommand::new();
    template.set_template_data_models(vec![KeyValueModel::new("f0", "x")]);
    let source: Command = template.clone().into();
    let mut target: Command = template.into();
    target.read_properties(&written(&source)).unwrap();
    let Command::Template(target) = target else {
        unreachable!()
    };
    assert_eq!(target.template_data_models().len(), 1);
}

// difference: commands/templatecommand-reads-autoplay-without-setter-s
#[test]
fn template_reads_autoplay_without_its_signal() {
    let mut command: Command = TemplateCommand::new().into();
    command.take_signals();
    command
        .read_properties(&properties("<autoplay>true</autoplay>"))
        .unwrap();
    let Command::Template(t) = &mut command else {
        unreachable!()
    };
    assert!(t.auto_play());
    assert!(!command.take_signals().contains(&"autoPlayChanged"));
}

// difference: commands/several-commands-fall-back-misspelt-transtitionduration
#[test]
fn the_misspelt_transition_duration_is_read_by_some_commands_only() {
    let misspelt = properties("<transtitionDuration>7</transtitionDuration>");
    let mut clip: Command = ClipCommand::new().into();
    clip.read_properties(&misspelt).unwrap();
    let Command::Clip(clip) = clip else {
        unreachable!()
    };
    assert_eq!(clip.transition_duration(), 7);

    let mut grid: Command = GridCommand::new().into();
    grid.read_properties(&misspelt).unwrap();
    let Command::Grid(grid) = grid else {
        unreachable!()
    };
    assert_eq!(
        grid.transition_duration(),
        GridCommand::new().transition_duration()
    );

    let both = properties(
        "<transitionDuration>3</transitionDuration><transtitionDuration>7</transtitionDuration>",
    );
    let mut clip: Command = ClipCommand::new().into();
    clip.read_properties(&both).unwrap();
    let Command::Clip(clip) = clip else {
        unreachable!()
    };
    assert_eq!(clip.transition_duration(), 3);
}

// difference: commands/clone-group-sync-goes-through-xml
#[test]
fn a_clone_group_sync_rounds_floats_to_six_digits() {
    let mut registry = CloneGroupRegistry::new();
    let mut commands: HashMap<u32, Command> = HashMap::from([
        (1, ClipCommand::new().into()),
        (2, ClipCommand::new().into()),
    ]);
    registry.register("g", 1);
    registry.register("g", 2);
    if let Some(Command::Clip(c)) = commands.get_mut(&1) {
        c.set_left(0.123_456_79);
    }
    registry.sync_from_source(&mut commands, "g", 1).unwrap();
    let Command::Clip(synced) = &commands[&2] else {
        unreachable!()
    };
    assert_eq!(synced.left(), 0.123457);
}

// difference: commands/0-other-negative-zeros-read-0
#[test]
fn negative_zeros_read_as_positive_zero() {
    for text in ["-0", "-0.0", "-0e5", "-0.000"] {
        let value = ptree::parse_f32(text).unwrap();
        assert_eq!(value, 0.0);
        assert!(value.is_sign_positive(), "{text}");
        let value = ptree::parse_f64(text).unwrap();
        assert!(value.is_sign_positive(), "{text}");
    }
}

// difference: commands/grid-out-int-range-or-nan
// (Boost reads the text "nan" as no number, so the default grid applies.)
#[test]
fn a_grid_out_of_int_range_or_nan_reads_as_int_min() {
    for text in ["2147483648", "1e20", "-1e20"] {
        let mut grid: Command = GridCommand::new().into();
        grid.read_properties(&properties(&format!("<grid>{text}</grid>")))
            .unwrap();
        let Command::Grid(grid) = grid else {
            unreachable!()
        };
        assert_eq!(grid.grid(), i32::MIN, "{text}");
    }
    let mut grid: Command = GridCommand::new().into();
    grid.read_properties(&properties("<grid>3</grid>")).unwrap();
    let Command::Grid(grid) = grid else {
        unreachable!()
    };
    assert_eq!(grid.grid(), 3);
}
