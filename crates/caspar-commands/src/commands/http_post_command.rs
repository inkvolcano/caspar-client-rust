//! `Core/Commands/HttpPostCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `HttpPostCommand`: the settings of an HTTP POST item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct HttpPostCommand {
    pub(crate) base: CommandBase,
    url: String,
    trigger_on_next: bool,
    models: Vec<KeyValueModel>,
}

impl Default for HttpPostCommand {
    fn default() -> Self {
        HttpPostCommand {
            base: CommandBase::default(),
            url: defaults::http::DEFAULT_URL.to_string(),
            trigger_on_next: defaults::http::DEFAULT_TRIGGER_ON_NEXT,
            models: Vec::new(),
        }
    }
}

impl HttpPostCommand {
    /// Creates a `HttpPostCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The URL.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn trigger_on_next(&self) -> bool {
        self.trigger_on_next
    }

    /// The key/value rows sent with the request.
    pub fn http_data_models(&self) -> &[KeyValueModel] {
        &self.models
    }

    /// Sets the URL.
    pub fn set_url(&mut self, value: &str) {
        self.url = value.to_string();
        self.base.signals.emit("urlChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets the key/value rows sent with the request.
    pub fn set_http_data_models(&mut self, value: Vec<KeyValueModel>) {
        self.models = value;
        self.base.signals.emit("httpDataChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// Sets whether the item waits for the next `Next` trigger instead of firing on play.
    pub fn set_trigger_on_next(&mut self, value: bool) {
        self.trigger_on_next = value;
        self.base.signals.emit("triggerOnNextChanged");
        self.base.signals.emit("propertyChanged");
    }

    /// `getHttpData`: the rows as query items, in order.
    pub fn http_data(&self) -> Vec<(String, String)> {
        self.models
            .iter()
            .map(|m| (m.key().to_string(), m.value().to_string()))
            .collect()
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        self.set_url(&pt.get_str("url", defaults::http::DEFAULT_URL));
        self.set_trigger_on_next(
            pt.get_bool("triggeronnext", defaults::http::DEFAULT_TRIGGER_ON_NEXT),
        );
        // Read in place of the rows already there (nick's decision Q2a; the
        // original appends, so a clone-group sync repeated them, known issue
        // 29). Every child counts whatever its name. A source with no rows
        // writes no `httpdata`, so the clear also empties a synced sibling.
        self.models.clear();
        if let Some(data) = pt.child("httpdata") {
            for (_, value) in &data.children {
                self.models.push(KeyValueModel::new(
                    &value.get_str("key", ""),
                    &value.get_str("value", ""),
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("url", &self.url);
        writer.write_text_element("triggeronnext", text::bool_text(self.trigger_on_next));
        if !self.models.is_empty() {
            writer.write_start_element("httpdata");
            for model in &self.models {
                writer.write_start_element("componentdata");
                writer.write_text_element("key", model.key());
                writer.write_text_element("value", model.value());
                writer.write_end_element();
            }
            writer.write_end_element();
        }
    }
}
