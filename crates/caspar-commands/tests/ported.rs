//! The original's own tests: `src/Tests/CommandSerializationTest.cpp`,
//! `TemplateCommandTest.cpp`, `GatewayCommandTest.cpp`, `ShellCommandTest.cpp`
//! and `CloneGroupRegistryTest.cpp`, with the same names and checks.
//! (`KeyValueModelTest` and `TriggerBankRegistryTest` are unit tests next to
//! the code.)

use caspar_commands::clone_group::CloneGroupRegistry;
use caspar_commands::ptree::{self, Ptree};
use caspar_commands::xml_writer::XmlWriter;
use caspar_commands::{
    Command, GatewayCommand, KeyValueModel, PlayoutCommand, ShellCommand, TemplateCommand,
};
use caspar_common::global::{output, template};
use std::collections::HashMap;

/// Helper: serialize a command to XML string.
fn write_to_xml(write: impl FnOnce(&mut XmlWriter)) -> String {
    let mut writer = XmlWriter::to_string_target();
    writer.write_start_document();
    writer.write_start_element("command");
    write(&mut writer);
    writer.write_end_element();
    writer.write_end_document();
    writer.into_string()
}

/// Helper: parse XML string into a property tree for readProperties.
fn parse_xml(xml: &str) -> Ptree {
    ptree::read_xml(xml)
        .unwrap()
        .get_child("command")
        .unwrap()
        .clone()
}

// ------------------------------------------------- CommandSerializationTest

mod command_serialization_test {
    use super::*;

    #[test]
    fn default_values() {
        let cmd = PlayoutCommand::new();
        assert_eq!(cmd.channel(), output::DEFAULT_CHANNEL);
        assert_eq!(cmd.videolayer(), output::DEFAULT_VIDEOLAYER);
        assert_eq!(cmd.delay(), output::DEFAULT_DELAY);
        assert_eq!(cmd.duration(), output::DEFAULT_DURATION);
        assert_eq!(cmd.trigger_bank(), 0);
        assert_eq!(cmd.clone_group_id(), "");
    }

    #[test]
    fn xml_roundtrip() {
        let mut cmd = PlayoutCommand::new();
        cmd.set_channel(3);
        cmd.set_videolayer(15);
        cmd.set_delay(500);
        cmd.set_duration(2000);
        cmd.set_allow_gpi(true);
        cmd.set_allow_remote_triggering(true);
        cmd.set_remote_trigger_id("remote-1");
        cmd.set_trigger_bank(5);

        let xml = write_to_xml(|w| cmd.write_properties(w));
        let mut restored = PlayoutCommand::new();
        let pt = parse_xml(&xml);
        restored.read_properties(&pt).unwrap();

        assert_eq!(restored.channel(), 3);
        assert_eq!(restored.videolayer(), 15);
        assert_eq!(restored.delay(), 500);
        assert_eq!(restored.duration(), 2000);
        assert!(restored.allow_gpi());
        assert!(restored.allow_remote_triggering());
        assert_eq!(restored.remote_trigger_id(), "remote-1");
        assert_eq!(restored.trigger_bank(), 5);
    }

    #[test]
    fn channel_override() {
        let mut cmd = PlayoutCommand::new();
        cmd.set_channel(2);
        assert_eq!(cmd.channel(), 2);
        cmd.set_channel_override(7);
        assert_eq!(cmd.channel(), 7);
        cmd.clear_channel_override();
        assert_eq!(cmd.channel(), 2);
    }

    #[test]
    fn property_changed_signal() {
        let mut cmd = PlayoutCommand::new();
        cmd.set_channel(5);
        let spy = cmd.signals.take();
        assert!(spy.iter().filter(|s| **s == "propertyChanged").count() >= 1);
    }

    #[test]
    fn trigger_bank_roundtrip() {
        let mut cmd = PlayoutCommand::new();
        cmd.set_trigger_bank(7);
        let xml = write_to_xml(|w| cmd.write_properties(w));
        let mut restored = PlayoutCommand::new();
        restored.read_properties(&parse_xml(&xml)).unwrap();
        assert_eq!(restored.trigger_bank(), 7);
    }
}

// ------------------------------------------------------ TemplateCommandTest

mod template_command_test {
    use super::*;

    #[test]
    fn default_values() {
        let cmd = TemplateCommand::new();
        assert_eq!(cmd.flashlayer(), template::DEFAULT_FLASHLAYER);
        assert_eq!(cmd.invoke_count(), 1);
        assert_eq!(cmd.invoke_at(0), template::DEFAULT_INVOKE);
        assert_eq!(cmd.use_stored_data(), template::DEFAULT_USE_STORED_DATA);
        assert_eq!(cmd.send_as_json(), template::DEFAULT_SEND_AS_JSON);
        assert_eq!(cmd.newline_behavior(), template::DEFAULT_NEWLINE_BEHAVIOR);
    }

    #[test]
    fn invokes_list_roundtrip() {
        let mut cmd = TemplateCommand::new();
        cmd.set_invokes(vec!["play".into(), "stop".into(), "next".into()]);
        assert_eq!(cmd.invoke_count(), 3);
        assert_eq!(cmd.invoke_at(0), "play");
        assert_eq!(cmd.invoke_at(1), "stop");
        assert_eq!(cmd.invoke_at(2), "next");

        let xml = write_to_xml(|w| cmd.write_properties(w));
        let mut restored = TemplateCommand::new();
        restored.read_properties(&parse_xml(&xml)).unwrap();
        assert_eq!(restored.invoke_count(), 3);
        assert_eq!(restored.invoke_at(0), "play");
        assert_eq!(restored.invoke_at(1), "stop");
        assert_eq!(restored.invoke_at(2), "next");
    }

    // difference: commands/templatecommandtest-xmlroundtripallproperties-fails-original-hotkey-index
    /// The original fails this test, and so does the port, for the same
    /// reason: there is one invoke, so hotkey index 1 is out of range and
    /// `setInvokeHotkeyIndex` keeps 0. The other checks hold.
    #[test]
    fn xml_roundtrip_all_properties() {
        let mut cmd = TemplateCommand::new();
        cmd.set_flashlayer(5);
        cmd.set_use_stored_data(true);
        cmd.set_send_as_json(true);
        cmd.set_use_uppercase_data(true);
        cmd.set_trigger_on_next(true);
        cmd.set_newline_behavior(2);
        cmd.set_invoke_hotkey_index(1);

        let xml = write_to_xml(|w| cmd.write_properties(w));
        let mut restored = TemplateCommand::new();
        restored.read_properties(&parse_xml(&xml)).unwrap();

        assert_eq!(restored.flashlayer(), 5);
        assert!(restored.use_stored_data());
        assert!(restored.send_as_json());
        assert!(restored.use_uppercase_data());
        assert!(restored.trigger_on_next());
        assert_eq!(restored.newline_behavior(), 2);
        // QCOMPARE(restored.getInvokeHotkeyIndex(), 1) fails in the original.
        assert_eq!(restored.invoke_hotkey_index(), 0);
    }

    #[test]
    fn newline_behavior_setting() {
        let mut cmd = TemplateCommand::new();
        cmd.set_newline_behavior(0);
        assert_eq!(cmd.newline_behavior(), 0);
        cmd.set_newline_behavior(1);
        assert_eq!(cmd.newline_behavior(), 1);
        cmd.set_newline_behavior(2);
        assert_eq!(cmd.newline_behavior(), 2);
    }

    #[test]
    fn pending_invoke_override() {
        let mut cmd = TemplateCommand::new();
        cmd.set_pending_invoke_override("custom_invoke");
        assert_eq!(cmd.take_pending_invoke_override(), "custom_invoke");
        // Second take should return empty (consumed).
        assert_eq!(cmd.take_pending_invoke_override(), "");
    }

    #[test]
    fn template_data_models() {
        let mut cmd = TemplateCommand::new();
        let models = vec![
            KeyValueModel::new("f0", "Hello"),
            KeyValueModel::with_mode("f1", "World", 1, "a,b,c"),
        ];
        cmd.set_template_data_models(models);
        assert_eq!(cmd.template_data_models().len(), 2);
        assert_eq!(cmd.template_data_models()[0].key(), "f0");
        assert_eq!(cmd.template_data_models()[1].mode(), 1);
        assert_eq!(cmd.template_data_models()[1].cycle_values(), "a,b,c");
    }
}

// ------------------------------------------------------- GatewayCommandTest

mod gateway_command_test {
    use super::*;

    #[test]
    fn default_values() {
        let cmd = GatewayCommand::new();
        assert_eq!(cmd.gateway_id(), "");
        assert!(!cmd.is_exit());
        assert_eq!(cmd.exit_label(), "Exit A");
        assert_eq!(cmd.selected_exit_label(), "Exit A");
        assert!(!cmd.condition_enabled());
        assert_eq!(cmd.condition_operator(), 0);
        assert_eq!(cmd.condition_hour(), 0);
        assert_eq!(cmd.condition_minute(), 0);
        assert_eq!(cmd.condition_second(), 0);
    }

    #[test]
    fn xml_roundtrip() {
        let mut cmd = GatewayCommand::new();
        cmd.set_gateway_id("gw-123");
        cmd.set_is_exit(true);
        cmd.set_exit_label("Exit B");
        cmd.set_selected_exit_label("Exit B");
        cmd.set_condition_enabled(true);
        cmd.set_condition_operator(1);
        cmd.set_condition_hour(14);
        cmd.set_condition_minute(30);
        cmd.set_condition_second(45);
        cmd.set_condition_exit_label("Exit C");

        let xml = write_to_xml(|w| cmd.write_properties(w));
        let mut restored = GatewayCommand::new();
        restored.read_properties(&parse_xml(&xml)).unwrap();

        assert_eq!(restored.gateway_id(), "gw-123");
        assert!(restored.is_exit());
        assert_eq!(restored.exit_label(), "Exit B");
        assert_eq!(restored.selected_exit_label(), "Exit B");
        assert!(restored.condition_enabled());
        assert_eq!(restored.condition_operator(), 1);
        assert_eq!(restored.condition_hour(), 14);
        assert_eq!(restored.condition_minute(), 30);
        assert_eq!(restored.condition_second(), 45);
        assert_eq!(restored.condition_exit_label(), "Exit C");
    }

    #[test]
    fn effective_exit_label_condition_disabled() {
        let mut cmd = GatewayCommand::new();
        cmd.set_selected_exit_label("Exit A");
        cmd.set_condition_enabled(false);
        cmd.set_condition_exit_label("Exit B");
        assert_eq!(cmd.effective_exit_label(12 * 3600 * 1000), "Exit A");
    }

    #[test]
    fn time_clamping_hour() {
        let mut cmd = GatewayCommand::new();
        cmd.set_condition_hour(25);
        assert_eq!(cmd.condition_hour(), 23);
    }

    #[test]
    fn time_clamping_minute() {
        let mut cmd = GatewayCommand::new();
        cmd.set_condition_minute(61);
        assert_eq!(cmd.condition_minute(), 59);
    }

    #[test]
    fn time_clamping_second() {
        let mut cmd = GatewayCommand::new();
        cmd.set_condition_second(99);
        assert_eq!(cmd.condition_second(), 59);
    }

    #[test]
    fn gateway_id_changed_signal() {
        let mut cmd = GatewayCommand::new();
        cmd.set_gateway_id("test-id");
        let spy = cmd.signals.take();
        assert_eq!(spy.iter().filter(|s| **s == "gatewayIdChanged").count(), 1);
    }
}

// --------------------------------------------------------- ShellCommandTest

mod shell_command_test {
    use super::*;

    #[test]
    fn defaults_are_the_cautious_ones() {
        let cmd = ShellCommand::new();
        assert!(cmd.command_line().is_empty());
        assert!(cmd.working_directory().is_empty());
        // Both of these hold up a rundown if they are on, so neither may be on
        // until somebody asks for it.
        assert!(!cmd.trigger_on_next());
        assert!(!cmd.wait_for_finish());
        assert_eq!(cmd.timeout(), 10);
    }

    #[test]
    fn timeout_is_clamped() {
        let mut cmd = ShellCommand::new();
        // A wait with no ceiling is a client that never comes back, so there is
        // always a ceiling and always a floor.
        cmd.set_timeout(0);
        assert_eq!(cmd.timeout(), 1);
        cmd.set_timeout(-30);
        assert_eq!(cmd.timeout(), 1);
        cmd.set_timeout(999);
        assert_eq!(cmd.timeout(), 300);
        cmd.set_timeout(45);
        assert_eq!(cmd.timeout(), 45);
    }

    #[test]
    fn survives_the_round_trip() {
        let mut original = ShellCommand::new();
        original.set_command_line("\"C:/Program Files/kit/router.exe\" --take 3");
        original.set_working_directory("C:/shows/tonight");
        original.set_trigger_on_next(true);
        original.set_wait_for_finish(true);
        original.set_timeout(25);

        let pt = parse_xml(&write_to_xml(|w| original.write_properties(w)));
        let mut loaded = ShellCommand::new();
        loaded.read_properties(&pt).unwrap();

        assert_eq!(loaded.command_line(), original.command_line());
        assert_eq!(loaded.working_directory(), original.working_directory());
        assert!(loaded.trigger_on_next());
        assert!(loaded.wait_for_finish());
        assert_eq!(loaded.timeout(), 25);
    }

    #[test]
    fn an_old_rundown_loads_with_the_cautious_defaults() {
        // A rundown saved before this item existed has none of these elements.
        // Reading it must not leave a command that waits, or that runs on next.
        let xml = "<?xml version=\"1.0\"?><command><channel>1</channel></command>";
        let mut cmd = ShellCommand::new();
        cmd.read_properties(&parse_xml(xml)).unwrap();
        assert!(!cmd.trigger_on_next());
        assert!(!cmd.wait_for_finish());
        assert_eq!(cmd.timeout(), 10);
        assert!(cmd.command_line().is_empty());
    }

    // quotedPathsSplitTheWayATerminalWouldSplitThem and
    // anEmptyCommandLineYieldsNoProgram test QProcess::splitCommand, which the
    // shell command widget calls; they are ported next to that port, in
    // caspar-playout's control::tests::shell_command_test.
}

// -------------------------------------------------- CloneGroupRegistryTest

mod clone_group_registry_test {
    use super::*;

    fn two_playouts() -> HashMap<u32, Command> {
        HashMap::from([
            (1, PlayoutCommand::new().into()),
            (2, PlayoutCommand::new().into()),
        ])
    }

    #[test]
    fn register_and_sync() {
        let mut registry = CloneGroupRegistry::new();
        let mut commands = two_playouts();

        registry.register("group1", 1);
        registry.register("group1", 2);

        commands.get_mut(&1).unwrap().set_channel(5);
        registry
            .sync_from_source(&mut commands, "group1", 1)
            .unwrap();

        // cmd2 should now have channel 5 from sync.
        assert_eq!(commands[&2].channel(), 5);

        registry.unregister(&mut commands, 1);
        registry.unregister(&mut commands, 2);
    }

    #[test]
    fn sync_does_not_affect_source() {
        let mut registry = CloneGroupRegistry::new();
        let mut commands = two_playouts();

        registry.register("group1", 1);
        registry.register("group1", 2);

        commands.get_mut(&1).unwrap().set_channel(3);
        commands.get_mut(&1).unwrap().set_videolayer(7);
        registry
            .sync_from_source(&mut commands, "group1", 1)
            .unwrap();

        // Source should be unchanged.
        assert_eq!(commands[&1].channel(), 3);
        assert_eq!(commands[&1].videolayer(), 7);
        // Sibling should be synced.
        assert_eq!(commands[&2].channel(), 3);
        assert_eq!(commands[&2].videolayer(), 7);

        registry.unregister(&mut commands, 1);
        registry.unregister(&mut commands, 2);
    }

    #[test]
    fn empty_group_id_does_nothing() {
        let mut registry = CloneGroupRegistry::new();
        registry.register("", 1);
        // Should not crash, and isSyncing should be false.
        assert!(!registry.is_syncing());
        assert_eq!(registry.group_ids().count(), 0);
    }

    #[test]
    fn is_syncing_guard() {
        let registry = CloneGroupRegistry::<u32>::new();
        assert!(!registry.is_syncing());
    }

    #[test]
    fn unregister_last_two_clears_clone_group_id() {
        let mut registry = CloneGroupRegistry::new();
        let mut commands = two_playouts();

        registry.set_clone_group_id(&mut commands, 1, "grp");
        registry.set_clone_group_id(&mut commands, 2, "grp");
        registry.register("grp", 1);
        registry.register("grp", 2);

        // Unregister one — group shrinks to 1 member, should auto-dissolve.
        registry.unregister(&mut commands, 1);

        // The remaining member's cloneGroupId should be cleared.
        assert_eq!(commands[&2].clone_group_id(), "");
    }

    /// Syncing copies by reading, with signals blocked: the sibling queues
    /// nothing.
    #[test]
    fn sync_emits_nothing_on_siblings() {
        let mut registry = CloneGroupRegistry::new();
        let mut commands = two_playouts();
        registry.register("g", 1);
        registry.register("g", 2);
        commands.get_mut(&1).unwrap().set_delay(40);
        registry.sync_from_source(&mut commands, "g", 1).unwrap();
        assert_eq!(commands[&2].delay(), 40);
        assert!(commands.get_mut(&2).unwrap().take_signals().is_empty());
    }
}
