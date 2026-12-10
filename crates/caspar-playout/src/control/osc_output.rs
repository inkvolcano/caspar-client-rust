//! `RundownOscOutputWidget.cpp`: one OSC message to a configured output.

use super::{mark_used, trigger_execute, Context, ControlEffect, Effect, ItemBase};
use crate::effect::Scheduler;
use crate::PlayoutType;

/// The fields `OscOutputCommand` gives the widget.
#[derive(Debug, Clone, PartialEq)]
pub struct OscOutputItem {
    /// State every command or item shares.
    pub base: ItemBase,
    /// The name of an OSC output in the database.
    pub output: String,
    /// Path.
    pub path: String,
    /// Message.
    pub message: String,
    /// `"Boolean"`, `"Double"`, `"Float"`, `"Integer"` or `"String"`.
    pub message_type: String,
    /// Whether messages are sent as an OSC bundle.
    pub use_bundle: bool,
    /// Whether the item waits for the next `Next` trigger instead of firing on play.
    pub trigger_on_next: bool,
}

/// `OscOutputModel`'s address and port, as `DatabaseManager::getOscOutputByName`
/// returns them. An unknown name gives an empty address and port 0, and the
/// original sends to that regardless.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OscOutputTarget {
    /// Address.
    pub address: String,
    /// Port.
    pub port: i32,
}

/// The argument of the message, typed as the item's type says.
#[derive(Debug, Clone, PartialEq)]
pub enum OscValue {
    /// A boolean.
    Bool(bool),
    /// A 64-bit float.
    Double(f64),
    /// A 32-bit float.
    Float(f32),
    /// A 32-bit integer.
    Int(i32),
    /// A string.
    String(String),
}

/// One `OscSender::send` call.
#[derive(Debug, Clone, PartialEq)]
pub struct OscSend {
    /// Address.
    pub address: String,
    /// Port.
    pub port: i32,
    /// Path.
    pub path: String,
    /// Value.
    pub value: OscValue,
    /// Whether messages are sent as an OSC bundle.
    pub use_bundle: bool,
}

/// The message text converted as the widget converts it: `== "true"`,
/// `toDouble()`, `toFloat()`, `toInt()`, each 0 when the text is not a
/// number. `None` for a type the widget does not know, which sends nothing.
pub fn value(message_type: &str, message: &str) -> Option<OscValue> {
    Some(match message_type {
        "Boolean" => OscValue::Bool(message == "true"),
        "Double" => OscValue::Double(qtcompat::to_double(message).unwrap_or(0.0)),
        // QString::toFloat converts as toDouble and narrows; a value past the
        // float range comes back as infinity (with ok false), which is what
        // `as f32` gives too.
        "Float" => OscValue::Float(qtcompat::to_double(message).map_or(0.0, |d| d as f32)),
        "Integer" => OscValue::Int(qtcompat::to_int(message).unwrap_or(0)),
        "String" => OscValue::String(message.to_string()),
        _ => return None,
    })
}

impl OscOutputItem {
    /// `executeCommand`. A delayed play needs an output and a path.
    /// `output` is the output named by the item, looked up by the caller.
    pub fn execute(
        &self,
        kind: PlayoutType,
        ctx: &Context,
        output: &OscOutputTarget,
    ) -> Vec<Effect> {
        trigger_execute(
            &self.base,
            self.trigger_on_next,
            kind,
            || !self.output.is_empty() && !self.path.is_empty(),
            || self.execute_play(ctx, output),
            || self.execute_stop(),
        )
    }

    /// `executePlay`.
    pub fn execute_play(&self, ctx: &Context, output: &OscOutputTarget) -> Vec<Effect> {
        let mut effects = Vec::new();
        if let Some(value) = value(&self.message_type, &self.message) {
            effects.push(
                ControlEffect::Osc(OscSend {
                    address: output.address.clone(),
                    port: output.port,
                    path: self.path.clone(),
                    value,
                    use_bundle: self.use_bundle,
                })
                .into(),
            );
        }
        mark_used(ctx, &mut effects);
        effects
    }

    /// `executeStop`: only cancels the timers.
    pub fn execute_stop(&self) -> Vec<Effect> {
        vec![Effect::Cancel(Scheduler::Main)]
    }
}
