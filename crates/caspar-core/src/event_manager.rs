//! `Core/EventManager`: where the client's events are fired and heard.
//!
//! The original has one `fireXEvent` method per signal, each a one-line
//! `emit`. Here [`EventManager::fire`] takes any event. The few methods that
//! did more than emit are kept as methods: the mode setters, the gateway
//! providers and "add a rundown item of this type".

use std::sync::{Arc, Mutex};

use crate::bus::{Bus, Subscription};
use crate::events::{AddRundownItemEvent, Event};
use crate::interfaces::{rundown, LibraryModel};
use crate::sync::lock;

/// Labels for the exits of a gateway, by gateway id.
pub type GatewayExitLabelProvider = Arc<dyn Fn(&str) -> Vec<String> + Send + Sync>;
/// `(gateway id, display label)` for each gateway entrance of a type.
pub type GatewayEntranceProvider = Arc<dyn Fn(&str) -> Vec<(String, String)> + Send + Sync>;

/// The label a new rundown item of each type starts with, in the order
/// `EventManager::fireAddRudnownItemEvent(const QString&)` tests them.
/// `FOCUSGATEWAY` is not in the original's list, so asking for one adds
/// nothing; that is kept.
pub const NEW_ITEM_LABELS: &[(&str, &str)] = &[
    (rundown::BLENDMODE, "Blend Mode"),
    (rundown::BRIGHTNESS, "Brightness"),
    (rundown::CONTRAST, "Contrast"),
    (rundown::CLIP, "Clipping"),
    (rundown::CHROMAKEY, "Chroma Key"),
    (rundown::IMAGESCROLLER, "Image Scroller"),
    (rundown::DECKLINKINPUT, "DeckLink Input"),
    (rundown::NDIINPUT, "NDI Input"),
    (rundown::PRINT, "Channel Snapshot"),
    (rundown::CLEAROUTPUT, "Clear Output"),
    (rundown::FILL, "Transform"),
    (rundown::GPIOUTPUT, "GPI Output"),
    (rundown::FILERECORDER, "File Recorder"),
    (rundown::SEPARATOR, ""),
    (rundown::STOPAUTOLOOPS, "Stop All Auto-Loops"),
    (rundown::GRID, "Grid"),
    (rundown::SOLIDCOLOR, "Solid Color"),
    (rundown::KEYER, "Mask"),
    (rundown::LEVELS, "Levels"),
    (rundown::OPACITY, "Opacity"),
    (rundown::SATURATION, "Saturation"),
    (rundown::VOLUME, "Volume"),
    (rundown::COMMIT, "Commit"),
    (rundown::AUDIO, "Audio"),
    (rundown::STILL, "Image"),
    (rundown::TEMPLATE, "Template"),
    (rundown::MOVIE, "Video"),
    (rundown::CUSTOMCOMMAND, "Custom Command"),
    (rundown::OSCOUTPUT, "OSC Output"),
    (rundown::PLAYOUTCOMMAND, "Playout Command"),
    (rundown::FADETOBLACK, "Fade Out"),
    (rundown::PERSPECTIVE, "Distort"),
    (rundown::ROTATION, "Rotation"),
    (rundown::ANCHOR, "Anchor Point"),
    (rundown::CROP, "Crop"),
    (rundown::HTTPGET, "HTTP GET Request"),
    (rundown::HTTPPOST, "HTTP POST Request"),
    (rundown::RESET, "Reset"),
    (rundown::HTML, "HTML Page"),
    (rundown::ROUTECHANNEL, "Route Channel"),
    (rundown::ROUTEVIDEOLAYER, "Route Videolayer"),
    (rundown::AUTOPLAYGATEWAY, "Autoplay Gateway"),
    (rundown::COMMANDGATEWAY, "Command Gateway"),
    (rundown::SHELLCOMMAND, "Shell Command"),
];

#[derive(Default)]
struct State {
    inspector_target: u64,
    preview_mode_active: bool,
    preview_modifier_is_held: bool,
    autostep_mode_active: bool,
    big_bold_mode_active: bool,
    gateway_exit_label_provider: Option<GatewayExitLabelProvider>,
    gateway_entrance_provider: Option<GatewayEntranceProvider>,
}

/// The client's event bus, and the little state the original keeps beside it.
#[derive(Default)]
pub struct EventManager {
    bus: Bus<Event>,
    state: Mutex<State>,
}

impl EventManager {
    /// Creates an `EventManager` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The original's `initialize()`, which does nothing.
    pub fn initialize(&self) {}

    /// The original's `uninitialize()`, which does nothing.
    pub fn uninitialize(&self) {}

    /// Every event fired from now on: connecting to all the signals at once.
    pub fn subscribe(&self) -> Subscription<Event> {
        self.bus.subscribe()
    }

    /// Only the events `filter` accepts: connecting to some of the signals.
    pub fn subscribe_where(
        &self,
        filter: impl Fn(&Event) -> bool + Send + Sync + 'static,
    ) -> Subscription<Event> {
        self.bus.subscribe_where(filter)
    }

    /// The bus itself, for a component that only publishes or subscribes.
    pub fn bus(&self) -> &Bus<Event> {
        &self.bus
    }

    /// Fire an event: any of the original's `fireXEvent(event)`.
    ///
    /// Selecting a rundown item, selecting a library item and emptying the
    /// rundown each tell the Inspector what it is showing, so each moves
    /// [`inspector_target_generation`](Self::inspector_target_generation) on
    /// before it is heard.
    ///
    /// The original times the listeners of a rundown selection and logs a slow
    /// one. Listeners here run on their own time, so there is nothing for the
    /// sender to measure; the window times the Inspector's reading of a new
    /// selection instead (`caspar-ui` `host::inspector`), with the same line.
    pub fn fire(&self, event: impl Into<Event>) {
        let event = event.into();
        if matches!(
            event,
            Event::RundownItemSelected(_) | Event::LibraryItemSelected(_) | Event::EmptyRundown(_)
        ) {
            lock(&self.state).inspector_target += 1;
        }
        self.bus.publish(event);
    }

    /// Goes up each time something tells the Inspector what it is showing: a
    /// rundown item, a library item, or an empty rundown. A sender can compare
    /// it with the value after its own last send to know nothing else has
    /// retargeted the Inspector since.
    pub fn inspector_target_generation(&self) -> u64 {
        lock(&self.state).inspector_target
    }

    /// `fireAddRudnownItemEvent(const QString& type)`: add a new, empty item
    /// of a type, under the label that type starts with. A type that is not
    /// in the list adds nothing.
    pub fn fire_add_rundown_item_of_type(&self, kind: &str) {
        let Some((kind, label)) = NEW_ITEM_LABELS.iter().find(|(known, _)| *known == kind) else {
            return;
        };
        // An empty timecode and, through the defaulted arguments, size -1.
        self.fire(AddRundownItemEvent::new(LibraryModel::new(
            0, *label, "", "", *kind, 0, "",
        )));
    }

    /// `fireAddRudnownItemEvent(const LibraryModel&)`: add this library item.
    pub fn fire_add_rundown_item(&self, model: &LibraryModel) {
        self.fire(AddRundownItemEvent::new(model.clone()));
    }

    /// Whether preview mode is on.
    pub fn preview_mode(&self) -> bool {
        lock(&self.state).preview_mode_active
    }

    /// Fires `PreviewModeChanged` when the mode changes, and only then.
    pub fn set_preview_mode(&self, active: bool) {
        let mut state = lock(&self.state);
        if state.preview_mode_active != active {
            state.preview_mode_active = active;
            self.bus.publish(Event::PreviewModeChanged { active });
        }
    }

    /// Fires `PreviewModifierHeld` when it changes, and only then. The
    /// original has no getter for this.
    pub fn set_preview_modifier_held(&self, held: bool) {
        let mut state = lock(&self.state);
        if state.preview_modifier_is_held != held {
            state.preview_modifier_is_held = held;
            self.bus.publish(Event::PreviewModifierHeld { held });
        }
    }

    /// Whether autostep mode is on.
    pub fn autostep_mode(&self) -> bool {
        lock(&self.state).autostep_mode_active
    }

    /// Fires `AutostepModeChanged` when the mode changes, and only then.
    pub fn set_autostep_mode(&self, active: bool) {
        let mut state = lock(&self.state);
        if state.autostep_mode_active != active {
            state.autostep_mode_active = active;
            self.bus.publish(Event::AutostepModeChanged { active });
        }
    }

    /// Whether big bold mode.
    pub fn big_bold_mode(&self) -> bool {
        lock(&self.state).big_bold_mode_active
    }

    /// Fires `BigBoldModeChanged` when the mode changes, and only then.
    pub fn set_big_bold_mode(&self, active: bool) {
        let mut state = lock(&self.state);
        if state.big_bold_mode_active != active {
            state.big_bold_mode_active = active;
            self.bus.publish(Event::BigBoldModeChanged { active });
        }
    }

    /// Who answers [`gateway_exit_labels`](Self::gateway_exit_labels); `None`
    /// for nobody.
    pub fn set_gateway_exit_label_provider(&self, provider: Option<GatewayExitLabelProvider>) {
        lock(&self.state).gateway_exit_label_provider = provider;
    }

    /// The labels of a gateway's exits; none when there is no provider.
    pub fn gateway_exit_labels(&self, gateway_id: &str) -> Vec<String> {
        // Called with the state unlocked: a provider may ask this manager
        // something in turn.
        let provider = lock(&self.state).gateway_exit_label_provider.clone();
        provider.map_or_else(Vec::new, |provider| provider(gateway_id))
    }

    /// Who answers [`gateway_entrances`](Self::gateway_entrances); `None` for
    /// nobody.
    pub fn set_gateway_entrance_provider(&self, provider: Option<GatewayEntranceProvider>) {
        lock(&self.state).gateway_entrance_provider = provider;
    }

    /// `(gateway id, display label)` for each gateway entrance of a type;
    /// none when there is no provider.
    pub fn gateway_entrances(&self, kind: &str) -> Vec<(String, String)> {
        let provider = lock(&self.state).gateway_entrance_provider.clone();
        provider.map_or_else(Vec::new, |provider| provider(kind))
    }
}
