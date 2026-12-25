//! [`RundownCommand`] for the client's real command type,
//! `caspar_commands::Command`: what `RundownTreeBaseWidget` and
//! `RundownTreeWidget` read and write on `AbstractCommand` and its
//! subclasses.

use caspar_commands::ptree;
use caspar_commands::xml_writer::XmlWriter;
use caspar_commands::Command;

use crate::item::{GatewayProps, RundownCommand, Share};

impl Share for Command {
    fn copy_differs(&self) -> bool {
        self.signals.copy_differs()
    }
}

impl RundownCommand for Command {
    fn allow_remote_triggering(&self) -> bool {
        self.base().allow_remote_triggering()
    }
    fn remote_trigger_id(&self) -> &str {
        self.base().remote_trigger_id()
    }
    fn channel(&self) -> i32 {
        self.base().channel()
    }
    fn set_channel_override(&mut self, channel: i32) {
        self.base_mut().set_channel_override(channel);
    }
    fn clear_channel_override(&mut self) {
        self.base_mut().clear_channel_override();
    }
    fn videolayer(&self) -> i32 {
        self.base().videolayer()
    }
    fn duration(&self) -> i32 {
        self.base().duration()
    }
    fn allow_gpi(&self) -> bool {
        self.base().allow_gpi()
    }

    fn disabled(&self) -> bool {
        self.base().disabled()
    }
    fn set_disabled(&mut self, disabled: bool) {
        self.base_mut().set_disabled(disabled);
    }

    fn clone_group_id(&self) -> &str {
        self.base().clone_group_id()
    }
    fn set_clone_group_id(&mut self, id: &str) {
        self.base_mut().set_clone_group_id(id);
    }

    fn trigger_bank(&self) -> i32 {
        self.base().trigger_bank()
    }
    fn set_trigger_bank(&mut self, bank: i32) {
        self.base_mut().set_trigger_bank(bank);
    }

    fn story_id(&self) -> &str {
        self.base().story_id()
    }

    /// The four commands with an AutoPlay property: the rundown asks by
    /// `dynamic_cast` to `MovieCommand`, `StillCommand`, `TemplateCommand`
    /// and `GroupCommand`.
    fn auto_play(&self) -> bool {
        match self {
            Command::Movie(c) => c.auto_play(),
            Command::Still(c) => c.auto_play(),
            Command::Template(c) => c.auto_play(),
            Command::Group(c) => c.auto_play(),
            _ => false,
        }
    }
    fn set_auto_play(&mut self, auto_play: bool) {
        match self {
            Command::Movie(c) => c.set_auto_play(auto_play),
            Command::Still(c) => c.set_auto_play(auto_play),
            Command::Template(c) => c.set_auto_play(auto_play),
            Command::Group(c) => c.set_auto_play(auto_play),
            _ => {}
        }
    }

    fn auto_loop(&self) -> Option<(bool, i32)> {
        match self {
            Command::Movie(c) => Some((c.auto_loop(), c.auto_loop_delay())),
            Command::Still(c) => Some((c.auto_loop(), c.auto_loop_delay())),
            Command::Template(c) => Some((c.auto_loop(), c.auto_loop_delay())),
            Command::Group(c) => Some((c.auto_loop(), c.auto_loop_delay())),
            _ => None,
        }
    }
    fn set_auto_loop(&mut self, auto_loop: bool) {
        match self {
            Command::Movie(c) => c.set_auto_loop(auto_loop),
            Command::Still(c) => c.set_auto_loop(auto_loop),
            Command::Template(c) => c.set_auto_loop(auto_loop),
            Command::Group(c) => c.set_auto_loop(auto_loop),
            _ => {}
        }
    }
    fn set_auto_loop_delay(&mut self, seconds: i32) {
        match self {
            Command::Movie(c) => c.set_auto_loop_delay(seconds),
            Command::Still(c) => c.set_auto_loop_delay(seconds),
            Command::Template(c) => c.set_auto_loop_delay(seconds),
            Command::Group(c) => c.set_auto_loop_delay(seconds),
            _ => {}
        }
    }

    fn group_loop(&self) -> bool {
        matches!(self, Command::Group(c) if c.looping())
    }
    fn treat_as_dropdown(&self) -> bool {
        matches!(self, Command::Group(c) if c.treat_as_dropdown())
    }
    fn dropdown_index(&self) -> i32 {
        match self {
            Command::Group(c) => c.dropdown_index(),
            _ => 0,
        }
    }

    fn gateway(&self) -> Option<&GatewayProps> {
        match self {
            Command::Gateway(c) => Some(c.props()),
            _ => None,
        }
    }
    fn gateway_mut(&mut self) -> Option<&mut GatewayProps> {
        match self {
            Command::Gateway(c) => Some(c.props_mut()),
            _ => None,
        }
    }

    /// `widget->getCommand()->readProperties(copiedItem)`: the command reads
    /// the copied item's XML, exactly as when a file is opened, so what the
    /// XML does not carry (the preview override, a property the type only
    /// writes when set) ends at what reading gives. With `keep_data` a
    /// template's data rows, and an HTTP item's key/value rows, are put back
    /// afterwards (the HTTP rows since nick's decision Q2a made reading
    /// replace them; the original appended, so No Data kept them anyway).
    ///
    /// The caller has matched the item types, but two gateway types share
    /// one command class and a group is a command too, so nothing here
    /// depends on the two being the same class: like the original, the
    /// target reads whatever elements the source wrote.
    fn paste_properties_from(&mut self, source: &Self, keep_data: bool) {
        let mut writer = XmlWriter::to_string_target();
        writer.write_start_element("item");
        source.write_properties(&mut writer);
        writer.write_end_element();
        let Ok(tree) = ptree::read_xml(&writer.into_string()) else {
            return;
        };
        let Some(properties) = tree.child("item") else {
            return;
        };

        let saved = match (&*self, keep_data) {
            (Command::Template(template), true) => Some(template.template_data_models().to_vec()),
            (Command::HttpGet(http), true) => Some(http.http_data_models().to_vec()),
            (Command::HttpPost(http), true) => Some(http.http_data_models().to_vec()),
            _ => None,
        };
        // A property that fails to parse stops the read where the original's
        // exception does; what was read before it stays.
        let _ = self.read_properties(properties);
        match (&mut *self, saved) {
            (Command::Template(template), Some(models)) => {
                template.set_template_data_models(models)
            }
            (Command::HttpGet(http), Some(models)) => http.set_http_data_models(models),
            (Command::HttpPost(http), Some(models)) => http.set_http_data_models(models),
            _ => {}
        }
    }

    /// A copy to stand beside the original: everything on the command, but
    /// not its trigger bank (one row per bank) or its Simple Mode slot (a
    /// slot holds one item; -1 lets the copy settle into the first free one).
    fn duplicate(&self) -> Self {
        let mut copy = self.clone();
        copy.base_mut().set_trigger_bank(0);
        copy.base_mut().set_simple_mode_slot(-1);
        copy.take_signals();
        copy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Signals nobody has taken stay with the row that emitted them, as a
    /// copied `QObject` never had the original's: not with a snapshot of
    /// it, nor lost when the row changes after one.
    #[test]
    fn a_snapshot_leaves_a_rows_signals_with_the_row() {
        let mut tree = crate::tree::Tree::new();
        let row = tree.append(None, crate::file::new_item("MOVIE").unwrap());
        tree.command_mut(row).take_signals();
        tree.command_mut(row).base_mut().set_delay(5);
        let snapshot = tree.snapshot();
        assert!(snapshot[0].item.command.signals.pending().is_empty());
        let copy = tree.insert_data(None, 1, &snapshot[0], 2);
        assert!(tree.command(copy).signals.pending().is_empty());
        tree.command_mut(row).base_mut().set_delay(6);
        assert_eq!(
            tree.command_mut(row).take_signals(),
            [
                "delayChanged",
                "propertyChanged",
                "delayChanged",
                "propertyChanged"
            ]
        );
        assert_eq!(snapshot[0].item.command.base().delay(), 5);
    }
    use caspar_commands::{GatewayCommand, GroupCommand, KeyValueModel, TemplateCommand};

    fn movie() -> Command {
        Command::for_item_type("MOVIE").unwrap()
    }

    #[test]
    fn remote_triggering_is_read_from_the_command() {
        let mut command = Command::for_item_type("MOVIE").unwrap();
        assert!(!RundownCommand::allow_remote_triggering(&command));
        command.base_mut().set_allow_remote_triggering(true);
        command.base_mut().set_remote_trigger_id("open");
        assert!(RundownCommand::allow_remote_triggering(&command));
        assert_eq!(RundownCommand::remote_trigger_id(&command), "open");
    }

    #[test]
    fn the_channel_is_the_preview_override_when_one_is_set() {
        let mut command = movie();
        command.base_mut().set_channel(3);
        assert_eq!(RundownCommand::channel(&command), 3);
        command.set_channel_override(2);
        assert_eq!(RundownCommand::channel(&command), 2);
        command.clear_channel_override();
        assert_eq!(RundownCommand::channel(&command), 3);
    }

    #[test]
    fn auto_play_is_on_movie_still_template_and_group_only() {
        for (item_type, has) in [
            ("MOVIE", true),
            ("STILL", true),
            ("TEMPLATE", true),
            ("GROUP", true),
            ("AUDIO", false),
            ("OPACITY", false),
            ("AUTOPLAYGATEWAY", false),
        ] {
            let mut command = Command::for_item_type(item_type).unwrap();
            assert!(!command.auto_play(), "{item_type}");
            RundownCommand::set_auto_play(&mut command, true);
            assert_eq!(RundownCommand::auto_play(&command), has, "{item_type}");
        }
    }

    #[test]
    fn group_properties_come_from_the_group_command() {
        let mut group = GroupCommand::new();
        group.set_loop(true);
        group.set_treat_as_dropdown(true);
        group.set_dropdown_index(2);
        let command = Command::from(group);
        assert!(command.group_loop());
        assert!(command.treat_as_dropdown());
        assert_eq!(command.dropdown_index(), 2);
        assert!(!movie().group_loop());
        assert_eq!(movie().dropdown_index(), 0);
    }

    #[test]
    fn the_three_gateway_types_have_gateway_fields() {
        for item_type in ["AUTOPLAYGATEWAY", "FOCUSGATEWAY", "COMMANDGATEWAY"] {
            let mut command = Command::for_item_type(item_type).unwrap();
            command.gateway_mut().unwrap().gateway_id = "{id}".into();
            assert_eq!(command.gateway().unwrap().gateway_id, "{id}");
        }
        assert!(movie().gateway().is_none());
        let mut gateway = GatewayCommand::new();
        gateway.set_exit_label("Exit C");
        assert_eq!(
            Command::from(gateway).gateway().unwrap().exit_label,
            "Exit C"
        );
    }

    #[test]
    fn paste_properties_takes_what_the_xml_carries() {
        let mut source = movie();
        source.base_mut().set_channel(2);
        source.base_mut().set_videolayer(20);
        source.base_mut().set_note("from the source");
        source.set_channel_override(5);
        RundownCommand::set_auto_play(&mut source, true);

        let mut target = movie();
        target.base_mut().set_note("mine");
        target.paste_properties_from(&source, false);

        // The configured channel is what is written, not the override.
        assert_eq!(target.base().base_channel(), 2);
        assert_eq!(RundownCommand::channel(&target), 2);
        assert_eq!(RundownCommand::videolayer(&target), 20);
        assert_eq!(target.base().note(), "from the source");
        assert!(RundownCommand::auto_play(&target));
    }

    // difference: commands/reading-template-http-rows-replaces-rows-there
    #[test]
    fn paste_properties_without_data_keeps_the_templates_own_rows() {
        let mut source = TemplateCommand::new();
        source.set_flashlayer(3);
        source.set_template_data_models(vec![KeyValueModel::new("f0", "source")]);
        let source = Command::from(source);

        let mut own = TemplateCommand::new();
        own.set_template_data_models(vec![KeyValueModel::new("f0", "mine")]);

        let mut with_data = Command::from(own.clone());
        with_data.paste_properties_from(&source, false);
        let mut without_data = Command::from(own);
        without_data.paste_properties_from(&source, true);

        let rows = |command: &Command| match command {
            Command::Template(t) => (
                t.flashlayer(),
                t.template_data_models()
                    .iter()
                    .map(|m| m.value().to_string())
                    .collect::<Vec<_>>(),
            ),
            _ => unreachable!(),
        };
        // Reading replaces the rows (nick's decision Q2a; the original's
        // `readProperties` appends, so its plain Paste Item Properties ended
        // with both, known issue 29).
        assert_eq!(rows(&with_data), (3, vec!["source".to_string()]));
        assert_eq!(rows(&without_data), (3, vec!["mine".to_string()]));
    }

    // difference: commands/reading-template-http-rows-replaces-rows-there
    #[test]
    fn paste_properties_without_data_keeps_an_http_items_own_rows() {
        use caspar_commands::{HttpGetCommand, HttpPostCommand};
        let source = Command::from(HttpGetCommand::new());
        let mut own = HttpGetCommand::new();
        own.set_http_data_models(vec![KeyValueModel::new("event", "played")]);
        let rows = |command: &Command| match command {
            Command::HttpGet(h) => h.http_data_models().len(),
            Command::HttpPost(h) => h.http_data_models().len(),
            _ => unreachable!(),
        };

        let mut without_data = Command::from(own.clone());
        without_data.paste_properties_from(&source, true);
        assert_eq!(rows(&without_data), 1, "No Data keeps the item's rows");
        let mut with_data = Command::from(own);
        with_data.paste_properties_from(&source, false);
        assert_eq!(
            rows(&with_data),
            0,
            "a paste with data takes the source's (none)"
        );

        let mut post = HttpPostCommand::new();
        post.set_http_data_models(vec![KeyValueModel::new("event", "played")]);
        let mut post = Command::from(post);
        post.paste_properties_from(&Command::from(HttpPostCommand::new()), true);
        assert_eq!(rows(&post), 1);
    }

    // difference: rundown/linked-clone-ctrl-drag-copy-keep
    #[test]
    fn a_duplicate_keeps_the_command_but_not_its_bank_or_simple_mode_slot() {
        let mut source = movie();
        source.base_mut().set_trigger_bank(4);
        source.base_mut().set_simple_mode_slot(7);
        source.base_mut().set_show_in_simple_mode(true);
        source.base_mut().set_disabled(true);
        source.base_mut().set_note("keep me");

        let copy = source.duplicate();
        assert_eq!(copy.base().trigger_bank(), 0);
        assert_eq!(copy.base().simple_mode_slot(), -1);
        assert!(copy.base().show_in_simple_mode());
        assert!(copy.base().disabled());
        assert_eq!(copy.base().note(), "keep me");
    }
}
