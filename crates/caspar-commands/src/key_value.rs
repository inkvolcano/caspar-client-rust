//! `Core/Models/KeyValueModel.{h,cpp}`: one row of template data or HTTP data.
//!
//! A minimal local copy: caspar-db owns `Core/Models` and this type is
//! reconciled with its copy at merge.

/// `KeyValueModel`: one key/value row of an HTTP or template data table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyValueModel {
    key: String,
    value: String,
    mode: i32,
    cycle_values: String,
}

impl KeyValueModel {
    /// `KeyValueModel(key, value)`: mode 0, no cycle values.
    pub fn new(key: &str, value: &str) -> Self {
        Self::with_mode(key, value, 0, "")
    }

    /// A row with a cycle `mode` and the `cycle_values` it cycles through.
    pub fn with_mode(key: &str, value: &str, mode: i32, cycle_values: &str) -> Self {
        KeyValueModel {
            key: key.to_string(),
            value: value.to_string(),
            mode,
            cycle_values: cycle_values.to_string(),
        }
    }

    /// The key.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The value.
    pub fn value(&self) -> &str {
        &self.value
    }

    /// The mode.
    pub fn mode(&self) -> i32 {
        self.mode
    }

    /// The cycle values.
    pub fn cycle_values(&self) -> &str {
        &self.cycle_values
    }

    /// Sets the key.
    pub fn set_key(&mut self, key: &str) {
        self.key = key.to_string();
    }

    /// Sets the value.
    pub fn set_value(&mut self, value: &str) {
        self.value = value.to_string();
    }

    /// Sets the mode.
    pub fn set_mode(&mut self, mode: i32) {
        self.mode = mode;
    }

    /// Sets the cycle values.
    pub fn set_cycle_values(&mut self, cycle_values: &str) {
        self.cycle_values = cycle_values.to_string();
    }
}

#[cfg(test)]
mod tests {
    //! src/Tests/KeyValueModelTest.cpp
    use super::*;

    #[test]
    fn construction_defaults() {
        let model = KeyValueModel::new("key1", "value1");
        assert_eq!(model.key(), "key1");
        assert_eq!(model.value(), "value1");
        assert_eq!(model.mode(), 0);
        assert_eq!(model.cycle_values(), "");
    }

    #[test]
    fn construction_all_params() {
        let model = KeyValueModel::with_mode("key2", "value2", 2, "a,b,c");
        assert_eq!(model.key(), "key2");
        assert_eq!(model.value(), "value2");
        assert_eq!(model.mode(), 2);
        assert_eq!(model.cycle_values(), "a,b,c");
    }

    #[test]
    fn setters() {
        let mut model = KeyValueModel::new("k", "v");
        model.set_key("newKey");
        model.set_value("newValue");
        model.set_mode(3);
        model.set_cycle_values("x,y");
        assert_eq!(model.key(), "newKey");
        assert_eq!(model.value(), "newValue");
        assert_eq!(model.mode(), 3);
        assert_eq!(model.cycle_values(), "x,y");
    }
}
