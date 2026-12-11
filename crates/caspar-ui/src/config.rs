//! The configuration rows the shell reads.
//!
//! In the C++ client every setting is a row in the `Configuration` table and is
//! read through `DatabaseManager::getConfigurationByName(name).getValue()`, which
//! gives an empty string for a row that does not exist. [`Config`] keeps that
//! contract so the code reading it can be ported line for line. Until `caspar-db`
//! lands it is filled from [`Config::schema_defaults`], the rows `Schema.sql`
//! writes into a new database; afterwards the binary loads it from the database
//! and writes changes back through the same names.

use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// The Configuration table, as name/value rows.
pub struct Config {
    values: BTreeMap<String, String>,
}

impl Config {
    /// No rows.
    pub fn new() -> Self {
        Self::default()
    }

    /// `getConfigurationByName(name).getValue()`: empty when the row is missing.
    pub fn get(&self, name: &str) -> &str {
        self.values.get(name).map_or("", String::as_str)
    }

    /// `updateConfiguration(ConfigurationModel(0, name, value))`.
    pub fn set(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.values.insert(name.into(), value.into());
    }

    /// Every row, by name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.values.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// The rows whose name starts with `prefix`, by name, without walking
    /// the others.
    pub fn with_prefix<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.values
            .range::<str, _>((
                std::ops::Bound::Included(prefix),
                std::ops::Bound::Unbounded,
            ))
            .take_while(move |(k, _)| k.starts_with(prefix))
            .map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// The rows of `src/Core/Sql/Schema.sql` the shell reads, with the values a
    /// new database starts with.
    pub fn schema_defaults() -> Self {
        let mut config = Self::new();
        for (name, value) in [
            ("FontSize", "12"),
            ("StartFullscreen", "false"),
            ("Theme", "Flat"),
            ("ShowPreviewBorder", "true"),
            ("ShowChannelHeaders", "true"),
            // OscTimeWidget: a rundown row shows no in and out points.
            ("DisableInAndOutPoints", "true"),
            // ... and counts a playing clip's time down.
            ("ReverseOscTime", "true"),
            ("LayoutColumnOrder", "panel1,mainwindow,panel2"),
            ("LayoutPanel1", "AudioLevels,Library,StatusBar"),
            (
                "LayoutPanel2",
                "Clock,ServerStatus,Activity,TriggerBanks,HttpLog,Inspector",
            ),
            ("LayoutPanel3", ""),
            ("LayoutPanel4", ""),
            ("PanelSizeMode_AudioLevels", "fixed"),
            ("PanelSizeMode_Preview", "resizable"),
            ("PanelSizeMode_Library", "expanding"),
            ("PanelSizeMode_Inspector", "expanding"),
            ("PanelSizeMode_ServerStatus", "fixed"),
            ("PanelSizeMode_Activity", "expanding"),
            ("PanelSizeMode_TriggerBanks", "fixed"),
            ("PanelSizeMode_Live", "resizable"),
            ("PanelSizeMode_NDI", "resizable"),
            ("PanelSizeMode_Performance", "fixed"),
            ("PanelSizeMode_HttpLog", "fixed"),
            ("PanelSizeMode_Clock", "fixed"),
            ("PanelSizeMode_StatusBar", "fixed"),
        ] {
            config.set(name, value);
        }
        for (name, value) in crate::shortcuts::hotkeys::schema_rows() {
            config.set(name, value);
        }
        config
    }
}

impl<K: Into<String>, V: Into<String>> FromIterator<(K, V)> for Config {
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        let mut config = Self::new();
        for (k, v) in iter {
            config.set(k, v);
        }
        config
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_row_reads_as_empty() {
        let config = Config::new();
        assert_eq!(config.get("Theme"), "");
    }

    #[test]
    fn a_new_database_uses_the_flat_theme_and_three_columns() {
        let config = Config::schema_defaults();
        assert_eq!(config.get("Theme"), "Flat");
        assert_eq!(config.get("FontSize"), "12");
        assert_eq!(config.get("LayoutColumnOrder"), "panel1,mainwindow,panel2");
    }
}
