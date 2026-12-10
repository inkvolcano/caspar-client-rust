//! The timing Qt gives the C++ client's widgets, as the user sees it (work
//! item 388): when a tooltip comes and goes, how long a submenu waits, how
//! fast the text cursor blinks.
//!
//! Every number here is Qt 6.4's own, read from its source (the file and the
//! style hint are named on each constant). The client sets none of them
//! itself and has no `QToolTip`, `setEffectEnabled` or style-hint overrides,
//! so the platform's defaults are what an operator sees. The stylesheets
//! (Flat, Curve, Light) set no timing either.
//!
//! [`TooltipClock`] is `QApplication`'s tooltip timers and `QTipLabel`'s
//! expiry as a plain state machine, so the window can gate egui's tooltips
//! by it (caspar-ui `qt_timing`). docs/parity/visible-timing.md has the
//! measurements of both clients on video.

/// `QCommonStyle` `SH_ToolTip_WakeUpDelay`: the pointer rests this long on a
/// widget before its tooltip shows (`qcommonstyle.cpp`). Fusion, Windows and
/// macOS styles keep it.
pub const TOOLTIP_WAKE_UP_MS: u32 = 700;

/// While the tooltip timers are "awake" (a tooltip showed less than
/// [`TOOLTIP_FALL_ASLEEP_MS`] ago), the next one waits only this long:
/// `toolTipWakeUp.start(toolTipFallAsleep.isActive() ? 20 : wakeDelay)` in
/// `QApplication::notify`.
pub const TOOLTIP_AWAKE_WAKE_UP_MS: u32 = 20;

/// `QCommonStyle` `SH_ToolTip_FallAsleepDelay`, started each time a tooltip
/// is shown (or shown again after the pointer rested).
pub const TOOLTIP_FALL_ASLEEP_MS: u32 = 2000;

/// `QTipLabel::hideTip`: after the pointer leaves the widget the tip stays
/// this long ([`TooltipClock::lingering`]; the window keeps drawing what the
/// tip last showed).
pub const TOOLTIP_HIDE_AFTER_LEAVE_MS: u32 = 300;

/// `QTipLabel::restartExpireTimer`: how long a tooltip of `chars` UTF-16
/// units stays up while the pointer rests, `10000 + 40 * max(0, n - 100)`.
pub fn tooltip_expire_ms(chars: usize) -> u32 {
    let extra = chars.saturating_sub(100).min(100_000) as u32;
    10_000 + 40 * extra
}

/// How long a submenu waits under the pointer before it opens:
/// `SH_Menu_SubMenuPopupDelay`. Fusion (Linux) says 225 ("default from
/// GtkMenu", `qfusionstyle.cpp`); the Windows styles read
/// `SPI_GETMENUSHOWDELAY` (400 if that fails, `qwindowsstyle.cpp`); `QMacStyle`
/// says 100. The Windows reading is the caller's: pass it in.
pub fn submenu_popup_delay_ms(windows_menu_show_delay: Option<u32>) -> u32 {
    if cfg!(target_os = "windows") {
        windows_menu_show_delay.unwrap_or(WINDOWS_SUBMENU_FALLBACK_MS)
    } else if cfg!(target_os = "macos") {
        MAC_SUBMENU_POPUP_DELAY_MS
    } else {
        FUSION_SUBMENU_POPUP_DELAY_MS
    }
}

/// Fusion's `SH_Menu_SubMenuPopupDelay`.
pub const FUSION_SUBMENU_POPUP_DELAY_MS: u32 = 225;
/// `QWindowsStyle`'s `SH_Menu_SubMenuPopupDelay` when
/// `SystemParametersInfo(SPI_GETMENUSHOWDELAY)` fails.
pub const WINDOWS_SUBMENU_FALLBACK_MS: u32 = 400;
/// `QMacStyle`'s `SH_Menu_SubMenuPopupDelay`.
pub const MAC_SUBMENU_POPUP_DELAY_MS: u32 = 100;

/// `QPlatformIntegration::CursorFlashTime` default: one blink period (on and
/// off) of a text cursor, so 500 ms shown then 500 ms hidden. X11 (no
/// desktop theme) and macOS keep it; Windows uses `GetCaretBlinkTime() * 2`
/// ([`cursor_flash_ms`]).
pub const CURSOR_FLASH_MS: u32 = 1000;

/// The text cursor's whole blink period on this OS. `windows_caret_blink` is
/// `GetCaretBlinkTime()` there (`QWindowsTheme`: `INFINITE` means no blink,
/// 0 here).
pub fn cursor_flash_ms(windows_caret_blink: Option<u32>) -> u32 {
    if cfg!(target_os = "windows") {
        match windows_caret_blink {
            Some(u32::MAX) => 0,
            Some(ms) => ms.saturating_mul(2),
            None => CURSOR_FLASH_MS,
        }
    } else {
        CURSOR_FLASH_MS
    }
}

/// What happened to the pointer and keys since the last frame, in the terms
/// `QApplication::notify` and `QTipLabel::eventFilter` react to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TooltipInput {
    /// The pointer moved with no button held (`MouseMove`, `buttons() == 0`).
    pub moved: bool,
    /// A button went down or up, or a double click
    /// (`MouseButtonPress/Release/DblClick`): hides the tip at once.
    pub button: bool,
    /// A wheel turn: hides the tip at once.
    pub wheel: bool,
    /// A key went down or up: stops the timers, keeps a shown tip (except on
    /// macOS, where `QTipLabel` hides on any non-modifier key).
    pub key: bool,
    /// Keyboard focus moved, or the window was activated or deactivated:
    /// hides the tip at once.
    pub focus: bool,
    /// Whether the window is the active one. Qt shows tips only for active
    /// windows (`isActiveWindow`).
    pub active: bool,
}

/// `QApplication`'s `toolTipWakeUp` / `toolTipFallAsleep` timers and the tip
/// label's expiry, with times in milliseconds of any monotonic clock.
///
/// Each frame, give it [`TooltipInput`] and whether egui has a tooltip to
/// show (`wanted`, with an id so a different widget's tip counts as new).
/// [`TooltipClock::visible`] then says whether Qt would show it now.
#[derive(Clone, Debug, Default)]
pub struct TooltipClock {
    /// The wake-up timer: when it fires, if running.
    wake_at: Option<f64>,
    /// `toolTipFallAsleep` runs until then.
    asleep_at: Option<f64>,
    /// The tip shown: whose, and when it expires.
    shown: Option<(u64, f64)>,
    /// `hideTip`'s 300 ms timer: the tip that was left stays up until then.
    linger_until: Option<f64>,
    /// UTF-16 length of the wanted tip's text, for its expiry.
    chars: usize,
    /// Expiry length of a tip, for tests to shorten.
    expire_ms: Option<f64>,
}

impl TooltipClock {
    /// A clock with nothing running.
    pub fn new() -> Self {
        Self::default()
    }

    fn asleep(&self, now: f64) -> bool {
        self.asleep_at.is_none_or(|t| now >= t)
    }

    /// One frame: the input since the last one, then what egui wants to show
    /// (`Some(id)` of the widget whose tooltip it has, `None` for no tip).
    pub fn step(&mut self, now: f64, input: TooltipInput, wanted: Option<u64>) {
        if self.asleep_at.is_some_and(|t| now >= t) {
            self.asleep_at = None;
        }
        if self.linger_until.is_some_and(|t| now >= t) {
            self.linger_until = None;
        }
        if input.button || input.wheel || input.focus {
            // QTipLabel::eventFilter: hideTipImmediately; notify: both
            // timers stop.
            self.shown = None;
            self.linger_until = None;
            self.wake_at = None;
            self.asleep_at = None;
        }
        if input.key {
            self.wake_at = None;
            self.asleep_at = None;
            if cfg!(target_os = "macos") {
                self.shown = None;
                self.linger_until = None;
            }
        }
        if input.moved {
            // toolTipWakeUp.start(fallAsleep active ? 20 : 700)
            let delay = if self.asleep(now) {
                TOOLTIP_WAKE_UP_MS
            } else {
                TOOLTIP_AWAKE_WAKE_UP_MS
            };
            self.wake_at = Some(now + f64::from(delay));
        }
        if !input.active {
            self.wake_at = None;
            self.shown = None;
            self.linger_until = None;
        }
        if let Some((_, expires)) = self.shown {
            if now >= expires {
                // expireTimer: hideTipImmediately, hidden until the pointer
                // moves again.
                self.shown = None;
                self.wake_at = None;
            }
        }
        // The pointer left the widget (egui has no tip for it now), or is
        // on another widget whose tip has not come yet: the Leave event's
        // hideTip, which keeps the tip up 300 ms more.
        if self.shown.is_some_and(|(id, _)| Some(id) != wanted) {
            self.shown = None;
            self.linger_until = Some(now + f64::from(TOOLTIP_HIDE_AFTER_LEAVE_MS));
        }
        if let Some(at) = self.wake_at {
            if now >= at {
                self.wake_at = None;
                // The ToolTip event; accepted only if the widget has a tip.
                if let Some(id) = wanted {
                    // QToolTip::showText reuses the tip (restarting its
                    // expiry) only when tipChanged: the same widget's own
                    // tip keeps the expiry it had.
                    let expire_ms = self
                        .expire_ms
                        .unwrap_or_else(|| f64::from(tooltip_expire_ms(self.chars)));
                    let expires = match self.shown {
                        Some((shown, at)) if shown == id => at,
                        _ => now + expire_ms,
                    };
                    self.shown = Some((id, expires));
                    // The new tip replaces the one being hidden.
                    self.linger_until = None;
                    self.asleep_at = Some(now + f64::from(TOOLTIP_FALL_ASLEEP_MS));
                }
            }
        }
    }

    /// Whether a tip is up now (the one [`TooltipClock::step`] last saw).
    pub fn visible(&self) -> bool {
        self.shown.is_some()
    }

    /// Whether the tip the pointer just left is still up (`hideTip`'s
    /// 300 ms): the window keeps drawing what it last showed.
    pub fn lingering(&self) -> bool {
        self.shown.is_none() && self.linger_until.is_some()
    }

    /// The UTF-16 length of the text of the tip wanted next, which sets how
    /// long it stays up once shown (`QTipLabel::restartExpireTimer`).
    pub fn set_chars(&mut self, chars: usize) {
        self.chars = chars;
    }

    /// When the clock next changes by itself (a wake-up, an expiry, falling
    /// asleep), so the window can ask for a frame then.
    pub fn next_change(&self) -> Option<f64> {
        [
            self.wake_at,
            self.shown.map(|(_, t)| t),
            self.asleep_at,
            self.linger_until,
        ]
        .into_iter()
        .flatten()
        .reduce(f64::min)
    }

    /// Shortens the expiry, for tests.
    #[doc(hidden)]
    pub fn with_expiry_ms(mut self, ms: f64) -> Self {
        self.expire_ms = Some(ms);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active() -> TooltipInput {
        TooltipInput {
            active: true,
            ..TooltipInput::default()
        }
    }
    fn moved() -> TooltipInput {
        TooltipInput {
            moved: true,
            ..active()
        }
    }

    /// Steps every 5 ms from `from` to `to` with egui wanting `wanted`, and
    /// gives the first time the tip is up.
    fn first_shown(c: &mut TooltipClock, from: f64, to: f64, wanted: Option<u64>) -> Option<f64> {
        let mut t = from;
        while t <= to {
            c.step(t, active(), wanted);
            if c.visible() {
                return Some(t);
            }
            t += 5.0;
        }
        None
    }

    #[test]
    fn a_first_tip_waits_700_ms_after_the_last_move() {
        let mut c = TooltipClock::new();
        c.step(0.0, moved(), Some(1));
        assert!(!c.visible());
        c.step(300.0, moved(), Some(1));
        // The timer restarted at 300.
        assert_eq!(first_shown(&mut c, 305.0, 2000.0, Some(1)), Some(1000.0));
    }

    #[test]
    fn the_next_tip_within_2_s_of_a_shown_one_waits_20_ms() {
        let mut c = TooltipClock::new();
        c.step(0.0, moved(), Some(1));
        assert_eq!(first_shown(&mut c, 5.0, 1000.0, Some(1)), Some(700.0));
        // To widget 2 at 1500 ms: 800 ms after the show, still awake.
        c.step(1500.0, moved(), Some(2));
        assert!(!c.visible(), "a new widget's tip is not up yet");
        assert_eq!(first_shown(&mut c, 1505.0, 3000.0, Some(2)), Some(1520.0));
    }

    #[test]
    fn resting_on_a_tip_longer_than_2_s_puts_the_timers_to_sleep() {
        // C++: hover A 3 s, move to B: 700 ms again (egui's 0.2 s "grace
        // since the last tip was on screen" would show B at once).
        let mut c = TooltipClock::new();
        c.step(0.0, moved(), Some(1));
        first_shown(&mut c, 5.0, 3700.0, Some(1));
        c.step(3700.0, active(), Some(1));
        assert!(c.visible());
        c.step(3710.0, moved(), Some(2));
        assert_eq!(first_shown(&mut c, 3715.0, 5000.0, Some(2)), Some(4410.0));
    }

    #[test]
    fn a_resting_tip_expires_after_10_s_and_comes_back_after_a_move() {
        let mut c = TooltipClock::new();
        c.step(0.0, moved(), Some(1));
        first_shown(&mut c, 5.0, 1000.0, Some(1));
        c.step(10_699.0, active(), Some(1));
        assert!(c.visible());
        c.step(10_700.0, active(), Some(1));
        assert!(!c.visible(), "QTipLabel's expireTimer");
        c.step(20_000.0, active(), Some(1));
        assert!(!c.visible(), "stays hidden while the pointer rests");
        c.step(20_000.0, moved(), Some(1));
        assert_eq!(
            first_shown(&mut c, 20_005.0, 21_000.0, Some(1)),
            Some(20_700.0)
        );
    }

    #[test]
    fn moving_on_a_shown_tip_keeps_it_and_its_expiry() {
        let mut c = TooltipClock::new().with_expiry_ms(1000.0);
        c.step(0.0, moved(), Some(1));
        let shown = first_shown(&mut c, 5.0, 1000.0, Some(1)).expect("shown");
        c.step(shown + 500.0, moved(), Some(1));
        assert!(c.visible());
        c.step(shown + 520.0, active(), Some(1));
        c.step(shown + 995.0, active(), Some(1));
        assert!(c.visible());
        // showText: tipChanged is false for the same widget and text, so no
        // reuseTip and no new expiry.
        c.step(shown + 1000.0, active(), Some(1));
        assert!(
            !c.visible(),
            "expires 10 s (here 1 s) after it first showed"
        );
    }

    #[test]
    fn clicks_wheels_and_focus_hide_at_once_keys_only_stop_the_timers() {
        for input in [
            TooltipInput {
                button: true,
                ..active()
            },
            TooltipInput {
                wheel: true,
                ..active()
            },
            TooltipInput {
                focus: true,
                ..active()
            },
        ] {
            let mut c = TooltipClock::new();
            c.step(0.0, moved(), Some(1));
            first_shown(&mut c, 5.0, 1000.0, Some(1));
            c.step(800.0, input, Some(1));
            assert!(!c.visible(), "{input:?}");
            // Sleeping again: the next tip waits the whole 700 ms.
            c.step(900.0, moved(), Some(2));
            assert_eq!(first_shown(&mut c, 905.0, 2000.0, Some(2)), Some(1600.0));
        }
        let mut c = TooltipClock::new();
        c.step(0.0, moved(), Some(1));
        first_shown(&mut c, 5.0, 1000.0, Some(1));
        c.step(
            800.0,
            TooltipInput {
                key: true,
                ..active()
            },
            Some(1),
        );
        assert_eq!(c.visible(), !cfg!(target_os = "macos"));
        // A key before the tip came: no tip until the pointer moves.
        let mut c = TooltipClock::new();
        c.step(0.0, moved(), Some(1));
        c.step(
            100.0,
            TooltipInput {
                key: true,
                ..active()
            },
            Some(1),
        );
        assert_eq!(first_shown(&mut c, 105.0, 3000.0, Some(1)), None);
    }

    #[test]
    fn leaving_the_widget_lingers_300_ms_and_inactive_windows_get_no_tips() {
        let mut c = TooltipClock::new();
        c.step(0.0, moved(), Some(1));
        first_shown(&mut c, 5.0, 1000.0, Some(1));
        c.step(1000.0, moved(), None);
        assert!(!c.visible());
        assert!(c.lingering());
        c.step(1299.0, active(), None);
        assert!(c.lingering());
        c.step(1300.0, active(), None);
        assert!(!c.lingering());
        // A click while it lingers hides it at once.
        let mut c = TooltipClock::new();
        c.step(0.0, moved(), Some(1));
        first_shown(&mut c, 5.0, 1000.0, Some(1));
        c.step(1000.0, moved(), None);
        c.step(
            1010.0,
            TooltipInput {
                button: true,
                ..active()
            },
            None,
        );
        assert!(!c.lingering());
        let mut c = TooltipClock::new();
        c.step(0.0, moved(), Some(1));
        c.step(800.0, TooltipInput::default(), Some(1));
        assert!(!c.visible());
    }

    #[test]
    fn a_long_tip_stays_up_longer() {
        // 150 UTF-16 units: 10 s + 40 ms x 50.
        let mut c = TooltipClock::new();
        c.set_chars(150);
        c.step(0.0, moved(), Some(1));
        let shown = first_shown(&mut c, 5.0, 1000.0, Some(1)).unwrap();
        c.step(shown + 11_999.0, active(), Some(1));
        assert!(c.visible());
        c.step(shown + 12_000.0, active(), Some(1));
        assert!(!c.visible());
    }

    #[test]
    fn next_change_is_the_wake_up() {
        let mut c = TooltipClock::new();
        assert_eq!(c.next_change(), None);
        c.step(100.0, moved(), Some(1));
        assert_eq!(c.next_change(), Some(800.0));
    }

    #[test]
    fn qt_numbers() {
        assert_eq!(tooltip_expire_ms(0), 10_000);
        assert_eq!(tooltip_expire_ms(100), 10_000);
        assert_eq!(tooltip_expire_ms(150), 12_000);
        if cfg!(target_os = "linux") {
            assert_eq!(submenu_popup_delay_ms(Some(1)), 225);
            assert_eq!(cursor_flash_ms(Some(530)), 1000);
        }
        if cfg!(target_os = "windows") {
            assert_eq!(submenu_popup_delay_ms(None), 400);
            assert_eq!(cursor_flash_ms(Some(530)), 1060);
            assert_eq!(cursor_flash_ms(Some(u32::MAX)), 0);
        }
    }
}
