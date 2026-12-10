//! What every control item reads from `AbstractCommand`.

/// The fields every item reads from `AbstractCommand` at the moment it is
/// executed. Built from the real command by
/// `ItemBase::from(&caspar_commands::CommandBase)` ([`crate::from_commands`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ItemBase {
    /// `getChannel()`: the preview override when one is set.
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
