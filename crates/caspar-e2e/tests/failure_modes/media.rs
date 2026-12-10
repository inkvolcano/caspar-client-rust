//! Media a rundown points at that is not there. The original
//! (`RundownTreeWidget::checkMissingMedia`, `MissingMediaScanner`) marks each
//! such row with a warning whose tooltip says why (`MediaCheck::explain`) and
//! puts one line on the status bar; nothing is logged and nothing stops the
//! rundown from opening or playing. The texts below are the original's.

use caspar_panel_rundown::markers::{apply_scan, scan, MediaSources};
use caspar_panel_rundown::model::RundownItem;

/// A server with a Library that has "AMB" and a media folder that has
/// "CG1080i50.mov" and nothing else.
struct Sources;

impl MediaSources for Sources {
    fn enabled(&self) -> bool {
        true
    }
    fn library(&self) -> Vec<(String, String)> {
        vec![("AMB".into(), "Studio A".into())]
    }
    fn device_paths(&self, _: &str) -> (String, String) {
        ("/media".into(), "/templates".into())
    }
    fn is_dir(&self, path: &str) -> bool {
        path == "/media" || path == "/templates"
    }
    fn exists(&self, path: &str) -> bool {
        path == "/media/CG1080i50.mov"
    }
}

fn movie(id: u64, name: &str) -> RundownItem {
    let mut item = RundownItem::new(id, "MOVIE", name);
    item.name = name.to_string();
    item.device = "Studio A".to_string();
    item
}

#[test]
fn missing_media_is_marked_and_counted_as_the_original() {
    let mut items = vec![
        movie(1, "AMB"),
        movie(2, "INTERVIEW_TAKE2"),
        movie(3, "CG1080i50"),
    ];
    let result = scan(&items, &Sources);
    apply_scan(&mut items, &result);

    assert_eq!((result.checked, result.missing), (3, 1));
    assert_eq!(
        result.status_text().as_deref(),
        Some("1 of 3 items point at media that was not found - hover a warning mark to see why")
    );
    assert_eq!(items[0].missing_media, None);
    assert_eq!(
        items[1].missing_media.as_deref(),
        Some("\"INTERVIEW_TAKE2\" was not found.\n\nIt is not in the server's library, and no file of that name is under the configured path.")
    );
    assert_eq!(items[2].missing_media, None);
}

#[test]
fn nothing_is_said_when_nothing_is_missing() {
    let result = scan(&[movie(1, "AMB")], &Sources);
    assert_eq!(result.status_text(), None);
}

#[test]
fn one_item_checked_is_said_in_the_singular() {
    let result = scan(&[movie(1, "GONE")], &Sources);
    assert_eq!(
        result.status_text().as_deref(),
        Some("1 of 1 item point at media that was not found - hover a warning mark to see why")
    );
}
