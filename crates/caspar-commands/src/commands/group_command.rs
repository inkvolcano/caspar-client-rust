//! `Core/Commands/GroupCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `GroupCommand`: the settings of a group item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupCommand {
    pub(crate) base: CommandBase,
    notes: String,
    auto_play: bool,
    looping: bool,
    auto_loop: bool,
    auto_loop_delay: i32,
    treat_as_dropdown: bool,
    dropdown_index: i32,
    treat_as_shotbox: bool,
    watch_enabled: bool,
    watch_server: String,
    watch_folder: String,
    watch_channel: i32,
    watch_layer: i32,
    watch_seen: Vec<String>,
}

impl Default for GroupCommand {
    fn default() -> Self {
        GroupCommand {
            base: CommandBase::default(),
            notes: defaults::group::DEFAULT_NOTE.to_string(),
            auto_play: defaults::group::DEFAULT_AUTO_PLAY,
            looping: defaults::group::DEFAULT_LOOP,
            auto_loop: defaults::group::DEFAULT_AUTO_LOOP,
            auto_loop_delay: defaults::group::DEFAULT_AUTO_LOOP_DELAY,
            treat_as_dropdown: false,
            dropdown_index: 0,
            treat_as_shotbox: false,
            watch_enabled: false,
            watch_server: String::new(),
            watch_folder: String::new(),
            watch_channel: 1,
            watch_layer: 10,
            watch_seen: Vec::new(),
        }
    }
}

impl GroupCommand {
    /// Creates a `GroupCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The notes.
    pub fn notes(&self) -> &str {
        &self.notes
    }

    /// Whether the next item plays when this one ends.
    pub fn auto_play(&self) -> bool {
        self.auto_play
    }

    /// Whether playback loops.
    pub fn looping(&self) -> bool {
        self.looping
    }

    /// Whether the item loops by itself.
    pub fn auto_loop(&self) -> bool {
        self.auto_loop
    }

    /// The seconds between automatic loops.
    pub fn auto_loop_delay(&self) -> i32 {
        self.auto_loop_delay
    }

    /// Whether the value is shown as a drop-down.
    pub fn treat_as_dropdown(&self) -> bool {
        self.treat_as_dropdown
    }

    /// The index selected in the drop-down.
    pub fn dropdown_index(&self) -> i32 {
        self.dropdown_index
    }

    /// Whether the group is shown as a shotbox.
    pub fn treat_as_shotbox(&self) -> bool {
        self.treat_as_shotbox
    }

    /// Sets whether the next item plays when this one ends.
    pub fn set_auto_play(&mut self, value: bool) {
        self.auto_play = value;
        self.base.signals.emit("autoPlayChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether playback loops.
    pub fn set_loop(&mut self, value: bool) {
        self.looping = value;
        self.base.signals.emit("loopChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item loops by itself.
    pub fn set_auto_loop(&mut self, value: bool) {
        self.auto_loop = value;
        self.base.signals.emit("autoLoopChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the seconds between automatic loops.
    pub fn set_auto_loop_delay(&mut self, value: i32) {
        self.auto_loop_delay = value;
        self.base.signals.emit("autoLoopDelayChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the value is shown as a drop-down.
    pub fn set_treat_as_dropdown(&mut self, value: bool) {
        self.treat_as_dropdown = value;
        self.base.signals.emit("treatAsDropdownChanged");
    }

    /// A shotbox group cannot also be a dropdown: turning this on turns the
    /// dropdown off, so a hand-edited file with both ends up a shotbox.
    pub fn set_treat_as_shotbox(&mut self, value: bool) {
        self.treat_as_shotbox = value;
        if value && self.treat_as_dropdown {
            self.set_treat_as_dropdown(false);
        }
        self.base.signals.emit("treatAsShotboxChanged");
    }

    /// Sets the index selected in the drop-down.
    pub fn set_dropdown_index(&mut self, value: i32) {
        self.dropdown_index = value;
        self.base.signals.emit("dropdownIndexChanged");
    }

    /// Sets the notes.
    pub fn set_notes(&mut self, value: &str) {
        self.notes = value.to_string();
        self.base.signals.emit("notesChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the watch is on.
    pub fn set_watch_enabled(&mut self, value: bool) {
        self.watch_enabled = value;
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the server the watch follows.
    pub fn set_watch_server(&mut self, value: &str) {
        self.watch_server = value.to_string();
        self.base.signals.emit("propertyChanged");
    }

    /// Stored normalised: `incoming\` and `/Incoming/` are `INCOMING`.
    pub fn set_watch_folder(&mut self, folder: &str) {
        self.watch_folder = caspar_common::watch_folder_rules::normalise_folder(folder);
        self.base.signals.emit("propertyChanged");
    }

    /// Whether the watch is on.
    pub fn watch_enabled(&self) -> bool {
        self.watch_enabled
    }

    /// The server the watch follows.
    pub fn watch_server(&self) -> &str {
        &self.watch_server
    }

    /// The folder the watch adds files from.
    pub fn watch_folder(&self) -> &str {
        &self.watch_folder
    }

    /// The channel the watch follows.
    pub fn watch_channel(&self) -> i32 {
        self.watch_channel
    }

    /// The layer the watch follows.
    pub fn watch_layer(&self) -> i32 {
        self.watch_layer
    }

    /// Names the watch has already added.
    pub fn watch_seen(&self) -> &[String] {
        &self.watch_seen
    }

    /// Sets the channel the watch follows.
    pub fn set_watch_channel(&mut self, value: i32) {
        self.watch_channel = value;
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the layer the watch follows.
    pub fn set_watch_layer(&mut self, value: i32) {
        self.watch_layer = value;
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the names the watch has already added.
    pub fn set_watch_seen(&mut self, value: Vec<String>) {
        self.watch_seen = value;
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_notes(&pt.get_str("notes", defaults::group::DEFAULT_NOTE));
        self.set_auto_play(pt.get_bool("autoplay", defaults::group::DEFAULT_AUTO_PLAY));
        self.set_loop(pt.get_bool("loop", defaults::group::DEFAULT_LOOP));
        self.set_auto_loop_delay(
            pt.get_i32("autoloopdelay", defaults::group::DEFAULT_AUTO_LOOP_DELAY),
        );
        self.set_auto_loop(pt.get_bool("autoloop", defaults::group::DEFAULT_AUTO_LOOP));
        self.set_treat_as_dropdown(pt.get_bool("treatasdropdown", false));
        self.set_dropdown_index(pt.get_i32("dropdownindex", 0));
        // Read last of the three: its setter resolves both render modes being
        // on at once.
        self.set_treat_as_shotbox(pt.get_bool("treatasshotbox", false));
        self.set_watch_server(&pt.get_str("watchserver", ""));
        self.set_watch_folder(&pt.get_str("watchfolder", ""));
        self.set_watch_channel(pt.get_i32("watchchannel", 1));
        self.set_watch_layer(pt.get_i32("watchlayer", 10));
        self.set_watch_seen(caspar_common::watch_folder_rules::split_seen(
            &pt.get_str("watchseen", ""),
        ));
        self.set_watch_enabled(pt.get_bool("watchenabled", false));
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("notes", &self.notes);
        writer.write_text_element("autoplay", qt::bool_text(self.auto_play));
        writer.write_text_element("loop", qt::bool_text(self.looping));
        writer.write_text_element("autoloop", qt::bool_text(self.auto_loop));
        writer.write_text_element("autoloopdelay", &qt::number_i32(self.auto_loop_delay));
        if self.treat_as_dropdown {
            writer.write_text_element("treatasdropdown", "true");
            writer.write_text_element("dropdownindex", &qt::number_i32(self.dropdown_index));
        }
        // Written only when on, so an untouched rundown gains nothing.
        if self.treat_as_shotbox {
            writer.write_text_element("treatasshotbox", "true");
        }
        // Only for a group that has watched a folder.
        if self.watch_enabled || !self.watch_seen.is_empty() {
            writer.write_text_element("watchenabled", qt::bool_text(self.watch_enabled));
            writer.write_text_element("watchserver", &self.watch_server);
            writer.write_text_element("watchfolder", &self.watch_folder);
            writer.write_text_element("watchchannel", &qt::number_i32(self.watch_channel));
            writer.write_text_element("watchlayer", &qt::number_i32(self.watch_layer));
            writer.write_text_element(
                "watchseen",
                &caspar_common::watch_folder_rules::join_seen(&self.watch_seen),
            );
        }
    }
}
