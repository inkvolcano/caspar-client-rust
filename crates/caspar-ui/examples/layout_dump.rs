//! The Rust half of tools/layout-carryover: the window on a database (one
//! the C++ client may have written), drawn at MainWindow.ui's size, then
//! where every panel is, in the C++ half's format (heights as the C++
//! panel's: the dock cell less its tab bar and margins):
//!
//! ```text
//! column <index> <names>
//! panel <id> <column> <x> <y> <width> <height>
//! ```
//!
//! ```sh
//! cargo run -p caspar-ui --example layout_dump -- <database> <out.txt>
//! ```

use caspar_core::client::DatabaseSource;
use caspar_ui::config::Config;
use caspar_ui::dock::Tab;
use caspar_ui::layout::{self, ColumnContent, ColumnItem, CompoundRow};
use caspar_ui::panels::Panels;
use caspar_ui::{CasparApp, Options};
use eframe::egui::Vec2;
use egui_kittest::Harness;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The screen the C++ half runs on (Xvfb 1920 x 1080, no panels): the
/// height the layout fits panels to, as the Rust window assumes without one.
const SCREEN_HEIGHT: i32 = 1080;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(database), Some(out)) = (args.next(), args.next()) else {
        eprintln!("usage: layout_dump <database> <out.txt>");
        std::process::exit(2);
    };
    for var in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
        std::env::remove_var(var);
    }
    let config: Config = {
        let db = caspar_db::Database::open(&database).expect("the database");
        db.get_all_configurations().into_iter().collect()
    };
    let source = DatabaseSource::File(database.into());
    let mut harness = Harness::builder()
        .with_size(Vec2::new(1460.0, 950.0))
        .with_max_steps(8)
        // egui_dock's splitters have no names (the accessibility audits own that).
        .with_accessibility_check(false)
        .build_eframe(move |cc| {
            CasparApp::new(
                cc,
                Options {
                    database: Some(source),
                    ..Default::default()
                },
            )
        });
    harness.run_steps(6);
    let places = harness.state_mut().panel_places();
    let chrome = harness.state().dock_chrome();
    harness.state_mut().shut_down();

    // Which column each panel is in: the layout the window was built from.
    let layout = layout::build(&config, &Panels::new(&config), SCREEN_HEIGHT);
    let mut text = String::new();
    let mut column_of = BTreeMap::new();
    for (index, column) in layout.columns.iter().enumerate() {
        let mut names = column.names.clone();
        names.sort();
        let _ = writeln!(text, "column {index} {}", names.join(","));
        let mut ids = Vec::new();
        match &column.content {
            ColumnContent::Main { simple_mode } => {
                ids.push(
                    if *simple_mode {
                        "<simple-mode>"
                    } else {
                        "<rundown>"
                    }
                    .to_string(),
                );
            }
            ColumnContent::Side { items } => panels_in(items, &mut ids),
            ColumnContent::Compound { rows } => {
                for row in rows {
                    match row {
                        CompoundRow::Span {
                            panel: Some(slot), ..
                        } => ids.push(slot.id.clone()),
                        CompoundRow::Segment { columns, .. } => {
                            columns.iter().for_each(|c| panels_in(c, &mut ids));
                        }
                        _ => {}
                    }
                }
            }
            ColumnContent::Empty => {}
        }
        for id in ids {
            column_of.insert(id, index);
        }
    }
    let origin = places
        .iter()
        .map(|(_, r)| r.min)
        .fold(eframe::egui::pos2(f32::MAX, f32::MAX), |a, b| a.min(b));
    for (tab, rect) in places {
        // The C++ panel's height: the cell less its tab bar and margins.
        let over = match &tab {
            Tab::Panel(id) => chrome.over(id),
            _ => 0.0,
        };
        let id = match tab {
            Tab::Panel(id) => id,
            Tab::Rundown => "<rundown>".into(),
            Tab::SimpleMode => "<simple-mode>".into(),
            _ => continue,
        };
        let Some(column) = column_of.get(&id) else {
            continue;
        };
        let _ = writeln!(
            text,
            "panel {id} {column} {} {} {} {}",
            (rect.min.x - origin.x).round() as i32,
            (rect.min.y - origin.y).round() as i32,
            rect.width().round() as i32,
            (rect.height() - over).round() as i32
        );
    }
    std::fs::write(&out, text).expect("the dump written");
}

fn panels_in(items: &[ColumnItem], ids: &mut Vec<String>) {
    for item in items {
        if let ColumnItem::Panel(slot) = item {
            ids.push(slot.id.clone());
        }
    }
}
