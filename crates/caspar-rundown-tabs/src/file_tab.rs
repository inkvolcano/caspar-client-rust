//! A tab of real commands as the file layer (`caspar-rundown-io`) sees it:
//! File > Open, Save, auto-save and recovery read and write through this.

use caspar_commands::Command;
use caspar_common::rundown_timing::hard_out_in;

use crate::tab::Tab;

impl caspar_rundown_io::Tab for Tab<Command> {
    fn top_level_count(&self) -> usize {
        self.rundown.tree().top_level().len()
    }

    /// `serialiseRundown`: the rows, the rundown's remote triggering switch
    /// and the timing bar's hard out.
    fn serialise(&self) -> Vec<u8> {
        self.rundown
            .save_xml(self.rundown.allow_remote_triggering(), &self.hard_out)
    }

    /// `openRundown` after the file was read: `pasteXml(data, false, true)`,
    /// the hard out, then the first row is made current. The rundown's
    /// effects stay on it for the next [`Workspace::pump`](crate::Workspace::pump).
    fn serialiser(&self) -> Option<caspar_rundown_io::Serialiser> {
        Some(Box::new(self.rundown.save_xml_later(
            self.rundown.allow_remote_triggering(),
            &self.hard_out,
        )))
    }

    fn paste(&mut self, xml: &str) -> Result<(), String> {
        let result = self.rundown.open_xml(xml);
        self.hard_out = hard_out_in(xml);
        self.select_first();
        if let Err(reason) = &result {
            self.parse_error = reason.clone();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use caspar_rundown_io::Tab as FileTab;

    use crate::clipboard::MemoryClipboard;
    use crate::{CommandCodec, Workspace};

    const SAVED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<items>
    <allowremotetriggering>true</allowremotetriggering>
    <hardout>21:00:00</hardout>
    <item>
        <type>MOVIE</type>
        <devicename>Local</devicename>
        <label>Bumper</label>
        <name>AMB</name>
    </item>
    <item>
        <type>STILL</type>
        <devicename>Local</devicename>
        <label>Card</label>
        <name>CARD</name>
    </item>
</items>
"#;

    #[test]
    fn a_saved_rundown_opens_and_saves_back_with_its_hard_out() {
        let mut workspace = Workspace::new(
            Box::new(CommandCodec),
            Box::new(MemoryClipboard::new()),
            Default::default(),
        );
        let id = workspace.active_tab().unwrap();
        let tab = workspace.tab_mut(id).unwrap();
        assert_eq!(tab.top_level_count(), 0);
        tab.paste(SAVED).unwrap();
        // The document's remote triggering switch reaches the rundown when
        // the workspace next looks at what its rundowns did.
        workspace.pump(&crate::testkit::TestHost);
        let tab = workspace.tab_mut(id).unwrap();
        assert_eq!(tab.top_level_count(), 2);
        assert_eq!(tab.hard_out, "21:00:00");
        assert!(tab.rundown.allow_remote_triggering());
        // The first row is current after opening.
        let first = tab.rundown.tree().top_level()[0];
        assert_eq!(tab.rundown.current(), Some(first));

        let saved = String::from_utf8(FileTab::serialise(tab)).unwrap();
        assert!(saved.contains("<hardout>21:00:00</hardout>"), "{saved}");
        assert!(saved.contains("<allowremotetriggering>true</allowremotetriggering>"));

        // What was saved opens to the same rows in another tab.
        let mut again = Workspace::new(
            Box::new(CommandCodec),
            Box::new(MemoryClipboard::new()),
            Default::default(),
        );
        let other = again.active_tab().unwrap();
        again.tab_mut(other).unwrap().paste(&saved).unwrap();
        again.pump(&crate::testkit::TestHost);
        let resaved = FileTab::serialise(again.tab(other).unwrap());
        assert_eq!(String::from_utf8(resaved).unwrap(), saved);
    }

    #[test]
    fn text_that_is_not_a_rundown_is_refused_with_the_reason() {
        let mut workspace = Workspace::new(
            Box::new(CommandCodec),
            Box::new(MemoryClipboard::new()),
            Default::default(),
        );
        let id = workspace.active_tab().unwrap();
        let tab = workspace.tab_mut(id).unwrap();
        let reason = tab.paste("not a rundown").unwrap_err();
        assert_eq!(tab.last_parse_error(), reason);
        assert_eq!(tab.top_level_count(), 0);
    }
}
