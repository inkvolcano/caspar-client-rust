//! The Library panel driven as an operator drives `LibraryWidget`, checked by
//! what reaches the event bus. Each test names the slot it covers.

use caspar_common::media_listing::SortBy;
use caspar_panel_library::drag::{self, Dropped};
use caspar_panel_library::mock::MockViewModel;
use caspar_panel_library::{
    DeviceModel, LibraryEvent, LibraryModel, LibraryPanel, MenuAction, MenuEntry, Modifiers, Page,
    PresetModel,
};

fn device(name: &str, address: &str) -> DeviceModel {
    DeviceModel {
        name: name.into(),
        address: address.into(),
        shadow: "No".into(),
        ..DeviceModel::default()
    }
}

fn item(id: i32, name: &str, device: &str, kind: &str, timecode: &str) -> LibraryModel {
    LibraryModel::new(id, name, name, device, kind, 0, timecode)
}

fn view_model() -> MockViewModel {
    let mut vm = MockViewModel::new();
    vm.devices = vec![device("Studio", "10.0.0.1"), device("Backup", "10.0.0.2")];
    vm.library = vec![
        item(1, "AMB", "Studio", "MOVIE", "00:00:10:00"),
        item(2, "CG1080i50", "Studio", "MOVIE", "00:00:20:00"),
        item(3, "GO1080p25", "Backup", "MOVIE", "00:00:30:00"),
        item(4, "jingle", "Studio", "AUDIO", "00:00:05:00"),
        item(5, "logo", "Studio", "STILL", ""),
        item(6, "lower3rd", "Studio", "TEMPLATE", ""),
        item(7, "scores", "Studio", "DATA", ""),
    ];
    vm.presets = vec![PresetModel {
        id: 9,
        name: "Opening".into(),
        value: "<items><item/></items>".into(),
    }];
    vm
}

/// A panel after its first frame: everything loaded through the bus.
fn loaded() -> LibraryPanel<MockViewModel> {
    let mut panel = LibraryPanel::new(view_model());
    panel.load_library();
    MockViewModel::deliver(&mut panel);
    panel
}

fn names(panel: &LibraryPanel<MockViewModel>, page: Page) -> Vec<String> {
    panel
        .tree(page)
        .rows
        .iter()
        .map(|r| r.text(0).to_string())
        .collect()
}

fn take(panel: &mut LibraryPanel<MockViewModel>) -> Vec<LibraryEvent> {
    panel.view_model_mut().fired.drain(..).collect()
}

#[test]
fn load_library_asks_for_all_four_lists() {
    let mut panel = LibraryPanel::new(view_model());
    assert_eq!(panel.title(Page::Movie), "Videos");

    panel.load_library();
    let fired = MockViewModel::deliver(&mut panel);
    assert_eq!(
        fired,
        [
            LibraryEvent::MediaChanged,
            LibraryEvent::TemplateChanged,
            LibraryEvent::DataChanged,
            LibraryEvent::PresetChanged,
            // presetChanged disables Export Preset before it rebuilds.
            LibraryEvent::ExportPresetMenu(false),
        ]
    );

    assert_eq!(panel.title(Page::Tools), "Tools");
    assert_eq!(panel.title(Page::Audio), "Audio (1)");
    assert_eq!(panel.title(Page::Still), "Images (1)");
    assert_eq!(panel.title(Page::Template), "Templates (1)");
    assert_eq!(panel.title(Page::Movie), "Videos (3)");
    assert_eq!(panel.title(Page::Data), "Stored Data (1)");
    assert_eq!(panel.title(Page::Preset), "Presets (1)");
    assert_eq!(panel.page(), Page::Tools);
}

// difference: panel-library/filter-applies-enter-only-clearing-box
#[test]
fn filter_library_applies_on_enter_to_every_list() {
    let mut panel = loaded();
    panel.set_filter_text("go");

    // Typing alone changes nothing.
    assert_eq!(names(&panel, Page::Movie).len(), 3);

    panel.filter_library();
    let fired = MockViewModel::deliver(&mut panel);
    assert_eq!(fired[0], LibraryEvent::LibraryFilterChanged("go".into()));
    assert_eq!(names(&panel, Page::Movie), ["GO1080p25"]);
    assert_eq!(names(&panel, Page::Audio), Vec::<String>::new());
    assert_eq!(panel.title(Page::Movie), "Videos (1)");
    assert_eq!(panel.title(Page::Preset), "Presets (0)");

    // Clearing the box (its clear button) does not refresh until Enter.
    panel.set_filter_text("");
    assert_eq!(names(&panel, Page::Movie), ["GO1080p25"]);
    panel.filter_library();
    MockViewModel::deliver(&mut panel);
    assert_eq!(names(&panel, Page::Movie).len(), 3);
}

#[test]
fn the_device_filter_limits_every_list_but_presets() {
    let mut panel = loaded();
    panel.on_device_added("10.0.0.1");
    panel.on_device_added("10.0.0.2");

    panel.press_device(2); // Backup
    MockViewModel::deliver(&mut panel);
    assert_eq!(panel.device_filter().text(), "Backup");
    assert_eq!(names(&panel, Page::Movie), ["GO1080p25"]);
    assert_eq!(names(&panel, Page::Template), Vec::<String>::new());
    assert_eq!(names(&panel, Page::Preset), ["Opening"]);

    panel.press_device(0); // All
    MockViewModel::deliver(&mut panel);
    assert_eq!(names(&panel, Page::Movie).len(), 3);
}

#[test]
fn a_shadow_server_never_joins_the_device_filter() {
    let mut vm = view_model();
    vm.devices.push(DeviceModel {
        shadow: "Yes".into(),
        ..device("Mirror", "10.0.0.3")
    });
    let mut panel = LibraryPanel::new(vm);
    panel.on_device_added("10.0.0.3");
    panel.on_device_added("10.9.9.9");
    assert_eq!(panel.device_filter().items().len(), 1);
}

#[test]
fn servers_at_start_join_the_filter_as_the_original_announced_them() {
    // The Device table in getDevice() order (by name). The original adds one
    // entry per row while its name-keyed map fills, naming the first server
    // (UTF-16 order) at that row's address (item 366).
    let mut panel = LibraryPanel::new(view_model());
    let studio_a = device("Studio", "10.0.0.1");
    let studio_b = device("Studio", "10.0.0.2");
    let shadow = DeviceModel {
        shadow: "Yes".into(),
        ..device("Mirror", "10.0.0.3")
    };
    // U+FF33 sorts before U+1D516 in the table (UTF-8) but after it in the
    // map (UTF-16): once both are in, the address names the U+1D516 one.
    let high = device("\u{1D516}erver", "10.0.0.4");
    let private = device("\u{FF33}tudio", "10.0.0.4");
    panel.on_devices_at_start(&[shadow, studio_a, studio_b, private, high]);
    let names: Vec<&str> = panel
        .device_filter()
        .items()
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(
        names,
        ["All", "Studio", "Studio", "\u{FF33}tudio", "\u{1D516}erver"]
    );
}

#[test]
fn media_changed_applies_the_stored_sort_and_drop_frame_notation() {
    let mut vm = view_model();
    vm.configuration
        .insert("UseDropFrameNotation".into(), "true".into());
    vm.configuration
        .insert("LibrarySortBy".into(), "longest".into());
    let mut panel = LibraryPanel::new(vm);
    panel.load_library();
    MockViewModel::deliver(&mut panel);

    assert_eq!(panel.sort_by(), SortBy::Longest);
    assert_eq!(
        names(&panel, Page::Movie),
        ["GO1080p25", "CG1080i50", "AMB"]
    );
    assert_eq!(panel.tree(Page::Movie).rows[0].text(6), "00:00:30.00");
}

// difference: panel-library/sort-control-shown
#[test]
fn choosing_a_sort_stores_it_and_rebuilds_the_media() {
    let mut panel = loaded();
    panel.set_sort(SortBy::Longest);
    assert_eq!(panel.view_model().configuration["LibrarySortBy"], "longest");
    assert_eq!(names(&panel, Page::Movie)[0], "GO1080p25");
    // Rebuilt directly, not through the bus.
    assert!(take(&mut panel).is_empty());
}

#[test]
fn current_item_changed_selects_for_the_inspector() {
    let mut panel = loaded();
    panel.set_page(Page::Movie);
    panel.click(Page::Movie, 1, Modifiers::NONE);
    assert_eq!(
        take(&mut panel),
        [LibraryEvent::LibraryItemSelected(item(
            2,
            "CG1080i50",
            "Studio",
            "MOVIE",
            "00:00:20:00"
        ))]
    );

    // The same row again is not a change.
    panel.click(Page::Movie, 1, Modifiers::NONE);
    assert!(take(&mut panel).is_empty());
}

#[test]
fn stored_data_and_presets_do_not_select_for_the_inspector() {
    let mut panel = loaded();
    panel.set_page(Page::Data);
    panel.click(Page::Data, 0, Modifiers::NONE);
    assert!(take(&mut panel).is_empty());

    panel.set_page(Page::Preset);
    panel.click(Page::Preset, 0, Modifiers::NONE);
    assert_eq!(take(&mut panel), [LibraryEvent::ExportPresetMenu(true)]);
}

#[test]
fn item_double_clicked_adds_to_the_rundown() {
    let mut panel = loaded();
    panel.double_click(Page::Movie, 0);
    panel.double_click(Page::Data, 0);
    panel.double_click(Page::Preset, 0);
    assert_eq!(
        take(&mut panel),
        [
            LibraryEvent::AddRundownItem(item(1, "AMB", "Studio", "MOVIE", "00:00:10:00")),
            LibraryEvent::AddTemplateData {
                value: "scores".into(),
                stored_data: true
            },
            LibraryEvent::AddPresetItem("<items><item/></items>".into()),
        ]
    );
}

#[test]
fn a_tool_becomes_a_rundown_item_of_its_type() {
    let mut panel = loaded();
    // Row 0 is "Library", 1..=5 its tools; row 6 "Mixer", 7 "Anchor Point".
    let tree = panel.tree(Page::Tools);
    assert_eq!(tree.rows[7].text(0), "Anchor Point");

    panel.double_click(Page::Tools, 7);
    assert_eq!(
        take(&mut panel),
        [LibraryEvent::AddRundownItem(LibraryModel::new(
            0,
            "Anchor Point",
            "Anchor Point",
            "",
            "ANCHOR",
            0,
            ""
        ))]
    );
}

#[test]
fn toggle_expand_item_opens_and_closes_a_category() {
    let mut panel = loaded();
    assert_eq!(panel.tree(Page::Tools).visible().len(), 48);

    panel.click(Page::Tools, 0, Modifiers::NONE);
    assert!(!panel.tree(Page::Tools).is_expanded(0));
    assert_eq!(panel.tree(Page::Tools).visible().len(), 43);
    // The click clears the selection; the category is still current.
    assert!(panel.tree(Page::Tools).selection().is_empty());
    assert_eq!(panel.tree(Page::Tools).current(), Some(0));

    panel.click(Page::Tools, 0, Modifiers::NONE);
    assert!(panel.tree(Page::Tools).is_expanded(0));
}

#[test]
fn a_selected_category_gets_no_context_menu() {
    let mut panel = loaded();
    assert_eq!(panel.context_menu(Page::Tools), None);

    panel.click(Page::Tools, 1, Modifiers::NONE);
    assert_eq!(
        panel.context_menu(Page::Tools),
        Some(vec![MenuEntry::Action(MenuAction::AddItem)])
    );

    // A category can only be in the selection by shift-click across it.
    panel.click(
        Page::Tools,
        7,
        Modifiers {
            shift: true,
            command: false,
        },
    );
    assert!(panel.tree(Page::Tools).is_selected(6));
    assert_eq!(panel.context_menu(Page::Tools), None);
}

#[test]
fn the_selection_keeps_the_order_it_was_made_in() {
    let mut panel = loaded();
    let ctrl = Modifiers {
        command: true,
        shift: false,
    };
    panel.click(Page::Movie, 2, Modifiers::NONE);
    panel.click(Page::Movie, 0, ctrl);
    assert_eq!(panel.tree(Page::Movie).selection(), [2, 0]);

    take(&mut panel);
    panel.menu_action(Page::Movie, MenuAction::AddItem);
    let added: Vec<String> = take(&mut panel)
        .into_iter()
        .map(|e| match e {
            LibraryEvent::AddRundownItem(m) => m.name,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(added, ["GO1080p25", "AMB"]);

    panel.click(Page::Movie, 0, ctrl);
    assert_eq!(panel.tree(Page::Movie).selection(), [2]);

    // Shift selects from the anchor, the last row clicked.
    panel.click(Page::Movie, 2, Modifiers::NONE);
    panel.click(
        Page::Movie,
        0,
        Modifiers {
            shift: true,
            command: false,
        },
    );
    assert_eq!(panel.tree(Page::Movie).selection(), [0, 1, 2]);
}

#[test]
fn stored_data_and_presets_select_one_row_at_a_time() {
    let mut vm = view_model();
    vm.library.push(item(8, "teams", "Studio", "DATA", ""));
    let mut panel = LibraryPanel::new(vm);
    panel.load_library();
    MockViewModel::deliver(&mut panel);

    panel.click(Page::Data, 0, Modifiers::NONE);
    panel.click(
        Page::Data,
        1,
        Modifiers {
            command: true,
            shift: false,
        },
    );
    assert_eq!(panel.tree(Page::Data).selection(), [1]);
}

#[test]
fn an_image_can_be_added_as_an_image_scroller() {
    let mut panel = loaded();
    panel.secondary_click(Page::Still, 0);
    take(&mut panel);
    assert_eq!(
        panel.context_menu(Page::Still),
        Some(vec![
            MenuEntry::Action(MenuAction::AddImage),
            MenuEntry::Action(MenuAction::AddAsImageScroller)
        ])
    );

    panel.menu_action(Page::Still, MenuAction::AddAsImageScroller);
    panel.menu_action(Page::Still, MenuAction::AddImage);
    let kinds: Vec<String> = take(&mut panel)
        .into_iter()
        .map(|e| match e {
            LibraryEvent::AddRundownItem(m) => m.r#type,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(kinds, ["IMAGESCROLLER", "STILL"]);
}

#[test]
fn stored_data_is_added_to_the_template() {
    let mut panel = loaded();
    panel.secondary_click(Page::Data, 0);
    panel.menu_action(Page::Data, MenuAction::AddStoredData);
    assert_eq!(
        take(&mut panel),
        [LibraryEvent::AddTemplateData {
            value: "scores".into(),
            stored_data: true
        }]
    );
}

#[test]
fn a_preset_is_deleted_from_the_menu_or_with_the_delete_key() {
    let mut panel = loaded();
    assert_eq!(
        panel.context_menu(Page::Preset),
        None,
        "nothing selected, no menu"
    );
    panel.click(Page::Preset, 0, Modifiers::NONE);
    assert_eq!(
        panel.context_menu(Page::Preset),
        Some(vec![
            MenuEntry::Action(MenuAction::AddItem),
            MenuEntry::Separator,
            MenuEntry::Action(MenuAction::Delete)
        ])
    );

    panel.delete_key(Page::Movie); // Only Presets act on Delete.
    assert_eq!(panel.view_model().presets.len(), 1);

    panel.delete_key(Page::Preset);
    MockViewModel::deliver(&mut panel);
    assert!(panel.view_model().presets.is_empty());
    assert_eq!(panel.title(Page::Preset), "Presets (0)");
}

#[test]
fn a_repository_rundown_makes_the_library_read_only() {
    let mut panel = loaded();
    panel.on_repository_rundown(true);

    panel.click(Page::Movie, 0, Modifiers::NONE);
    panel.double_click(Page::Movie, 0);
    panel.secondary_click(Page::Movie, 0);
    assert!(take(&mut panel).is_empty());
    assert!(panel.tree(Page::Movie).selection().is_empty());
    assert_eq!(panel.context_menu(Page::Movie), None);
    assert_eq!(panel.start_drag(Page::Movie, 0), None);

    panel.on_repository_rundown(false);
    panel.double_click(Page::Movie, 0);
    assert_eq!(take(&mut panel).len(), 1);
}

#[test]
fn a_drag_carries_the_selection_to_the_rundown() {
    let mut panel = loaded();
    let ctrl = Modifiers {
        command: true,
        shift: false,
    };
    panel.click(Page::Movie, 0, Modifiers::NONE);
    panel.click(Page::Movie, 2, ctrl);

    // Dragging a selected row takes the whole selection.
    let payload = panel.start_drag(Page::Movie, 2).unwrap();
    assert_eq!(payload.mime, drag::LIBRARY_ITEM_MIME);
    let Some(Dropped::Items(models)) = drag::decode(&payload) else {
        panic!()
    };
    let names: Vec<&str> = models.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["AMB", "GO1080p25"]);

    // Dragging an unselected row selects it alone first.
    let payload = panel.start_drag(Page::Movie, 1).unwrap();
    assert!(payload
        .data
        .starts_with("<treeWidgetVideo>,,CG1080i50,,2,,"));
    assert_eq!(panel.tree(Page::Movie).selection(), [1]);
}

#[test]
fn dragging_a_category_does_not_fold_it() {
    let mut panel = loaded();
    let payload = panel.start_drag(Page::Tools, 0).unwrap();
    assert!(panel.tree(Page::Tools).is_expanded(0));
    assert_eq!(payload.data, "<treeWidgetTool>,,Library,,,,,,,,,,,,");
}

#[test]
fn a_preset_and_stored_data_drag_their_own_payloads() {
    let mut panel = loaded();
    let preset = panel.start_drag(Page::Preset, 0).unwrap();
    assert_eq!(
        drag::decode(&preset),
        Some(Dropped::Preset("<items><item/></items>".into()))
    );
    let data = panel.start_drag(Page::Data, 0).unwrap();
    assert_eq!(data.mime, drag::LIBRARY_DATA_ITEM_MIME);
    assert_eq!(drag::decode(&data), Some(Dropped::Data("scores".into())));
}

#[test]
fn presets_are_imported_and_exported_through_files() {
    let dir = std::env::temp_dir().join(format!("caspar-library-panel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let mut panel = loaded();
    assert_eq!(panel.export_preset_name(), None, "nothing selected");

    let source = dir.join("Closing.v1.xml");
    std::fs::write(&source, "<items>\r\n</items>\r\n").unwrap();
    panel.import_preset(&source).unwrap();
    MockViewModel::deliver(&mut panel);
    assert_eq!(names(&panel, Page::Preset), ["Closing", "Opening"]);
    assert_eq!(
        panel.tree(Page::Preset).rows[0].text(2),
        "<items>\n</items>\n"
    );

    panel.click(Page::Preset, 1, Modifiers::NONE);
    assert_eq!(panel.export_preset_name().as_deref(), Some("Opening"));
    let target = dir.join("out.xml");
    panel.export_preset(&target).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"<items><item/></items>");

    take(&mut panel);
    let empty = dir.join("empty.xml");
    std::fs::write(&empty, "").unwrap();
    panel.import_preset(&empty).unwrap();
    assert!(take(&mut panel).is_empty(), "an empty file is not stored");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ograf_graphics_join_the_templates_only_when_switched_on() {
    let dir = std::env::temp_dir().join(format!("caspar-library-ograf-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("SEVILLE")).unwrap();
    std::fs::write(dir.join("SEVILLE/l3rd.ograf.json"), "{}").unwrap();

    let mut vm = view_model();
    vm.devices[0].template_path = dir.to_string_lossy().into_owned();
    let mut panel = LibraryPanel::new(vm);
    panel.template_changed();
    assert_eq!(names(&panel, Page::Template), ["lower3rd"]);

    panel
        .view_model_mut()
        .configuration
        .insert("OgrafEnabled".into(), "true".into());
    panel.template_changed();
    assert_eq!(
        names(&panel, Page::Template),
        ["lower3rd", "l3rd  -  SEVILLE/l3rd"]
    );
    assert_eq!(panel.title(Page::Template), "Templates (2)");

    panel.double_click(Page::Template, 1);
    let fired = take(&mut panel);
    let LibraryEvent::AddRundownItem(model) = &fired[0] else {
        panic!()
    };
    assert_eq!(model.label, "SEVILLE/l3rd");
    assert_eq!(model.r#type, "TEMPLATE");
    assert_eq!(model.device_name, "Studio");

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn collapsing_is_remembered_by_the_panel_helper() {
    let mut panel = loaded();
    assert!(!panel.is_collapsed());
    panel.toggle_collapsed();
    assert!(panel.is_collapsed());
    assert!(panel.view_model().collapsed);

    let mut vm = view_model();
    vm.collapsed = true;
    assert!(LibraryPanel::new(vm).is_collapsed());
}

#[test]
fn the_drop_channel_and_layer_default_and_clamp() {
    let mut panel = loaded();
    assert_eq!((panel.drop_channel(), panel.drop_videolayer()), (1, 10));
    panel.set_drop_channel(120);
    panel.set_drop_videolayer(0);
    assert_eq!((panel.drop_channel(), panel.drop_videolayer()), (99, 1));
}

#[test]
fn arrow_keys_move_the_current_row() {
    let mut panel = loaded();
    panel.step(Page::Movie, true);
    assert_eq!(panel.tree(Page::Movie).current(), Some(0));
    panel.step(Page::Movie, true);
    panel.step(Page::Movie, true);
    panel.step(Page::Movie, true);
    assert_eq!(panel.tree(Page::Movie).current(), Some(2));
    assert_eq!(panel.tree(Page::Movie).selection(), [2]);
    let selected: Vec<LibraryEvent> = take(&mut panel);
    assert_eq!(selected.len(), 3, "one change per row actually moved to");
}

#[test]
fn home_and_end_move_the_current_row_to_the_ends() {
    // QAbstractItemView::moveCursor's MoveHome/MoveEnd: the keyboard-only
    // show (work item 358) walks the Tools list from Home.
    use caspar_panel_library::panel::Move;
    let mut panel = loaded();
    panel.move_current(Page::Movie, Move::End);
    assert_eq!(
        panel.tree(Page::Movie).current(),
        Some(0),
        "no current row: the first"
    );
    panel.move_current(Page::Movie, Move::End);
    let last = panel.tree(Page::Movie).current();
    assert!(last.is_some_and(|r| r > 0));
    assert_eq!(panel.tree(Page::Movie).selection(), [last.unwrap()]);
    panel.move_current(Page::Movie, Move::Home);
    assert_eq!(panel.tree(Page::Movie).current(), Some(0));
}

// difference: panel-library/click-tools-category-selects-inspector-empty
#[test]
fn a_tools_category_selects_an_empty_item_and_adds_one_with_no_type() {
    let mut panel = loaded();
    panel.set_page(Page::Tools);
    panel.click(Page::Tools, 6, Modifiers::NONE); // "Mixer"
                                                  // The category's text only: no type, device or label.
    let mut empty = LibraryModel::new(0, "", "Mixer", "", "", 0, "");
    empty.size = -1;
    assert_eq!(
        take(&mut panel),
        [LibraryEvent::LibraryItemSelected(empty.clone())]
    );
    // The click still folds the category and clears the selection.
    assert!(!panel.tree(Page::Tools).is_expanded(6));
    assert!(panel.tree(Page::Tools).selection().is_empty());

    panel.double_click(Page::Tools, 6);
    assert_eq!(take(&mut panel), [LibraryEvent::AddRundownItem(empty)]);
}

// difference: panel-library/preset-drag-nothing-selected-does-nothing
#[test]
fn a_preset_drag_with_nothing_to_select_does_nothing() {
    let mut vm = view_model();
    vm.presets.clear();
    let mut panel = LibraryPanel::new(vm);
    panel.load_library();
    MockViewModel::deliver(&mut panel);
    assert!(panel.tree(Page::Preset).selected_rows().is_empty());
    assert_eq!(panel.start_drag(Page::Preset, 0), None);
    assert_eq!(panel.start_drag(Page::Data, 3), None);
    assert!(take(&mut panel).is_empty());
}

/// `QTreeView::keyPressEvent` on the Library trees (work item 395): Shift
/// extends from the anchor on the media trees (extended selection), Ctrl
/// moves the current row alone, Ctrl+Space toggles it, Ctrl+A selects every
/// row shown, and typing jumps to the next row that starts with the text.
#[test]
fn media_tree_keys_select_as_qt_does() {
    use caspar_common::item_view::{Key, Mods};
    let mut panel = loaded();
    let page = Page::Movie;
    assert_eq!(names(&panel, page), ["AMB", "CG1080i50", "GO1080p25"]);
    panel.click(page, 0, Modifiers::NONE);
    MockViewModel::deliver(&mut panel);
    panel.key(page, &Key::Down, Mods::SHIFT, 0.0);
    assert_eq!(panel.tree(page).selection(), [0, 1]);
    panel.key(page, &Key::Down, Mods::CTRL, 0.0);
    if cfg!(target_os = "macos") {
        // SH_ItemView_MovementWithoutUpdatingSelection is off in that style:
        // the arrow does nothing with Ctrl (Cmd) held.
        assert_eq!(panel.tree(page).current(), Some(1));
        assert_eq!(panel.tree(page).selection(), [0, 1]);
    } else {
        assert_eq!(panel.tree(page).current(), Some(2));
        assert_eq!(panel.tree(page).selection(), [0, 1], "Ctrl moves alone");
        panel.key(page, &Key::Space, Mods::CTRL, 0.0);
        assert_eq!(panel.tree(page).selection(), [0, 1, 2]);
        panel.key(page, &Key::Space, Mods::CTRL, 0.0);
        assert_eq!(panel.tree(page).selection(), [0, 1]);
    }
    panel.key(page, &Key::Home, Mods::NONE, 0.0);
    assert_eq!(panel.tree(page).selection(), [0]);
    panel.key(page, &Key::SelectAll, Mods::CTRL, 0.0);
    assert_eq!(panel.tree(page).selection(), [0, 1, 2]);
    // Type-ahead: "g" from AMB finds GO1080p25; within 400 ms "c" after
    // "g" is "gc", which nothing starts with; after a pause "c" is new.
    panel.key(page, &Key::Text("g".into()), Mods::NONE, 10.0);
    assert_eq!(panel.tree(page).current(), Some(2));
    assert_eq!(panel.tree(page).selection(), [2]);
    panel.key(page, &Key::Text("c".into()), Mods::NONE, 10.1);
    assert_eq!(panel.tree(page).current(), Some(2));
    panel.key(page, &Key::Text("c".into()), Mods::NONE, 11.0);
    assert_eq!(panel.tree(page).current(), Some(1));
    let fired = MockViewModel::deliver(&mut panel);
    assert!(
        fired
            .iter()
            .any(|e| matches!(e, LibraryEvent::LibraryItemSelected(m) if m.name == "CG1080i50")),
        "a key that moves the current row selects the item: {fired:?}"
    );
}

/// The Tools tree's categories open and close by the keyboard as a
/// `QTreeWidget`'s top-level items do: Left closes (then goes nowhere), Right
/// opens and then steps into the first tool, `-` and `+` too; Left on a tool
/// goes to its category. The macOS style's arrows only open and close.
#[test]
fn tools_categories_open_and_close_by_keys() {
    use caspar_common::item_view::{Key, Mods};
    let mut panel = loaded();
    let page = Page::Tools;
    panel.focus_in(page);
    assert_eq!(panel.tree(page).current(), Some(0));
    assert!(
        panel.tree(page).selection().is_empty(),
        "Tab: current, not selected"
    );
    assert!(panel.tree(page).is_expanded(0));
    panel.key(page, &Key::Left, Mods::NONE, 0.0);
    assert!(!panel.tree(page).is_expanded(0));
    panel.key(page, &Key::Right, Mods::NONE, 0.0);
    assert!(panel.tree(page).is_expanded(0));
    panel.key(page, &Key::Right, Mods::NONE, 0.0);
    if cfg!(target_os = "macos") {
        assert_eq!(panel.tree(page).current(), Some(0), "stays");
    } else {
        assert_eq!(panel.tree(page).current(), Some(1), "into the first tool");
        panel.key(page, &Key::Left, Mods::NONE, 0.0);
        assert_eq!(panel.tree(page).current(), Some(0), "back to the category");
    }
    panel.key(page, &Key::Text("-".into()), Mods::NONE, 5.0);
    assert!(!panel.tree(page).is_expanded(0));
    panel.key(page, &Key::Down, Mods::NONE, 5.0);
    assert!(
        !panel.tree(page).is_top_level(1) && panel.tree(page).current() != Some(1),
        "a closed category's tools are skipped"
    );
}
