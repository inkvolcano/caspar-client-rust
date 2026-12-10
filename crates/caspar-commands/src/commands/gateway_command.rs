//! `Core/Commands/GatewayCommand.{h,cpp}`.

#[allow(unused_imports)]
use crate::prelude::*;

/// `GatewayCommand`: the settings of a gateway item in a rundown.
#[derive(Debug, Clone, PartialEq)]
pub struct GatewayCommand {
    pub(crate) base: CommandBase,
    gateway_id: String,
    is_exit: bool,
    exit_label: String,
    selected_exit_label: String,
    condition_enabled: bool,
    condition_operator: i32,
    condition_hour: i32,
    condition_minute: i32,
    condition_second: i32,
    condition_exit_label: String,
}

impl Default for GatewayCommand {
    fn default() -> Self {
        GatewayCommand {
            base: CommandBase::default(),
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

impl GatewayCommand {
    /// Creates a `GatewayCommand` with the original's defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// The gateway id.
    pub fn gateway_id(&self) -> &str {
        &self.gateway_id
    }

    /// Whether this gateway is an exit.
    pub fn is_exit(&self) -> bool {
        self.is_exit
    }

    /// The label of the exit.
    pub fn exit_label(&self) -> &str {
        &self.exit_label
    }

    /// The label of the exit currently selected.
    pub fn selected_exit_label(&self) -> &str {
        &self.selected_exit_label
    }

    /// Whether the time condition is on.
    pub fn condition_enabled(&self) -> bool {
        self.condition_enabled
    }

    /// The comparison of the time condition.
    pub fn condition_operator(&self) -> i32 {
        self.condition_operator
    }

    /// The hour of the time condition.
    pub fn condition_hour(&self) -> i32 {
        self.condition_hour
    }

    /// The minute of the time condition.
    pub fn condition_minute(&self) -> i32 {
        self.condition_minute
    }

    /// The second of the time condition.
    pub fn condition_second(&self) -> i32 {
        self.condition_second
    }

    /// The exit taken when the time condition holds.
    pub fn condition_exit_label(&self) -> &str {
        &self.condition_exit_label
    }

    /// Sets the gateway id.
    pub fn set_gateway_id(&mut self, value: &str) {
        self.gateway_id = value.to_string();
        self.base.signals.emit("gatewayIdChanged");
    }

    /// Sets whether this gateway is an exit.
    pub fn set_is_exit(&mut self, value: bool) {
        self.is_exit = value;
        self.base.signals.emit("isExitChanged");
    }

    /// Sets the label of the exit.
    pub fn set_exit_label(&mut self, value: &str) {
        self.exit_label = value.to_string();
        self.base.signals.emit("exitLabelChanged");
    }

    /// Sets the label of the exit currently selected.
    pub fn set_selected_exit_label(&mut self, value: &str) {
        self.selected_exit_label = value.to_string();
        self.base.signals.emit("selectedExitLabelChanged");
    }

    /// Sets whether the time condition is on.
    pub fn set_condition_enabled(&mut self, value: bool) {
        self.condition_enabled = value;
        self.base.signals.emit("conditionEnabledChanged");
    }

    /// Sets the comparison of the time condition.
    pub fn set_condition_operator(&mut self, value: i32) {
        self.condition_operator = value;
        self.base.signals.emit("conditionOperatorChanged");
    }

    /// Sets the hour of the time condition.
    pub fn set_condition_hour(&mut self, value: i32) {
        self.condition_hour = qt::bound(0, value, 23);
        self.base.signals.emit("conditionHourChanged");
    }

    /// Sets the minute of the time condition.
    pub fn set_condition_minute(&mut self, value: i32) {
        self.condition_minute = qt::bound(0, value, 59);
        self.base.signals.emit("conditionMinuteChanged");
    }

    /// Sets the second of the time condition.
    pub fn set_condition_second(&mut self, value: i32) {
        self.condition_second = qt::bound(0, value, 59);
        self.base.signals.emit("conditionSecondChanged");
    }

    /// Sets the exit taken when the time condition holds.
    pub fn set_condition_exit_label(&mut self, value: &str) {
        self.condition_exit_label = value.to_string();
        self.base.signals.emit("conditionExitLabelChanged");
    }

    /// `getEffectiveExitLabel` at the time of day `now` (hour, minute,
    /// second): the condition's exit when its test holds, else the selected
    /// one. Operators: 0 after, 1 before, 2 at or after, 3 at or before,
    /// 4 at exactly.
    pub fn effective_exit_label(&self, now: (u32, u32, u32)) -> &str {
        if !self.condition_enabled || self.condition_exit_label.is_empty() {
            return &self.selected_exit_label;
        }
        let condition = (
            self.condition_hour as u32,
            self.condition_minute as u32,
            self.condition_second as u32,
        );
        let result = match self.condition_operator {
            0 => now > condition,
            1 => now < condition,
            2 => now >= condition,
            3 => now <= condition,
            4 => now == condition,
            _ => false,
        };
        if result {
            &self.condition_exit_label
        } else {
            &self.selected_exit_label
        }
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
        writer.write_text_element("gatewayid", &self.gateway_id);
        writer.write_text_element("isexit", qt::bool_text(self.is_exit));
        writer.write_text_element("exitlabel", &self.exit_label);
        writer.write_text_element("selectedexitlabel", &self.selected_exit_label);
        writer.write_text_element("conditionenabled", qt::bool_text(self.condition_enabled));
        writer.write_text_element(
            "conditionoperator",
            &qt::number_i32(self.condition_operator),
        );
        writer.write_text_element("conditionhour", &qt::number_i32(self.condition_hour));
        writer.write_text_element("conditionminute", &qt::number_i32(self.condition_minute));
        writer.write_text_element("conditionsecond", &qt::number_i32(self.condition_second));
        writer.write_text_element("conditionexitlabel", &self.condition_exit_label);
    }
}
