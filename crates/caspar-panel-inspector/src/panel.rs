//! `InspectorWidget`: the Inspector panel. It holds every section in a fixed
//! order, shows the ones the selected item uses, and delivers events between
//! the sections and the rest of the client.

// Item 321: a new variant of an event or effect enum must be handled or
// named as ignored here, never fall into a `_` arm.
#![deny(clippy::wildcard_enum_match_arm)]

use crate::form::{specs, FormSection};
use crate::host::{InspectorEvent, InspectorHost, ItemKind, LibraryItem};
use crate::invoke::InvokeSection;
use crate::output::OutputSection;
use crate::section::{Ctx, Section, Selection};
use crate::sections::{
    GatewaySection, GroupSection, HttpSection, MetadataSection, NdiInputSection, SimpleModeSection,
};
use crate::template::TemplateSection;
use crate::undo::{take_probed, FieldEvent};
use caspar_common::qt_chrome::QtScrollArea as _;

/// The colour of a section header in the Flat theme: rgb(45, 45, 45).
pub const HEADER_FILL: egui::Color32 = egui::Color32::from_rgb(45, 45, 45);

/// The colours the theme's stylesheet gives the Inspector's tree
/// (`#treeWidgetInspector` in each theme's Extended.css). The default is the
/// Flat theme's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InspectorColors {
    /// Behind the sections: `background-color`.
    pub background: egui::Color32,
    /// Field labels: `#treeWidgetInspector QLabel` `color`.
    pub label: egui::Color32,
    /// A plain QWidget's fill: `QWidget` `background-color`.
    pub widget: egui::Color32,
    /// A section header's bar: `QTreeView::item:has-children`
    /// `background-color`. The style sheet's brush wins over the rgb(45, 45,
    /// 45) the .ui file and the code give each header item.
    pub header_fill: egui::Color32,
    /// The title of a header the .ui file declares (Metadata, Output, Video
    /// ...): its foreground brush is `NoBrush`, so the tree's `color`.
    pub header_text: egui::Color32,
    /// The title of a header the C++ colours white (see
    /// [`header_title_white`]), unless white cannot be read on the bar (see
    /// [`InspectorColors::lifted_header_text`]).
    pub lifted_header_text: egui::Color32,
    /// Windows high contrast is on: placeholders keep the palette's
    /// full-contrast weak text instead of Qt's half-alpha text colour.
    pub high_contrast: bool,
}

impl InspectorColors {
    /// The title colour the white-titled headers get on `fill`: white as in
    /// the C++, but on a light bar (Light's white) the tree's text colour,
    /// since white on white cannot be read (see DIFFERENCES.md).
    pub fn lifted_header_text(fill: egui::Color32, text: egui::Color32) -> egui::Color32 {
        let luma =
            0.299 * f32::from(fill.r()) + 0.587 * f32::from(fill.g()) + 0.114 * f32::from(fill.b());
        if luma > 160.0 {
            text
        } else {
            egui::Color32::WHITE
        }
    }
}

impl Default for InspectorColors {
    fn default() -> Self {
        InspectorColors {
            background: egui::Color32::from_rgb(35, 35, 35),
            label: egui::Color32::from_rgb(190, 190, 190),
            widget: egui::Color32::from_rgb(45, 45, 45),
            header_fill: HEADER_FILL,
            header_text: egui::Color32::from_rgb(190, 190, 190),
            lifted_header_text: egui::Color32::WHITE,
            high_contrast: false,
        }
    }
}

/// The space a section's page leaves above its first row and below its last,
/// as its widget's layout does in the C++ (measured from the widgets'
/// geometry): the .ui grids have 9 above and 20 below.
pub fn section_margins(id: SectionId) -> (f32, f32) {
    // Not a `match` with a `_` arm (item 321): every other section has the
    // .ui grids' margins.
    const MEASURED: [(SectionId, (f32, f32)); 5] = [
        (SectionId::SimpleMode, (6.0, 6.0)),
        (SectionId::EmbeddedTransform, (0.0, 8.0)),
        (SectionId::Kind(ItemKind::FileRecorder), (9.0, 9.0)),
        (SectionId::Kind(ItemKind::Gateway), (4.0, 4.0)),
        (SectionId::Kind(ItemKind::Shell), (10.0, 10.0)),
    ];
    MEASURED
        .iter()
        .find(|(s, _)| *s == id)
        .map_or((9.0, 20.0), |(_, m)| *m)
}

/// Whether the C++ gives this section's header title a white foreground:
/// the five headers `InspectorWidget.cpp` adds in code (`setForeground`) and
/// the 17 `InspectorWidget.ui` items whose foreground brush is a white
/// `SolidPattern`. The other .ui headers (Metadata, Output, Video...) have a
/// `NoBrush` foreground, so their titles take the tree's `color`.
pub fn header_title_white(id: SectionId) -> bool {
    match id {
        SectionId::SimpleMode | SectionId::TemplateSettings | SectionId::EmbeddedTransform => true,
        SectionId::Metadata | SectionId::Output | SectionId::Invoke | SectionId::Template => false,
        SectionId::Kind(kind) => matches!(
            kind,
            ItemKind::Shell
                | ItemKind::NdiInput
                | ItemKind::Print
                | ItemKind::ClearOutput
                | ItemKind::Group
                | ItemKind::SolidColor
                | ItemKind::OscOutput
                | ItemKind::Playout
                | ItemKind::FadeToBlack
                | ItemKind::Perspective
                | ItemKind::Rotation
                | ItemKind::Anchor
                | ItemKind::Crop
                | ItemKind::HttpGet
                | ItemKind::HttpPost
                | ItemKind::Html
                | ItemKind::RouteChannel
                | ItemKind::RouteVideolayer
                | ItemKind::Gateway
        ),
    }
}

/// A section's header row, as the tree's top-level item draws it: a flat
/// bar the width of the panel, its title on the left.
fn section_header(
    ui: &mut egui::Ui,
    title: &str,
    summary: Option<&str>,
    fill: egui::Color32,
    text: egui::Color32,
) -> egui::Response {
    let size = egui::vec2(ui.available_width(), HEADER_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, true, title);
        info.current_text_value = summary.map(str::to_string);
        info
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, fill);
        painter.text(
            rect.left_center() + egui::vec2(4.0, 0.0),
            egui::Align2::LEFT_CENTER,
            title,
            egui::TextStyle::Body.resolve(ui.style()),
            text,
        );
        if let Some(summary) = summary {
            painter.text(
                rect.right_center() - egui::vec2(6.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                summary,
                egui::TextStyle::Body.resolve(ui.style()),
                text,
            );
        }
    }
    response
}

/// The height of a section's header row.
pub const HEADER_HEIGHT: f32 = 17.0;

/// The multi-select banner's text.
pub fn multi_select_banner(count: usize) -> String {
    format!(
        "{count} items selected. A change here is made to all of them - transitions, clip and template settings to those of the same kind."
    )
}

/// Where each section sits, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SectionId {
    /// Simple Mode.
    SimpleMode,
    /// Metadata.
    Metadata,
    /// Output.
    Output,
    /// Invoke.
    Invoke,
    /// Template.
    Template,
    /// Template settings.
    TemplateSettings,
    /// A section that belongs to one kind of item.
    Kind(ItemKind),
    /// Embedded transform.
    EmbeddedTransform,
}

/// The kind sections between Template Settings and Embedded Transform, in the
/// order the C++ declares them (4 to 40), with their headers. Shell Command
/// and NDI Input follow Embedded Transform.
pub const KIND_SECTIONS: [(ItemKind, &str); 37] = [
    (ItemKind::Movie, "Video"),
    (ItemKind::BlendMode, "Blend Mode"),
    (ItemKind::Brightness, "Brightness"),
    (ItemKind::Contrast, "Contrast"),
    (ItemKind::Clip, "Clipping"),
    (ItemKind::Fill, "Transform"),
    (ItemKind::Grid, "Grid"),
    (ItemKind::Levels, "Levels"),
    (ItemKind::Opacity, "Opacity"),
    (ItemKind::Saturation, "Saturation"),
    (ItemKind::Volume, "Volume"),
    (ItemKind::DeckLinkInput, "DeckLink Input"),
    (ItemKind::GpiOutput, "GPI Output"),
    (ItemKind::ImageScroller, "Image Scroller"),
    (ItemKind::FileRecorder, "File Recorder"),
    (ItemKind::Keyer, "Mask"),
    (ItemKind::Print, "Channel Snapshot"),
    (ItemKind::ClearOutput, "Clear Output"),
    (ItemKind::Group, "Group"),
    (ItemKind::SolidColor, "Solid Color"),
    (ItemKind::Audio, "Audio"),
    (ItemKind::Still, "Image"),
    (ItemKind::Custom, "Custom Command"),
    (ItemKind::Chroma, "Chroma Key"),
    (ItemKind::OscOutput, "OSC Output"),
    (ItemKind::Playout, "Playout Command"),
    (ItemKind::FadeToBlack, "Fade Out"),
    (ItemKind::Perspective, "Free Transform"),
    (ItemKind::Rotation, "Rotation"),
    (ItemKind::Anchor, "Anchor Point"),
    (ItemKind::Crop, "Crop"),
    (ItemKind::HttpGet, "HTTP GET Request"),
    (ItemKind::HttpPost, "HTTP POST Request"),
    (ItemKind::Html, "HTML Page"),
    (ItemKind::RouteChannel, "Route Channel"),
    (ItemKind::RouteVideolayer, "Route Video Layer"),
    (ItemKind::Gateway, "Gateway"),
];

/// The headers in display order, as the panel builds them.
pub fn section_order() -> Vec<(SectionId, &'static str)> {
    let mut order = vec![
        (SectionId::SimpleMode, "Simple Mode"),
        (SectionId::Metadata, "Metadata"),
        (SectionId::Output, "Output"),
        (SectionId::Invoke, "Invoke"),
        (SectionId::Template, "Template"),
        (SectionId::TemplateSettings, "Template Settings"),
    ];
    order.extend(
        KIND_SECTIONS
            .iter()
            .map(|(kind, title)| (SectionId::Kind(*kind), *title)),
    );
    order.push((SectionId::EmbeddedTransform, "Embedded Transform"));
    order.push((SectionId::Kind(ItemKind::Shell), "Shell Command"));
    order.push((SectionId::Kind(ItemKind::NdiInput), "NDI Input"));
    order
}

/// `setDefaultVisibleWidgets` then `rundownItemSelected`: the sections shown
/// for a selection. `None` for a selection without an item.
#[allow(
    clippy::wildcard_enum_match_arm,
    reason = "item kinds, not events: kinds without a section of their own show none"
)]
pub fn visible_sections(kind: Option<ItemKind>) -> Vec<SectionId> {
    let mut shown = vec![
        SectionId::SimpleMode,
        SectionId::Metadata,
        SectionId::Output,
    ];
    let Some(kind) = kind else {
        return shown;
    };
    if crate::transform_section::has_transform(kind) {
        shown.push(SectionId::EmbeddedTransform);
    }
    match kind {
        ItemKind::Template => shown.extend([
            SectionId::Invoke,
            SectionId::Template,
            SectionId::TemplateSettings,
        ]),
        // A commit has only Output, which always shows.
        ItemKind::Commit => {}
        kind if section_order()
            .iter()
            .any(|(id, _)| *id == SectionId::Kind(kind)) =>
        {
            shown.push(SectionId::Kind(kind))
        }
        _ => {}
    }
    shown
}

/// `setDefaultVisibleWidgets` alone: a library selection or an empty rundown.
pub fn default_sections() -> Vec<SectionId> {
    vec![SectionId::Metadata, SectionId::Output]
}

enum Slot {
    Boxed(Box<dyn Section>),
    Template,
    TemplateSettings,
    Invoke,
    Http(Box<HttpSection>),
}

struct Entry {
    id: SectionId,
    title: &'static str,
    slot: Slot,
    expanded: bool,
    hidden: bool,
}

/// The Inspector panel.
pub struct InspectorPanel {
    entries: Vec<Entry>,
    template: TemplateSection,
    invoke: InvokeSection,
    selection: Option<Selection>,
    repository: bool,
    collapsed: bool,
    out: Vec<InspectorEvent>,
    probed: Vec<FieldEvent>,
    colors: InspectorColors,
}

impl Default for InspectorPanel {
    fn default() -> Self {
        Self::new()
    }
}

/// How many rounds of section-to-section events one call delivers before it
/// gives up: a guard against two sections answering each other forever.
const MAX_EVENT_ROUNDS: usize = 16;

impl InspectorPanel {
    /// A panel with nothing selected.
    #[allow(
        clippy::wildcard_enum_match_arm,
        reason = "item kinds, not events: every other kind gets the form section"
    )]
    pub fn new() -> Self {
        let clock = std::time::Instant::now();
        let mut forms: Vec<Option<FormSection>> = Vec::new();
        let mut form_kinds = Vec::new();
        for spec in specs() {
            form_kinds.push(spec.kind);
            forms.push(Some(FormSection::new(spec)));
        }
        let mut take_form = |kind: ItemKind| -> Option<Box<dyn Section>> {
            let index = form_kinds.iter().position(|k| *k == kind)?;
            forms[index].take().map(|f| Box::new(f) as Box<dyn Section>)
        };
        let entries = section_order()
            .into_iter()
            .map(|(id, title)| {
                let slot = match id {
                    SectionId::SimpleMode => Slot::Boxed(Box::new(SimpleModeSection::default())),
                    SectionId::Metadata => Slot::Boxed(Box::new(MetadataSection::default())),
                    SectionId::Output => Slot::Boxed(Box::new(OutputSection::new())),
                    SectionId::Invoke => Slot::Invoke,
                    SectionId::Template => Slot::Template,
                    SectionId::TemplateSettings => Slot::TemplateSettings,
                    SectionId::EmbeddedTransform => Slot::Boxed(Box::new(
                        crate::transform_section::TransformSection::default(),
                    )),
                    SectionId::Kind(kind @ (ItemKind::HttpGet | ItemKind::HttpPost)) => {
                        Slot::Http(Box::new(HttpSection::new(kind)))
                    }
                    SectionId::Kind(kind) => Slot::Boxed(match kind {
                        ItemKind::Gateway => Box::new(GatewaySection::default()),
                        ItemKind::Group => Box::new(GroupSection::default()),
                        ItemKind::NdiInput => Box::new(NdiInputSection::default()),
                        kind => {
                            take_form(kind).unwrap_or_else(|| panic!("no section for {kind:?}"))
                        }
                    }),
                };
                // Embedded Transform, Simple Mode and Template Settings start collapsed.
                let expanded = !matches!(
                    id,
                    SectionId::EmbeddedTransform
                        | SectionId::SimpleMode
                        | SectionId::TemplateSettings
                );
                Entry {
                    id,
                    title,
                    slot,
                    expanded,
                    hidden: true,
                }
            })
            .collect();
        let mut panel = Self {
            entries,
            template: TemplateSection::new(),
            invoke: InvokeSection::new(),
            selection: None,
            repository: false,
            collapsed: false,
            out: Vec::new(),
            probed: Vec::new(),
            colors: InspectorColors::default(),
        };
        panel.show_only(&default_sections());
        // `InspectorWidget`'s constructor: only a slow build is written.
        let built = clock.elapsed().as_millis();
        if built >= 100 {
            log::debug!("Building the Inspector's sections took {built} ms");
        }
        panel
    }

    fn show_only(&mut self, shown: &[SectionId]) {
        for entry in &mut self.entries {
            entry.hidden = !shown.contains(&entry.id);
        }
    }

    /// The headers shown now, in order.
    pub fn visible(&self) -> Vec<&'static str> {
        self.entries
            .iter()
            .filter(|e| !e.hidden)
            .map(|e| e.title)
            .collect()
    }

    /// The theme's colours for the sections; the host sets them when the
    /// theme changes.
    pub fn set_colors(&mut self, colors: InspectorColors) {
        self.colors = colors;
    }

    /// Whether section `id` is expanded.
    pub fn is_expanded(&self, id: SectionId) -> bool {
        self.entries.iter().any(|e| e.id == id && e.expanded)
    }

    /// `toggleExpandItem`: a click on a header.
    pub fn toggle_section(&mut self, id: SectionId) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.expanded = !entry.expanded;
        }
    }

    /// The panel menu's Collapse/Expand. The shell sizes the panel's cell
    /// (`Panel::COMPACT_AUDIOLEVELS_HEIGHT` collapsed).
    pub fn toggle_collapsed(&mut self) {
        self.collapsed = !self.collapsed;
    }

    /// Whether the panel is collapsed.
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    /// The selection shown.
    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    /// The Template section.
    pub fn template(&self) -> &TemplateSection {
        &self.template
    }

    /// The Invoke section.
    pub fn invoke(&self) -> &InvokeSection {
        &self.invoke
    }

    /// The field events the sections reported in the last [`Self::ui`]: hand
    /// them to [`crate::undo::InspectorUndo::field_event`].
    pub fn take_field_events(&mut self) -> Vec<FieldEvent> {
        std::mem::take(&mut self.probed)
    }

    /// Runs `f` on every section, in the order the C++ connects them.
    fn each(
        &mut self,
        host: &mut dyn InspectorHost,
        mut f: impl FnMut(&mut dyn Section, &mut Ctx),
    ) {
        let Self {
            entries,
            template,
            invoke,
            selection,
            out,
            ..
        } = self;
        let mut cx = Ctx {
            host,
            selection: selection.as_ref(),
            out,
        };
        for entry in entries.iter_mut() {
            match &mut entry.slot {
                Slot::Boxed(section) => f(section.as_mut(), &mut cx),
                Slot::Template => f(template, &mut cx),
                Slot::Invoke => f(invoke, &mut cx),
                Slot::Http(http) => f(&mut **http, &mut cx),
                Slot::TemplateSettings => {}
            }
        }
    }

    /// Delivers what the sections fired: first to the sections themselves,
    /// then to the host.
    fn flush(&mut self, host: &mut dyn InspectorHost) {
        for _ in 0..MAX_EVENT_ROUNDS {
            let events = std::mem::take(&mut self.out);
            if events.is_empty() {
                return;
            }
            for event in events {
                match &event {
                    InspectorEvent::DeviceChanged(device) => {
                        let device = device.clone();
                        self.each(host, |s, cx| s.device_changed(cx, &device));
                    }
                    InspectorEvent::ChannelChanged(channel) => {
                        let channel = *channel;
                        self.each(host, |s, cx| s.channel_changed(cx, channel));
                    }
                    InspectorEvent::TargetChanged(target) => {
                        let target = target.clone();
                        self.each(host, |s, cx| s.target_changed(cx, &target));
                    }
                    InspectorEvent::LabelChanged(label) => {
                        let label = label.clone();
                        self.each(host, |s, cx| s.label_changed(cx, &label));
                    }
                    // The sections hear only the target edits; everything goes to the host
                    // below.
                    InspectorEvent::Preview
                    | InspectorEvent::VideolayerChanged(_)
                    | InspectorEvent::UnitSettingsChanged
                    | InspectorEvent::AutoPlayChanged(_)
                    | InspectorEvent::Statusbar(..)
                    | InspectorEvent::ExecutePlayout(_) => {}
                }
                host.emit(event);
            }
        }
        self.out.clear();
    }

    // ---- events from the rest of the client ----

    /// `rundownItemSelected`. Record the undo gesture in progress first
    /// ([`crate::undo::InspectorUndo::commit`]).
    pub fn rundown_item_selected(
        &mut self,
        host: &mut dyn InspectorHost,
        selection: Option<Selection>,
    ) {
        self.selection = selection;
        self.each(host, |s, cx| s.rundown_item_selected(cx));
        let kind = self.selection.as_ref().map(|s| s.kind);
        self.show_only(&visible_sections(kind));
        self.flush(host);
    }

    /// A Library item was selected.
    pub fn library_item_selected(&mut self, host: &mut dyn InspectorHost, library: &LibraryItem) {
        self.selection = None;
        self.each(host, |s, cx| s.library_item_selected(cx, library));
        self.show_only(&default_sections());
        self.flush(host);
    }

    /// The rundown has no items.
    pub fn empty_rundown(&mut self, host: &mut dyn InspectorHost) {
        self.selection = None;
        self.each(host, |s, cx| s.empty_rundown(cx));
        self.show_only(&default_sections());
        self.flush(host);
    }

    /// A repository rundown is read only: every section is disabled.
    pub fn repository_rundown(&mut self, host: &mut dyn InspectorHost, repository: bool) {
        self.repository = repository;
        self.each(host, |s, cx| s.repository_rundown(cx, repository));
        self.flush(host);
    }

    /// The selected item's server changed.
    pub fn device_changed(&mut self, host: &mut dyn InspectorHost, device: &str) {
        self.each(host, |s, cx| s.device_changed(cx, device));
        self.flush(host);
    }

    /// The selected item's channel changed.
    pub fn channel_changed(&mut self, host: &mut dyn InspectorHost, channel: i32) {
        self.each(host, |s, cx| s.channel_changed(cx, channel));
        self.flush(host);
    }

    /// The selected item's target changed.
    pub fn target_changed(&mut self, host: &mut dyn InspectorHost, target: &str) {
        self.each(host, |s, cx| s.target_changed(cx, target));
        self.flush(host);
    }

    /// The selected item's label changed.
    pub fn label_changed(&mut self, host: &mut dyn InspectorHost, label: &str) {
        self.each(host, |s, cx| s.label_changed(cx, label));
        self.flush(host);
    }

    /// Media or templates on a server changed.
    pub fn library_changed(&mut self, host: &mut dyn InspectorHost) {
        self.each(host, |s, cx| s.library_changed(cx));
        self.flush(host);
    }

    /// The OSC outputs changed.
    pub fn osc_output_changed(&mut self, host: &mut dyn InspectorHost) {
        self.each(host, |s, cx| s.osc_output_changed(cx));
        self.flush(host);
    }

    /// A trigger bank assignment changed.
    pub fn bank_assignment_changed(&mut self, host: &mut dyn InspectorHost) {
        self.each(host, |s, cx| s.bank_assignment_changed(cx));
        self.flush(host);
    }

    /// The Library filter changed.
    pub fn library_filter_changed(&mut self, host: &mut dyn InspectorHost, filter: &str) {
        self.each(host, |s, cx| s.library_filter_changed(cx, filter));
        self.flush(host);
    }

    /// `showAddTemplateDataDialog`, from the rundown's menu.
    pub fn show_add_template_data_dialog(&mut self) {
        self.template.show_add_dialog();
    }

    /// Names of Library stored data dropped on the template data table
    /// (`TemplateDataTreeBaseWidget::dropMimeData`), oldest first. Each is an
    /// `AddTemplateDataEvent(name, true)` for the host to hand back to
    /// [`Self::add_template_data`].
    pub fn take_template_data_drops(&mut self) -> Vec<String> {
        self.template.take_dropped()
    }

    /// `addTemplateData`: a value dropped on the template table.
    pub fn add_template_data(
        &mut self,
        host: &mut dyn InspectorHost,
        value: &str,
        stored_data: bool,
    ) {
        let Self {
            template,
            selection,
            out,
            ..
        } = self;
        let mut cx = Ctx {
            host,
            selection: selection.as_ref(),
            out,
        };
        template.add_template_data(&mut cx, value, stored_data);
        self.flush(host);
    }

    /// `showAddHttpGetDataDialog` / `showAddHttpPostDataDialog`.
    pub fn show_add_http_data_dialog(&mut self, kind: ItemKind) {
        for entry in &mut self.entries {
            if let (true, Slot::Http(http)) = (entry.id == SectionId::Kind(kind), &mut entry.slot) {
                http.show_add_dialog();
            }
        }
    }

    // ---- drawing ----

    /// Draws the panel for one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, host: &mut dyn InspectorHost) {
        let mut toggle = false;
        // Under a dock tab the tab is the title and the ≡ sits in its bar.
        let collapsed = self.collapsed;
        caspar_widgets::panel_header(ui, "Inspector", |ui| {
            caspar_common::panel_layout_menu::ui::entries(ui, "Inspector");
            if caspar_common::menu::entry(ui, if collapsed { "Expand" } else { "Collapse" })
                .clicked()
            {
                toggle = true;
                ui.close();
            }
        });
        if toggle {
            self.toggle_collapsed();
        }
        if self.collapsed {
            return;
        }
        if let Some(count) = self
            .selection
            .as_ref()
            .map(|s| s.all.len())
            .filter(|n| *n > 1)
        {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(76, 154, 255, 60))
                .stroke(egui::Stroke::new(
                    1.0,
                    egui::Color32::from_rgba_unmultiplied(76, 154, 255, 150),
                ))
                .corner_radius(3.0)
                .inner_margin(egui::Margin::symmetric(6, 4))
                .outer_margin(4.0)
                .show(ui, |ui| {
                    ui.add(egui::Label::new(multi_select_banner(count)).wrap());
                });
        }

        let colors = self.colors;
        egui::Frame::new().fill(colors.background).show(ui, |ui| {
            // Labels are `#treeWidgetInspector QLabel`; fields, check boxes
            // and buttons keep the theme's text colour (egui's interactive
            // one, which `caspar_widgets` draws with once no override is set).
            ui.visuals_mut().override_text_color = None;
            // Placeholder text: Qt 6's PlaceholderText is the text colour at
            // half alpha (rgb(144, 144, 144) on Light's white fields).
            // High contrast keeps its own full-contrast placeholder (its
            // palette has no dimmed text), as everywhere else in the client.
            if !colors.high_contrast {
                let text = ui.visuals().widgets.inactive.text_color();
                ui.visuals_mut().weak_text_color = Some(text.gamma_multiply(0.5));
            }
            ui.visuals_mut().widgets.noninteractive.fg_stroke.color = colors.label;
            // The sections lay their fields out over this width: what the panel
            // has, less the scroll bar, whatever a row drew too wide last frame.
            let width = ui.available_width() - ui.spacing().scroll.allocated_width();
            egui::ScrollArea::vertical()
                .id_salt("inspector-sections")
                .auto_shrink([false, false])
                .show_qt(ui, |ui| {
                    ui.set_max_width(width);
                    let right = ui.max_rect().right();
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(crate::section::content_right_id(), right);
                        d.insert_temp(crate::section::widget_fill_id(), colors.widget);
                    });
                    let Self {
                        entries,
                        template,
                        invoke,
                        selection,
                        out,
                        repository,
                        ..
                    } = self;
                    let mut cx = Ctx {
                        host: &mut *host,
                        selection: selection.as_ref(),
                        out,
                    };
                    let spacing = ui.spacing().item_spacing.y;
                    for entry in entries.iter_mut().filter(|e| !e.hidden) {
                        let text = if header_title_white(entry.id) {
                            colors.lifted_header_text
                        } else {
                            colors.header_text
                        };
                        let summary = match &entry.slot {
                            Slot::Boxed(section) => section.summary(),
                            Slot::Template
                            | Slot::TemplateSettings
                            | Slot::Invoke
                            | Slot::Http(_) => None,
                        };
                        let header = section_header(
                            ui,
                            entry.title,
                            summary.as_deref(),
                            colors.header_fill,
                            text,
                        );
                        if header.clicked() {
                            entry.expanded = !entry.expanded;
                        }
                        if !entry.expanded {
                            continue;
                        }
                        let (top, bottom) = section_margins(entry.id);
                        ui.add_space(top - spacing);
                        ui.push_id(entry.title, |ui| {
                            ui.add_enabled_ui(!*repository, |ui| match &mut entry.slot {
                                Slot::Boxed(section) => section.ui(ui, &mut cx),
                                Slot::Template => template.ui(ui, &mut cx),
                                Slot::TemplateSettings => template.settings_ui(ui, &mut cx),
                                Slot::Invoke => invoke.ui(ui, &mut cx),
                                Slot::Http(http) => http.ui(ui, &mut cx),
                            });
                        });
                        ui.add_space(bottom - spacing);
                    }
                });
        });
        self.probed.extend(take_probed(ui.ctx()));
        self.flush(host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The white titles are the code-added headers and the .ui items with a
    /// white `SolidPattern` foreground (`InspectorWidget.ui`).
    #[test]
    fn white_header_titles_are_the_ones_the_cpp_colours_white() {
        let white: Vec<&str> = section_order()
            .iter()
            .filter(|(id, _)| header_title_white(*id))
            .map(|(_, t)| *t)
            .collect();
        assert_eq!(
            white,
            [
                "Simple Mode",
                "Template Settings",
                "Channel Snapshot",
                "Clear Output",
                "Group",
                "Solid Color",
                "OSC Output",
                "Playout Command",
                "Fade Out",
                "Free Transform",
                "Rotation",
                "Anchor Point",
                "Crop",
                "HTTP GET Request",
                "HTTP POST Request",
                "HTML Page",
                "Route Channel",
                "Route Video Layer",
                "Gateway",
                "Embedded Transform",
                "Shell Command",
                "NDI Input",
            ]
        );
    }

    #[test]
    fn white_header_titles_give_way_on_a_light_bar() {
        let grey = egui::Color32::from_rgb(100, 100, 100);
        let dark = egui::Color32::from_rgb(45, 45, 45);
        let white = egui::Color32::WHITE;
        assert_eq!(InspectorColors::lifted_header_text(dark, grey), white);
        assert_eq!(InspectorColors::lifted_header_text(white, grey), grey);
    }

    #[test]
    fn simple_mode_comes_first_and_template_settings_follows_template() {
        let order: Vec<&str> = section_order().iter().map(|(_, t)| *t).collect();
        assert_eq!(order[0], "Simple Mode");
        assert_eq!(
            &order[1..6],
            &[
                "Metadata",
                "Output",
                "Invoke",
                "Template",
                "Template Settings"
            ]
        );
        assert_eq!(order[6], "Video");
        assert_eq!(
            &order[order.len() - 4..],
            &[
                "Gateway",
                "Embedded Transform",
                "Shell Command",
                "NDI Input"
            ]
        );
        assert_eq!(order.len(), 46);
    }

    #[test]
    fn a_template_shows_invoke_template_settings_and_transform() {
        let shown = visible_sections(Some(ItemKind::Template));
        for id in [
            SectionId::SimpleMode,
            SectionId::Invoke,
            SectionId::Template,
            SectionId::TemplateSettings,
            SectionId::EmbeddedTransform,
        ] {
            assert!(shown.contains(&id), "{id:?}");
        }
    }

    #[test]
    fn a_commit_shows_only_the_defaults() {
        assert_eq!(
            visible_sections(Some(ItemKind::Commit)),
            vec![
                SectionId::SimpleMode,
                SectionId::Metadata,
                SectionId::Output
            ]
        );
    }

    #[test]
    fn every_panel_section_has_a_body() {
        let panel = InspectorPanel::new();
        assert_eq!(panel.visible(), vec!["Metadata", "Output"]);
    }

    #[test]
    fn the_banner_counts_the_selection() {
        assert!(multi_select_banner(3)
            .starts_with("3 items selected. A change here is made to all of them"));
    }
}
