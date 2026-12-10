//! The Size Mode / Anchor / Move / Span entries at the top of every side
//! panel's ≡ menu (`PanelHelper::addMoveActions`). The panel crates draw them
//! with [`caspar_common::panel_layout_menu::ui::entries`]; the window hands
//! them the layout rows before the panels run ([`LayoutMenuRows::provide`])
//! and writes what was chosen afterwards ([`apply_requests`]), followed by a
//! layout rebuild as `EventManager::fireRebuildLayout` does.

use std::collections::BTreeMap;
use std::sync::Arc;

use caspar_common::panel_layout_menu::{self, ui::Rows};
use eframe::egui;

use crate::config::Config;

/// The name prefixes of every row [`panel_layout_menu::reads_row`] accepts.
const PREFIXES: [&str; 5] = [
    "LayoutColumnOrder",
    "LayoutPanel",
    "PanelSizeMode_",
    "PanelAnchor_",
    "PanelSpan",
];

/// The rows handed to the menus, rebuilt only when one of them changed, so
/// a frame with no change allocates nothing.
#[derive(Default)]
pub struct LayoutMenuRows {
    rows: Rows,
}

impl LayoutMenuRows {
    fn current(config: &Config) -> impl Iterator<Item = (&str, &str)> {
        PREFIXES
            .into_iter()
            .flat_map(|prefix| config.with_prefix(prefix))
            .filter(|(name, _)| panel_layout_menu::reads_row(name))
    }

    /// The rows as `config` has them now.
    pub fn rows(&mut self, config: &Config) -> Rows {
        let same = Self::current(config).count() == self.rows.len()
            && Self::current(config)
                .all(|(name, value)| self.rows.get(name).is_some_and(|v| v == value));
        if !same {
            let fresh: BTreeMap<String, String> = Self::current(config)
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect();
            self.rows = Arc::new(fresh);
        }
        Arc::clone(&self.rows)
    }

    /// Before the panels run: this frame's rows for their menus.
    pub fn provide(&mut self, ctx: &egui::Context, config: &Config) {
        panel_layout_menu::ui::provide(ctx, self.rows(config));
    }
}

/// After the panels ran: the rows the chosen entries write, in order, each
/// applied to `config` before the next entry reads it. True when the layout
/// has to be rebuilt.
pub fn apply_requests(
    ctx: &egui::Context,
    config: &mut Config,
    writes: &mut Vec<(String, String)>,
) -> bool {
    let mut rebuild = false;
    for (panel, action) in panel_layout_menu::ui::take_requests(ctx) {
        let get = |name: &str| config.get(name).to_string();
        let Some(rows) = panel_layout_menu::writes(&get, &panel, action) else {
            continue;
        };
        for (name, value) in rows {
            config.set(name.clone(), value.clone());
            writes.push((name, value));
        }
        rebuild = true;
    }
    rebuild
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_common::panel_layout_menu::Action;

    #[test]
    fn only_the_layout_rows_are_handed_over() {
        let mut config = Config::new();
        config.set("LayoutColumnOrder", "panel1,mainwindow,panel2");
        config.set("LayoutPanel1", "Library");
        config.set("PanelSpan_Library", "1");
        config.set("PanelSpanDir_Library", "left");
        config.set("PanelSizeMode_Clock", "expanding");
        config.set("PanelAnchor_Clock", "down");
        config.set("PanelCollapsed_Clock", "true");
        config.set("SimpleLayoutPanel1", "Clock");
        config.set("FontSize", "12");
        let mut rows = LayoutMenuRows::default();
        let got = rows.rows(&config);
        let names: Vec<&str> = got.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "LayoutColumnOrder",
                "LayoutPanel1",
                "PanelAnchor_Clock",
                "PanelSizeMode_Clock",
                "PanelSpanDir_Library",
                "PanelSpan_Library",
            ]
        );
    }

    #[test]
    fn unchanged_rows_are_not_rebuilt() {
        let mut config = Config::new();
        config.set("LayoutPanel1", "Library");
        let mut rows = LayoutMenuRows::default();
        let first = rows.rows(&config);
        assert!(
            Arc::ptr_eq(&first, &rows.rows(&config)),
            "same rows, same snapshot"
        );
        config.set("LayoutPanel1", "Library,Clock");
        let second = rows.rows(&config);
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(second["LayoutPanel1"], "Library,Clock");
        config.set("FontSize", "14");
        assert!(
            Arc::ptr_eq(&second, &rows.rows(&config)),
            "other rows do not count"
        );
    }

    /// The menu in a panel, clicked through egui, ends up as configuration
    /// writes and a rebuild.
    #[test]
    fn a_chosen_entry_is_written_and_rebuilds_the_layout() {
        let ctx = egui::Context::default();
        let mut config = Config::new();
        config.set("LayoutColumnOrder", "panel1,panel3,mainwindow,panel2");
        config.set("LayoutPanel1", "Library");
        config.set("LayoutPanel3", "Inspector");
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("caspar_common::panel_layout_menu::requests"),
                vec![("Library".to_string(), Action::SpanRight)],
            )
        });
        let mut writes = Vec::new();
        assert!(apply_requests(&ctx, &mut config, &mut writes));
        assert_eq!(config.get("PanelSpan_Library"), "1");
        assert_eq!(config.get("PanelSpanDir_Library"), "right");
        assert_eq!(writes.len(), 2);
        assert!(
            !apply_requests(&ctx, &mut config, &mut writes),
            "taken once"
        );
    }
}
