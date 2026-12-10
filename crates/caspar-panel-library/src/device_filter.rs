//! `DeviceFilterWidget`: which servers the Library lists.
//!
//! A drop-down of check boxes. The first entry, "All", is special: choosing it
//! unchecks every server; choosing a server unchecks "All"; unchecking the last
//! server checks "All" again. The closed box shows the checked names joined by
//! commas.
//!
//! Two behaviours are the original's and kept:
//!
//! * A server that connects is added unchecked, so it is not listed until the
//!   operator picks it, unless "All" is on.
//! * When any server is removed the list is rebuilt with "All" *and every
//!   server* checked, and the text in the box is cleared until the next pick.

use crate::view_model::DeviceModel;

#[derive(Debug, Clone, PartialEq)]
/// The server filter box: "All" plus one checkable entry per server.
pub struct DeviceFilter {
    /// `(text, checked)`; entry 0 is "All".
    items: Vec<(String, bool)>,
    /// What the closed box shows.
    text: String,
    /// The orange border shown while a specific server is picked.
    highlighted: bool,
}

impl Default for DeviceFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceFilter {
    /// A filter with only "All", checked.
    pub fn new() -> Self {
        DeviceFilter {
            items: vec![("All".to_string(), true)],
            text: "All".to_string(),
            highlighted: false,
        }
    }

    /// The entries as (text, checked); entry 0 is "All".
    pub fn items(&self) -> &[(String, bool)] {
        &self.items
    }

    /// What the closed box shows.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether a specific server is picked (the orange border).
    pub fn highlighted(&self) -> bool {
        self.highlighted
    }

    /// `getDeviceFilter()`: the addresses of the checked servers, or none when
    /// only "All" is checked. A name no longer known to the device manager is
    /// skipped (the original would dereference a null model).
    pub fn device_filter(&self, lookup: impl Fn(&str) -> Option<DeviceModel>) -> Vec<String> {
        self.items
            .iter()
            .skip(1)
            .filter(|(_, checked)| *checked)
            .filter_map(|(name, _)| lookup(name).map(|d| d.address))
            .collect()
    }

    /// `itemPressed`. The caller then refreshes every list.
    pub fn press(&mut self, index: usize) {
        if index >= self.items.len() {
            return;
        }

        if index == 0 {
            if self.items.len() > 1 {
                self.items[0].1 = true;
                for item in self.items.iter_mut().skip(1) {
                    item.1 = false;
                }
            }
            self.highlighted = false;
        } else {
            self.items[0].1 = false;
            self.items[index].1 = !self.items[index].1;
            self.highlighted = true;
        }

        if !self.items.iter().skip(1).any(|(_, checked)| *checked) {
            self.items[0].1 = true;
            self.highlighted = false;
        }

        self.text = self
            .items
            .iter()
            .filter(|(_, checked)| *checked)
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(",");
    }

    /// `deviceRemoved()`: rebuilt from the remaining devices, all checked.
    pub fn device_removed(&mut self, devices: &[DeviceModel]) {
        self.items.clear();
        self.text.clear();
        self.items.push(("All".to_string(), true));
        for device in devices {
            self.items.push((device.name.clone(), true));
        }
    }

    /// `deviceAdded()`: a connected server joins unchecked; shadow servers do not join.
    pub fn device_added(&mut self, device: Option<&DeviceModel>) {
        let Some(device) = device else { return };
        if device.shadow == "Yes" {
            return;
        }
        self.items.push((device.name.clone(), false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, address: &str, shadow: bool) -> DeviceModel {
        DeviceModel {
            name: name.into(),
            address: address.into(),
            shadow: if shadow { "Yes" } else { "No" }.into(),
            ..DeviceModel::default()
        }
    }

    fn lookup(name: &str) -> Option<DeviceModel> {
        match name {
            "A" => Some(device("A", "10.0.0.1", false)),
            "B" => Some(device("B", "10.0.0.2", false)),
            _ => None,
        }
    }

    fn with_two() -> DeviceFilter {
        let mut filter = DeviceFilter::new();
        filter.device_added(Some(&device("A", "10.0.0.1", false)));
        filter.device_added(Some(&device("B", "10.0.0.2", false)));
        filter
    }

    #[test]
    fn it_starts_with_all() {
        let filter = DeviceFilter::new();
        assert_eq!(filter.text(), "All");
        assert!(filter.device_filter(lookup).is_empty());
    }

    // difference: panel-library/when-any-server-removed-device-filter
    #[test]
    fn a_connected_server_joins_unchecked_and_a_shadow_does_not_join() {
        let mut filter = with_two();
        filter.device_added(Some(&device("Backup", "10.0.0.9", true)));
        filter.device_added(None);
        assert_eq!(
            filter.items(),
            [
                ("All".into(), true),
                ("A".into(), false),
                ("B".into(), false)
            ]
        );
        assert!(filter.device_filter(lookup).is_empty());
    }

    #[test]
    fn picking_a_server_unchecks_all() {
        let mut filter = with_two();
        filter.press(2);
        assert_eq!(filter.text(), "B");
        assert!(filter.highlighted());
        assert_eq!(filter.device_filter(lookup), ["10.0.0.2"]);

        filter.press(1);
        assert_eq!(filter.text(), "A,B");
        assert_eq!(filter.device_filter(lookup), ["10.0.0.1", "10.0.0.2"]);
    }

    #[test]
    fn unchecking_the_last_server_checks_all_again() {
        let mut filter = with_two();
        filter.press(1);
        filter.press(1);
        assert_eq!(filter.text(), "All");
        assert!(!filter.highlighted());
        assert!(filter.device_filter(lookup).is_empty());
    }

    #[test]
    fn picking_all_clears_the_servers() {
        let mut filter = with_two();
        filter.press(1);
        filter.press(2);
        filter.press(0);
        assert_eq!(filter.text(), "All");
        assert!(!filter.highlighted());
        assert!(filter.device_filter(lookup).is_empty());
    }

    #[test]
    fn all_cannot_be_unchecked_by_picking_it_again() {
        let mut filter = with_two();
        filter.press(0);
        assert_eq!(filter.items()[0], ("All".into(), true));
    }

    #[test]
    fn all_alone_stays_checked() {
        let mut filter = DeviceFilter::new();
        filter.press(0);
        assert_eq!(filter.text(), "All");
    }

    // difference: panel-library/when-any-server-removed-device-filter
    #[test]
    fn a_removal_rebuilds_with_everything_checked_and_clears_the_text() {
        let mut filter = with_two();
        filter.press(1);
        filter.device_removed(&[device("B", "10.0.0.2", false)]);
        assert_eq!(filter.items(), [("All".into(), true), ("B".into(), true)]);
        assert_eq!(filter.text(), "");
        assert_eq!(filter.device_filter(lookup), ["10.0.0.2"]);
    }

    // difference: panel-library/device-filter-name-device-manager-no
    #[test]
    fn an_unknown_name_is_skipped() {
        let mut filter = DeviceFilter::new();
        filter.device_added(Some(&device("Gone", "10.0.0.5", false)));
        filter.press(1);
        assert!(filter.device_filter(lookup).is_empty());
    }
}
