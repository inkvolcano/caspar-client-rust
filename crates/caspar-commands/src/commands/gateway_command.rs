//! `Core/Commands/GatewayCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// The gateway fields, as the rundown reads and writes them. Rundown logic
/// (`caspar-rundown`) works on this struct directly; the setters of
/// [`GatewayCommand`] are what the Inspector uses, and are the ones that emit
/// signals and bound the condition time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayProps {
    /// Gateway id.
    pub gateway_id: String,
    /// Whether this gateway is an exit.
    pub is_exit: bool,
    /// Label of the exit.
    pub exit_label: String,
    /// Label of the exit currently selected.
    pub selected_exit_label: String,
    /// Whether the time condition is on.
    pub condition_enabled: bool,
    /// 0 after, 1 before, 2 at or after, 3 at or before, 4 equals.
    pub condition_operator: i32,
    /// Hour of the time condition.
    pub condition_hour: i32,
    /// Minute of the time condition.
    pub condition_minute: i32,
    /// Second of the time condition.
    pub condition_second: i32,
    /// Exit taken when the time condition holds.
    pub condition_exit_label: String,
}

impl Default for GatewayProps {
    fn default() -> Self {
        GatewayProps {
            gateway_id: String::new(),
            is_exit: false,
            exit_label: "Exit A".to_string(),
            selected_exit_label: "Exit A".to_string(),
            condition_enabled: false,
            condition_operator: 0,
            condition_hour: 0,
            condition_minute: 0,
            condition_second: 0,
            condition_exit_label: String::new(),
        }
    }
}

impl GatewayProps {
    /// `GatewayCommand::getEffectiveExitLabel`, with the clock handed in:
    /// `now_ms` is milliseconds since local midnight, as `QTime` counts them.
    ///
    /// The condition's exit when the condition is enabled, names an exit and
    /// holds; otherwise the selected exit. A condition time that is not a time
    /// of day (25:00:00) never holds. "Equals" compares hour, minute and
    /// second; the other four compare instants, so "after 12:00:00" holds from
    /// one millisecond past noon.
    pub fn effective_exit_label(&self, now_ms: u32) -> &str {
        if !self.condition_enabled || self.condition_exit_label.is_empty() {
            return &self.selected_exit_label;
        }
        let valid = (0..24).contains(&self.condition_hour)
            && (0..60).contains(&self.condition_minute)
            && (0..60).contains(&self.condition_second);
        if !valid {
            return &self.selected_exit_label;
        }
        let at_seconds = (self.condition_hour * 3600
            + self.condition_minute * 60
            + self.condition_second) as u32;
        let at_ms = at_seconds * 1000;
        let holds = match self.condition_operator {
            0 => now_ms > at_ms,
            1 => now_ms < at_ms,
            2 => now_ms >= at_ms,
            3 => now_ms <= at_ms,
            4 => now_ms / 1000 == at_seconds,
            _ => false,
        };
        if holds {
            &self.condition_exit_label
        } else {
            &self.selected_exit_label
        }
    }
}

/// `GatewayCommand`: the settings of a gateway item in a rundown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GatewayCommand {
    pub(crate) base: CommandBase,
    props: GatewayProps,
}

impl GatewayCommand {
    /// Creates a `GatewayCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The gateway id.
    pub fn gateway_id(&self) -> &str {
        &self.props.gateway_id
    }

    /// Whether this gateway is an exit.
    pub fn is_exit(&self) -> bool {
        self.props.is_exit
    }

    /// The label of the exit.
    pub fn exit_label(&self) -> &str {
        &self.props.exit_label
    }

    /// The label of the exit currently selected.
    pub fn selected_exit_label(&self) -> &str {
        &self.props.selected_exit_label
    }

    /// Whether the time condition is on.
    pub fn condition_enabled(&self) -> bool {
        self.props.condition_enabled
    }

    /// The comparison of the time condition.
    pub fn condition_operator(&self) -> i32 {
        self.props.condition_operator
    }

    /// The hour of the time condition.
    pub fn condition_hour(&self) -> i32 {
        self.props.condition_hour
    }

    /// The minute of the time condition.
    pub fn condition_minute(&self) -> i32 {
        self.props.condition_minute
    }

    /// The second of the time condition.
    pub fn condition_second(&self) -> i32 {
        self.props.condition_second
    }

    /// The exit taken when the time condition holds.
    pub fn condition_exit_label(&self) -> &str {
        &self.props.condition_exit_label
    }

    /// Sets the gateway id.
    pub fn set_gateway_id(&mut self, value: &str) {
        self.props.gateway_id = value.to_string();
        self.base.signals.emit("gatewayIdChanged");
    }

    /// Sets whether this gateway is an exit.
    pub fn set_is_exit(&mut self, value: bool) {
        self.props.is_exit = value;
        self.base.signals.emit("isExitChanged");
    }

    /// Sets the label of the exit.
    pub fn set_exit_label(&mut self, value: &str) {
        self.props.exit_label = value.to_string();
        self.base.signals.emit("exitLabelChanged");
    }

    /// Sets the label of the exit currently selected.
    pub fn set_selected_exit_label(&mut self, value: &str) {
        self.props.selected_exit_label = value.to_string();
        self.base.signals.emit("selectedExitLabelChanged");
    }

    /// Sets whether the time condition is on.
    pub fn set_condition_enabled(&mut self, value: bool) {
        self.props.condition_enabled = value;
        self.base.signals.emit("conditionEnabledChanged");
    }

    /// Sets the comparison of the time condition.
    pub fn set_condition_operator(&mut self, value: i32) {
        self.props.condition_operator = value;
        self.base.signals.emit("conditionOperatorChanged");
    }

    /// Sets the hour of the time condition.
    pub fn set_condition_hour(&mut self, value: i32) {
        self.props.condition_hour = qt::bound(0, value, 23);
        self.base.signals.emit("conditionHourChanged");
    }

    /// Sets the minute of the time condition.
    pub fn set_condition_minute(&mut self, value: i32) {
        self.props.condition_minute = qt::bound(0, value, 59);
        self.base.signals.emit("conditionMinuteChanged");
    }

    /// Sets the second of the time condition.
    pub fn set_condition_second(&mut self, value: i32) {
        self.props.condition_second = qt::bound(0, value, 59);
        self.base.signals.emit("conditionSecondChanged");
    }

    /// Sets the exit taken when the time condition holds.
    pub fn set_condition_exit_label(&mut self, value: &str) {
        self.props.condition_exit_label = value.to_string();
        self.base.signals.emit("conditionExitLabelChanged");
    }

    /// The gateway fields as one value.
    pub fn props(&self) -> &GatewayProps {
        &self.props
    }

    /// The gateway fields, for the rundown's own bookkeeping (pairing an
    /// entrance with a new exit). Emits nothing, like the widget code that
    /// did this before the row had listeners.
    pub fn props_mut(&mut self) -> &mut GatewayProps {
        &mut self.props
    }

    /// `getEffectiveExitLabel` at `now_ms` milliseconds since local midnight;
    /// see [`GatewayProps::effective_exit_label`].
    pub fn effective_exit_label(&self, now_ms: u32) -> &str {
        self.props.effective_exit_label(now_ms)
    }

    pub(crate) fn read_own(&mut self, pt: &Ptree) -> Result<(), PtreeError> {
        if pt.count("gatewayid") > 0 {
            self.set_gateway_id(&pt.try_str("gatewayid")?);
        }
        if pt.count("isexit") > 0 {
            self.set_is_exit(pt.try_bool("isexit")?);
        }
        if pt.count("exitlabel") > 0 {
            self.set_exit_label(&pt.try_str("exitlabel")?);
        }
        if pt.count("selectedexitlabel") > 0 {
            self.set_selected_exit_label(&pt.try_str("selectedexitlabel")?);
        }
        if pt.count("conditionenabled") > 0 {
            self.set_condition_enabled(pt.try_bool("conditionenabled")?);
        }
        if pt.count("conditionoperator") > 0 {
            self.set_condition_operator(pt.try_i32("conditionoperator")?);
        }
        if pt.count("conditionhour") > 0 {
            self.set_condition_hour(pt.try_i32("conditionhour")?);
        }
        if pt.count("conditionminute") > 0 {
            self.set_condition_minute(pt.try_i32("conditionminute")?);
        }
        if pt.count("conditionsecond") > 0 {
            self.set_condition_second(pt.try_i32("conditionsecond")?);
        }
        if pt.count("conditionexitlabel") > 0 {
            self.set_condition_exit_label(&pt.try_str("conditionexitlabel")?);
        }
        Ok(())
    }

    pub(crate) fn write_own(&self, writer: &mut XmlWriter) {
        writer.write_text_element("gatewayid", &self.props.gateway_id);
        writer.write_text_element("isexit", qt::bool_text(self.props.is_exit));
        writer.write_text_element("exitlabel", &self.props.exit_label);
        writer.write_text_element("selectedexitlabel", &self.props.selected_exit_label);
        writer.write_text_element(
            "conditionenabled",
            qt::bool_text(self.props.condition_enabled),
        );
        writer.write_text_element(
            "conditionoperator",
            &qt::number_i32(self.props.condition_operator),
        );
        writer.write_text_element("conditionhour", &qt::number_i32(self.props.condition_hour));
        writer.write_text_element(
            "conditionminute",
            &qt::number_i32(self.props.condition_minute),
        );
        writer.write_text_element(
            "conditionsecond",
            &qt::number_i32(self.props.condition_second),
        );
        writer.write_text_element("conditionexitlabel", &self.props.condition_exit_label);
    }
}
