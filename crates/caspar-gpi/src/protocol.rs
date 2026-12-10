//! The box's ASCII protocol and the per-port GPI edge rules.
//!
//! Ported from `src/Gpi/gpio-device.h` and the top half of
//! `src/Gpi/gpio-client.cpp`. Every message, in both directions, is exactly
//! four bytes: two payload characters followed by `\r\n`.
//!
//! | Bytes      | Direction    | Meaning                                    |
//! |------------|--------------|--------------------------------------------|
//! | `a?\r\n`   | client → box | keep-alive / handshake request             |
//! | `a!\r\n`   | box → client | keep-alive answer                          |
//! | `i?\r\n`   | client → box | how many GPI ports?                        |
//! | `iN\r\n`   | box → client | N GPI ports (`N - '0'`)                    |
//! | `o?\r\n`   | client → box | how many GPO ports?                        |
//! | `oN\r\n`   | box → client | N GPO ports                                |
//! | `PV\r\n`   | client → box | drive GPO port `P - '0'` to `V` (`1` high) |
//! | `PV\r\n`   | box → client | GPI port `P - '0'` is now `V` (`1` high)   |

/// The voltage levels possible on a GPI or GPO port (`gpio::voltage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Voltage {
    /// `gpio::voltage::high`, `1` on the wire.
    High,
    /// `gpio::voltage::low`, `0` on the wire.
    Low,
}

/// One four-byte message.
pub type Frame = [u8; 4];

/// Length of every message on the wire.
pub const FRAME_LEN: usize = 4;

/// `write_package`: the two payload bytes followed by `\r\n`.
pub fn frame(byte1: u8, byte2: u8) -> Frame {
    [byte1, byte2, b'\r', b'\n']
}

/// The keep-alive request, `a?`.
pub const KEEP_ALIVE: Frame = *b"a?\r\n";
/// The question for the number of GPI ports, `i?`.
pub const REQUEST_GPI: Frame = *b"i?\r\n";
/// The question for the number of GPO ports, `o?`.
pub const REQUEST_GPO: Frame = *b"o?\r\n";

/// `'0' + port`, stored in a C++ `char`: ports above 9 become `:`, `;` and so
/// on, and the value wraps at 256 exactly as the narrowing does.
pub fn port_byte(port: i32) -> u8 {
    (i32::from(b'0').wrapping_add(port)) as u8
}

/// `byte - '0'` with `char` signed, as it is on every platform the client
/// ships for: bytes above 127 give negative numbers.
pub fn byte_value(byte: u8) -> i32 {
    i32::from(byte as i8) - i32::from(b'0')
}

/// The frame that drives GPO `port` to a level (`'1'` high, `'0'` low).
pub fn level_frame(port: i32, high: bool) -> Frame {
    frame(port_byte(port), if high { b'1' } else { b'0' })
}

/// What a GPI port handler reports when the box sends a level change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpiReport {
    /// A pulse handler saw its edge (`gpi_trigger_handler`).
    Pulse,
    /// A tally handler saw a level; `true` means the switch is on
    /// (`gpi_switch_handler`).
    Tally(bool),
}

/// `gpi_port_handler` and its two implementations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpiHandler {
    /// `gpi_port_pulse_handler`: fires on the edge away from the silent level.
    /// The last level starts low, as in the original, so a port with a high
    /// silent level needs one high report before its first falling edge.
    Pulse {
        /// The level the port rests at between pulses.
        silent_state: Voltage,
        /// The last level seen, `true` for high.
        last_port_state: bool,
    },
    /// `gpi_port_tally_handler`: reports every level, inverted when the off
    /// level is high.
    Tally {
        /// The level that means "off".
        off_state: Voltage,
    },
}

impl GpiHandler {
    /// A pulse handler (`gpi_port_pulse_handler`) resting at `silent_state`.
    pub fn pulse(silent_state: Voltage) -> Self {
        GpiHandler::Pulse {
            silent_state,
            last_port_state: false,
        }
    }

    /// A tally handler (`gpi_port_tally_handler`) that reads `off_state` as off.
    pub fn tally(off_state: Voltage) -> Self {
        GpiHandler::Tally { off_state }
    }

    /// `handle(bool port_state)`: `port_state` is `true` for a high level.
    pub fn handle(&mut self, port_state: bool) -> Option<GpiReport> {
        match self {
            GpiHandler::Pulse {
                silent_state,
                last_port_state,
            } => {
                let fired = match silent_state {
                    // RISING
                    Voltage::Low => !*last_port_state && port_state,
                    // FALLING
                    Voltage::High => *last_port_state && !port_state,
                };
                *last_port_state = port_state;
                fired.then_some(GpiReport::Pulse)
            }
            GpiHandler::Tally { off_state } => Some(GpiReport::Tally(match off_state {
                Voltage::Low => port_state,
                Voltage::High => !port_state,
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    // No GPI test exists in the C++ tree (tools/ and src/Tests/ have none);
    // these pin down the behaviour of gpio-client.cpp as written.
    use super::*;

    #[test]
    fn frames_end_in_crlf() {
        assert_eq!(&KEEP_ALIVE, b"a?\r\n");
        assert_eq!(&REQUEST_GPI, b"i?\r\n");
        assert_eq!(&REQUEST_GPO, b"o?\r\n");
        assert_eq!(&level_frame(3, true), b"31\r\n");
        assert_eq!(&level_frame(0, false), b"00\r\n");
    }

    #[test]
    fn ports_above_nine_follow_the_char_arithmetic() {
        assert_eq!(port_byte(10), b':');
        assert_eq!(port_byte(12), b'<');
        assert_eq!(port_byte(-1), b'/');
        assert_eq!(port_byte(300), (48 + 300 - 256) as u8);
        assert_eq!(byte_value(b':'), 10);
        assert_eq!(byte_value(b'8'), 8);
        assert_eq!(byte_value(0xff), -1 - 48);
    }

    #[test]
    fn rising_pulse_fires_once_per_rising_edge() {
        let mut h = GpiHandler::pulse(Voltage::Low);
        assert_eq!(h.handle(false), None);
        assert_eq!(h.handle(true), Some(GpiReport::Pulse));
        assert_eq!(h.handle(true), None);
        assert_eq!(h.handle(false), None);
        assert_eq!(h.handle(true), Some(GpiReport::Pulse));
    }

    #[test]
    fn falling_pulse_needs_a_high_level_first() {
        let mut h = GpiHandler::pulse(Voltage::High);
        // last_port_state starts false, so a first low report is no edge.
        assert_eq!(h.handle(false), None);
        assert_eq!(h.handle(true), None);
        assert_eq!(h.handle(false), Some(GpiReport::Pulse));
        assert_eq!(h.handle(false), None);
    }

    #[test]
    fn tally_reports_every_level_and_inverts_for_high_off() {
        let mut low = GpiHandler::tally(Voltage::Low);
        assert_eq!(low.handle(true), Some(GpiReport::Tally(true)));
        assert_eq!(low.handle(true), Some(GpiReport::Tally(true)));
        assert_eq!(low.handle(false), Some(GpiReport::Tally(false)));
        let mut high = GpiHandler::tally(Voltage::High);
        assert_eq!(high.handle(true), Some(GpiReport::Tally(false)));
        assert_eq!(high.handle(false), Some(GpiReport::Tally(true)));
    }
}
