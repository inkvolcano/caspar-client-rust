//! The panel registry and layout preset rules the dialogs use, from
//! `caspar-common` (`PanelRegistry.h`, `PanelPlacement.h`, `LayoutPreset.h`).
//!
//! They sit behind [`PanelCatalog`] and [`LayoutRules`] so the dialogs take
//! them the same way as the database and the services; these are the only
//! implementations.

use std::collections::BTreeMap;

use caspar_common::{layout_preset, panel_placement, panel_registry};

use crate::host::{LayoutRules, PanelCatalog, PanelEntry};

/// `PanelRegistry` and `PanelPlacement`.
#[derive(Clone, Copy, Debug, Default)]
pub struct CommonPanels;

impl PanelCatalog for CommonPanels {
    fn all(&self) -> Vec<PanelEntry> {
        panel_registry::all()
            .iter()
            .map(|p| PanelEntry {
                id: p.id.to_string(),
                display_name: p.display_name.to_string(),
                default_size_mode: p.default_size_mode.to_string(),
                legacy: p.legacy,
            })
            .collect()
    }
    fn offered_ids(&self, include_legacy: bool) -> Vec<String> {
        panel_registry::offered_ids(include_legacy)
            .into_iter()
            .map(str::to_string)
            .collect()
    }
    fn display_name(&self, id: &str) -> String {
        panel_registry::display_name(id)
    }
    fn default_size_mode(&self, id: &str) -> String {
        panel_registry::default_size_mode(id).to_string()
    }
    fn column_keys(&self, simple_mode: bool) -> Vec<String> {
        panel_placement::column_keys(simple_mode).to_vec()
    }
    fn is_placed(&self, panel_id: &str, column_contents: &[String]) -> bool {
        panel_placement::is_placed(panel_id, column_contents)
    }
}

/// `LayoutPreset`: which keys a preset holds, and its JSON.
#[derive(Clone, Copy, Debug, Default)]
pub struct CommonLayoutRules;

impl LayoutRules for CommonLayoutRules {
    fn keys_for(&self, scope: &str) -> Vec<String> {
        layout_preset::keys_for(scope)
    }
    fn serialise(&self, values: &BTreeMap<String, String>) -> String {
        layout_preset::serialise(values)
    }
    fn deserialise(&self, json: &str, scope: &str) -> BTreeMap<String, String> {
        layout_preset::deserialise(json, scope)
    }
    fn sanitise_name(&self, name: &str) -> String {
        layout_preset::sanitise_name(name)
    }
    fn same_name(&self, left: &str, right: &str) -> bool {
        layout_preset::same_name(left, right)
    }
}

// ── The server's casparcg.config ─────────────────────────────

use caspar_common::server_config_schema as schema;
use caspar_common::server_config_xml::{self as xml, NodePtr};

use crate::server_config::{Document, Field, FieldType, Page, Problem, ServerConfigApi, Version};

/// A node of a parsed casparcg.config, compared by identity as the original
/// compares its `shared_ptr`s.
#[derive(Clone)]
pub struct ConfigNode(pub NodePtr);

impl PartialEq for ConfigNode {
    fn eq(&self, other: &Self) -> bool {
        std::rc::Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for ConfigNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let node = self.0.borrow();
        write!(f, "<{}>", if node.comment { "!--" } else { &node.name })
    }
}

fn wrap(nodes: Vec<NodePtr>) -> Vec<ConfigNode> {
    nodes.into_iter().map(ConfigNode).collect()
}

fn unwrap(nodes: &[ConfigNode]) -> Vec<NodePtr> {
    nodes.iter().map(|n| n.0.clone()).collect()
}

fn to_xml(document: &Document<ConfigNode>) -> xml::Document {
    xml::Document {
        ok: document.ok,
        error: document.error.clone(),
        error_line: usize::try_from(document.error_line).unwrap_or(0),
        before: unwrap(&document.before),
        root: document.root.as_ref().map(|r| r.0.clone()),
        after: unwrap(&document.after),
    }
}

fn field_type(ty: schema::Type) -> FieldType {
    use schema::Type as T;
    match ty {
        T::Bool => FieldType::Bool,
        T::Int => FieldType::Int,
        T::Float => FieldType::Float,
        T::Text => FieldType::Text,
        T::Path => FieldType::Path,
        T::Enum => FieldType::Enum,
        T::VideoMode => FieldType::VideoMode,
        T::Host => FieldType::Host,
        T::IPv4 => FieldType::IPv4,
        T::Port => FieldType::Port,
        T::Timespan => FieldType::Timespan,
        T::Presence => FieldType::Presence,
    }
}

/// `ServerConfigXml` and `ServerConfigSchema` from caspar-common.
#[derive(Clone, Copy, Debug, Default)]
pub struct CommonServerConfig;

impl ServerConfigApi for CommonServerConfig {
    type Node = ConfigNode;

    fn parse(&self, text: &str) -> Document<ConfigNode> {
        let parsed = xml::parse(text);
        Document {
            ok: parsed.ok,
            error: parsed.error,
            error_line: i32::try_from(parsed.error_line).unwrap_or(i32::MAX),
            root: parsed.root.map(ConfigNode),
            before: wrap(parsed.before),
            after: wrap(parsed.after),
        }
    }
    fn write(&self, document: &Document<ConfigNode>) -> String {
        xml::write(&to_xml(document))
    }
    fn name(&self, node: &ConfigNode) -> String {
        node.0.borrow().name.clone()
    }
    fn parent(&self, node: &ConfigNode) -> Option<ConfigNode> {
        node.0.borrow().parent.upgrade().map(ConfigNode)
    }
    fn find(&self, node: &ConfigNode, path: &str) -> Option<ConfigNode> {
        xml::find(Some(&node.0), path).map(ConfigNode)
    }
    fn child(&self, node: &ConfigNode, name: &str) -> Option<ConfigNode> {
        xml::child(Some(&node.0), name).map(ConfigNode)
    }
    fn elements(&self, node: Option<&ConfigNode>) -> Vec<ConfigNode> {
        wrap(xml::elements(node.map(|n| &n.0), ""))
    }
    fn ensure(&self, node: &ConfigNode, path: &str) -> ConfigNode {
        ConfigNode(xml::ensure(&node.0, path))
    }
    fn remove(&self, node: &ConfigNode) {
        xml::remove(&node.0)
    }
    fn move_node(&self, node: &ConfigNode, delta: i32) -> bool {
        xml::move_element(&node.0, delta)
    }
    fn append_child(&self, parent: &ConfigNode, child: &ConfigNode) {
        xml::append_child(&parent.0, &child.0)
    }
    fn value(&self, owner: &ConfigNode, path: &str) -> (String, bool) {
        match xml::lookup(Some(&owner.0), path) {
            Some(text) => (text, true),
            None => (String::new(), false),
        }
    }
    fn set_value(&self, owner: &ConfigNode, path: &str, text: &str, keep_groups: bool) {
        xml::set_value(&owner.0, path, text, keep_groups)
    }

    fn pages(&self) -> Vec<Page> {
        schema::pages()
            .into_iter()
            .map(|p| Page {
                kind: p.kind.to_string(),
                title: p.title.to_string(),
            })
            .collect()
    }
    fn fields_for(&self, kind: &str) -> Vec<Field> {
        schema::fields_for(kind)
            .into_iter()
            .map(|f| Field {
                path: f.path,
                kind: field_type(f.ty),
                default_text: f.default_text.to_string(),
                values: f.values.iter().map(|v| v.to_string()).collect(),
                since: Version::from_common(f.since),
                label: f.label.to_string(),
                help: f.help.to_string(),
                required: f.required,
                keep_groups: f.keep_groups,
                case_sensitive: f.case_sensitive,
                section: f.section.to_string(),
            })
            .collect()
    }
    fn consumer_kinds(&self) -> Vec<String> {
        schema::consumer_kinds()
            .iter()
            .map(|k| k.to_string())
            .collect()
    }
    fn consumer_label(&self, kind: &str) -> String {
        schema::consumer_label(kind).to_string()
    }
    fn consumer_field_kind(&self, element: &str) -> String {
        schema::consumer_field_kind(element).to_string()
    }
    fn video_modes(&self) -> Vec<String> {
        schema::video_modes()
            .iter()
            .map(|m| m.to_string())
            .collect()
    }
    fn custom_modes(&self, root: &ConfigNode) -> Vec<String> {
        schema::custom_modes(Some(&root.0))
    }
    fn item_title(&self, item: &ConfigNode, kind: &str, number: i32) -> String {
        schema::item_title(&item.0, kind, number)
    }
    fn new_item(&self, kind: &str, root: &ConfigNode, context: Option<&ConfigNode>) -> ConfigNode {
        ConfigNode(schema::new_item(kind, Some(&root.0), context.map(|c| &c.0)))
    }
    fn starter_config(&self) -> String {
        schema::starter_config().to_string()
    }
    fn check(
        &self,
        document: &Document<ConfigNode>,
        version: Version,
        windows: bool,
    ) -> Vec<Problem> {
        schema::check(&to_xml(document), version.to_common(), windows)
            .into_iter()
            .map(|p| Problem {
                stops_server: p.stops_server,
                where_: p.where_,
                text: p.text,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starter_config_round_trips_through_caspar_common() {
        let api = CommonServerConfig;
        let text = api.starter_config();
        let document = api.parse(&text);
        assert!(document.ok, "{}", document.error);
        assert_eq!(api.write(&document), xml::write(&xml::parse(&text)));
        assert!(
            api.check(&document, Version::Master, false)
                .iter()
                .all(|p| !p.stops_server),
            "the starter file starts a server"
        );
    }

    #[test]
    fn nodes_are_edited_in_place() {
        let api = CommonServerConfig;
        let document = api.parse(
            "<!-- head -->\n<configuration><paths><media-path>media/</media-path></paths></configuration>\n<!-- tail -->",
        );
        let root = document.root.clone().unwrap();
        assert_eq!(api.name(&root), "configuration");
        assert_eq!(
            api.value(&root, "paths/media-path"),
            ("media/".to_string(), true)
        );
        assert_eq!(api.value(&root, "paths/log-path"), (String::new(), false));
        api.set_value(&root, "paths/media-path", "clips/", false);
        let paths = api.child(&root, "paths").unwrap();
        assert_eq!(api.parent(&paths), Some(root.clone()));
        assert_eq!(api.elements(Some(&paths)).len(), 1);
        let written = api.write(&document);
        assert!(written.contains("clips/"), "{written}");
        assert!(
            written.contains("head") && written.contains("tail"),
            "{written}"
        );
    }

    // difference: panel-settings/saved-layouts-written-layoutpreset-s-json
    #[test]
    fn the_registry_and_preset_rules_are_caspar_commons() {
        assert_eq!(
            CommonPanels.offered_ids(true).len(),
            panel_registry::all().len()
        );
        assert_eq!(
            CommonPanels.column_keys(true),
            panel_placement::column_keys(true).to_vec()
        );
        let keys = CommonLayoutRules.keys_for("simple");
        assert!(keys.contains(&"SimpleModeShowPreview".to_string()));
    }
}
