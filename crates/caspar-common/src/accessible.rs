//! Accessible names for egui widgets (item 120).
//!
//! Qt reads a widget's `toolTip` to a screen reader as its description, and
//! the label a form layout puts beside a field as the field's name. egui 0.38
//! does the first for `on_hover_text` (and uses the tip as the name of a
//! widget with none), but a glyph button ("⏵", "×") counts as named by its
//! glyph, and nothing names a field after the label beside it.
//!
//! - [`Accessible::tip`]: a Qt tooltip ([`crate::tool_tip`]) that also replaces a glyph name.
//! - [`Accessible::named`]: Qt's `accessibleName`.
//! - [`name_from_neighbours`]: names fields after the label left of them,
//!   once per frame (the window calls it).
//! - [`audit`]: the controls in a frame's tree with no name; the panel tests
//!   fail on any.

use egui::accesskit::{Node, NodeId, Role, TreeUpdate};
use egui::Response;
use std::collections::HashMap;

/// Accessibility for a widget's [`Response`].
pub trait Accessible: Sized {
    /// The tooltip, shown on hover as Qt does ([`crate::tool_tip`]), and read by a
    /// screen reader: as the description, and as the name when the widget has
    /// none, or only a glyph (Qt's toolTip fallback).
    fn tip(self, text: &str) -> Self;

    /// The accessible name, when the widget shows nothing that names it
    /// (Qt's `accessibleName`). Replaces any name it gave itself.
    fn named(self, name: &str) -> Self;

    /// The accessible name only if the widget has none yet.
    fn name_if_unnamed(self, name: &str) -> Self;
}

impl Accessible for Response {
    fn tip(self, text: &str) -> Self {
        let response = self.name_if_unnamed(text);
        response.ctx.accesskit_node_builder(response.id, |node| {
            node.set_description(text.to_owned());
        });
        crate::tool_tip::QtToolTip::qt_tooltip(response, text.to_owned())
    }

    fn named(self, name: &str) -> Self {
        self.accessible_name(name.to_owned())
    }

    fn name_if_unnamed(self, name: &str) -> Self {
        if name.is_empty() {
            return self;
        }
        self.ctx.accesskit_node_builder(self.id, |node| {
            let unnamed = node.label().is_none_or(|l| !speaks(l)) && node.labelled_by().is_empty();
            if unnamed {
                node.set_label(name.to_owned());
            }
        });
        self
    }
}

/// Whether a name says something when read out: it has a letter or a digit.
/// A glyph button's own text ("⏵", "✕", "…") does not, so a tip replaces it.
pub fn speaks(name: &str) -> bool {
    name.chars().any(char::is_alphanumeric)
}

/// Names each unnamed control after the label drawn just left of it on the
/// same row, as Qt names a form field after its buddy label (`QFormLayout`,
/// `QLabel::setBuddy`). Call once per frame, after everything is drawn.
///
/// Only a label with nothing operable between it and the control counts, so
/// the second of two buttons after one label stays unnamed (and the audit
/// says so) rather than borrowing the first one's name.
pub fn name_from_neighbours(ctx: &egui::Context) {
    let pairs: Vec<(egui::Id, egui::Id)> = ctx.viewport(|v| {
        let pass = &v.this_pass;
        let Some(state) = pass.accesskit_state.as_ref() else {
            return Vec::new();
        };
        let nodes = &state.nodes;
        let mut pairs = Vec::new();
        for layer in pass.widgets.layer_ids() {
            let widgets: Vec<_> = pass.widgets.get_layer(layer).collect();
            let role = |id: egui::Id| nodes.get(&id).map(Node::role);
            for w in &widgets {
                let Some(node) = nodes.get(&w.id) else {
                    continue;
                };
                if !NAMED_ROLES.contains(&node.role())
                    || node.label().is_some_and(speaks)
                    || !node.labelled_by().is_empty()
                {
                    continue;
                }
                let row = w.rect.y_range().expand(2.0);
                let mut best: Option<&egui::WidgetRect> = None;
                for v in &widgets {
                    if v.id == w.id
                        || v.rect.right() > w.rect.left() + 0.5
                        || !row.contains(v.rect.center().y)
                    {
                        continue;
                    }
                    let label = role(v.id) == Some(Role::Label);
                    let operable = role(v.id).is_some_and(|r| NAMED_ROLES.contains(&r));
                    if !(label || operable) {
                        continue;
                    }
                    if best.is_none_or(|b| v.rect.right() > b.rect.right()) {
                        best = Some(v);
                    }
                }
                let Some(best) = best else { continue };
                let names = nodes.get(&best.id).is_some_and(|n| {
                    n.role() == Role::Label && n.value().or(n.label()).is_some_and(speaks)
                });
                if names {
                    pairs.push((w.id, best.id));
                }
            }
        }
        pairs
    });
    for (control, label) in pairs {
        ctx.accesskit_node_builder(control, |node| {
            node.clear_label();
            node.push_labelled_by(label.accesskit_id());
        });
    }
}

/// Roles a user operates, so a screen reader must be able to name them.
pub const NAMED_ROLES: &[Role] = &[
    Role::Button,
    Role::CheckBox,
    Role::RadioButton,
    Role::Switch,
    Role::TextInput,
    Role::MultilineTextInput,
    Role::SearchInput,
    Role::ComboBox,
    Role::EditableComboBox,
    Role::Slider,
    Role::SpinButton,
    Role::ColorWell,
    Role::Link,
    Role::Tab,
    Role::MenuItem,
    Role::MenuItemCheckBox,
    Role::MenuItemRadio,
];

/// A control a screen reader announces with no name, or only a glyph.
#[derive(Debug, Clone, PartialEq)]
pub struct Unnamed {
    /// What it is (button, text field...).
    pub role: Role,
    /// The glyph it is announced by, if any.
    pub label: Option<String>,
    /// Its ancestors' names, outermost first, to find it.
    pub path: Vec<String>,
    /// Where it is drawn, `[x0, y0, x1, y1]`.
    pub bounds: Option<[f64; 4]>,
}

/// Whether `node` has a name a screen reader can read out.
pub fn is_named(node: &Node, nodes: &HashMap<NodeId, &Node>) -> bool {
    if node.label().is_some_and(speaks) {
        return true;
    }
    // labelled_by: the name is the other node's text.
    node.labelled_by().iter().any(|id| {
        nodes
            .get(id)
            .is_some_and(|n| n.label().or(n.value()).is_some_and(speaks))
    })
}

/// The controls in one frame's tree that have no name.
pub fn audit(update: &TreeUpdate) -> Vec<Unnamed> {
    let nodes: HashMap<NodeId, &Node> = update.nodes.iter().map(|(id, n)| (*id, n)).collect();
    let mut parent: HashMap<NodeId, NodeId> = HashMap::new();
    for (id, node) in &update.nodes {
        for child in node.children() {
            parent.insert(*child, *id);
        }
    }
    let mut found = Vec::new();
    for (id, node) in &update.nodes {
        // A focusable widget that never said what it is: a screen reader
        // lands on it and reads nothing.
        let anonymous =
            node.role() == Role::Unknown && node.supports_action(egui::accesskit::Action::Focus);
        if !(anonymous || NAMED_ROLES.contains(&node.role())) || is_named(node, &nodes) {
            continue;
        }
        let mut path = Vec::new();
        let mut at = *id;
        while let Some(up) = parent.get(&at) {
            if let Some(name) = nodes.get(up).and_then(|n| n.label()) {
                path.push(name.to_owned());
            }
            at = *up;
        }
        path.reverse();
        found.push(Unnamed {
            role: node.role(),
            label: node.label().map(str::to_owned),
            path,
            bounds: node.bounds().map(|r| [r.x0, r.y0, r.x1, r.y1]),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::{Node, NodeId};

    /// Runs one frame with AccessKit on and returns the node of the widget
    /// `add` returns.
    fn node_of(mut add: impl FnMut(&mut egui::Ui) -> Response) -> Node {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut id = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            id = Some(add(ui).id);
        });
        output.textures_delta.clear();
        let id: NodeId = id.unwrap().accesskit_id();
        let update = output.platform_output.accesskit_update.unwrap();
        update
            .nodes
            .into_iter()
            .find(|(n, _)| *n == id)
            .map(|(_, node)| node)
            .expect("the widget is in the tree")
    }

    #[test]
    fn tip_names_an_icon_button_and_describes_it() {
        // A glyph is no name: the tip replaces it.
        let node = node_of(|ui| ui.button("⏵").tip("Play"));
        assert_eq!(node.label(), Some("Play"));
        assert_eq!(node.description(), Some("Play"));
        // Nor is nothing.
        let node = node_of(|ui| {
            ui.add(egui::Button::new("").sense(egui::Sense::click()))
                .tip("Play")
        });
        assert_eq!(node.label(), Some("Play"));
        assert_eq!(node.description(), Some("Play"));
    }

    #[test]
    fn tip_keeps_a_visible_name() {
        let node = node_of(|ui| ui.button("Clear").tip("Clear the output"));
        assert_eq!(node.label(), Some("Clear"));
        assert_eq!(node.description(), Some("Clear the output"));
    }

    #[test]
    fn named_replaces_the_name() {
        let node = node_of(|ui| ui.button("⚙").named("Settings"));
        assert_eq!(node.label(), Some("Settings"));
    }

    #[test]
    fn a_text_field_takes_its_tip_as_name() {
        let mut text = String::new();
        let node = node_of(|ui| {
            ui.add(crate::text_field::TextField::singleline(&mut text))
                .tip("Filter")
        });
        assert_eq!(node.label(), Some("Filter"));
    }
}
