//! Stand-ins for interfaces other ports own, reconciled at merge.

/// The fields every item reads from `AbstractCommand` (caspar-core, item 8,
/// `src/Core/Commands/AbstractCommand`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ItemBase {
    /// Channel on the server.
    pub channel: i32,
    /// Video layer on the channel.
    pub videolayer: i32,
    /// In the unit of the `DelayType` setting. Negative means "never": the
    /// widget returns before scheduling anything.
    pub delay: i32,
    /// In the unit of the `DurationUnit` setting. 0 means "until stopped".
    pub duration: i32,
    /// Whether the item is skipped when the rundown plays.
    pub disabled: bool,
}
