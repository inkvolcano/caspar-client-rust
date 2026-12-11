//! The XDND protocol (version 5) without a connection: the client messages
//! and the source's state machine, as Qt's `QXcbDrag` drives them.
//!
//! Every message is a 32-bit `ClientMessage` whose `data.l[0..5]` this module
//! builds and reads. Atoms are numbers the X server gives out, so they come
//! in as [`Atoms`]; the X11 backend interns them.
//!
//! <https://freedesktop.org/wiki/Specifications/XDND/>

/// The XDND version spoken, and the oldest one taken (Qt: `xdnd_version`, 5;
/// it talks to 3 and up).
pub const VERSION: u32 = 5;
/// The oldest version a target may have.
pub const MIN_VERSION: u32 = 3;

/// Interned atoms the messages need.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Atoms {
    /// `XdndEnter`.
    pub enter: u32,
    /// `XdndPosition`.
    pub position: u32,
    /// `XdndStatus`.
    pub status: u32,
    /// `XdndLeave`.
    pub leave: u32,
    /// `XdndDrop`.
    pub drop: u32,
    /// `XdndFinished`.
    pub finished: u32,
    /// `XdndActionCopy`: the only action the client offers or takes
    /// (`drag->exec(Qt::CopyAction)`, `supportedDropActions`).
    pub action_copy: u32,
}

/// One XDND message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A drag came over `target`; `types` are the first three, and `more`
    /// says the rest are in the source's `XdndTypeList`.
    Enter {
        /// The drag's window.
        source: u32,
        /// The source's protocol version.
        version: u32,
        /// More than three types: read `XdndTypeList`.
        more: bool,
        /// Up to three type atoms (zeros dropped).
        types: Vec<u32>,
    },
    /// The pointer is at `x`, `y` on the root window.
    Position {
        /// The drag's window.
        source: u32,
        /// Root x.
        x: i16,
        /// Root y.
        y: i16,
        /// Server time, 0 for `CurrentTime`.
        time: u32,
        /// The action asked for.
        action: u32,
    },
    /// The target's answer to a position.
    Status {
        /// The target window.
        target: u32,
        /// A drop here would be taken.
        accept: bool,
        /// The action the target would do.
        action: u32,
    },
    /// The drag left the target, or was cancelled.
    Leave {
        /// The drag's window.
        source: u32,
    },
    /// Let go over the target.
    Drop {
        /// The drag's window.
        source: u32,
        /// Server time of the drop, 0 for `CurrentTime`; the target asks for
        /// the data with it.
        time: u32,
    },
    /// The target has read the data.
    Finished {
        /// The target window.
        target: u32,
        /// It took the drop (version 5).
        accepted: bool,
        /// The action it did.
        action: u32,
    },
}

impl Message {
    /// The message's type atom and `data.l`.
    pub fn encode(&self, atoms: &Atoms) -> (u32, [u32; 5]) {
        match *self {
            Message::Enter {
                source,
                version,
                more,
                ref types,
            } => {
                let mut l = [source, (version << 24) | u32::from(more), 0, 0, 0];
                for (slot, t) in l[2..].iter_mut().zip(types) {
                    *slot = *t;
                }
                (atoms.enter, l)
            }
            Message::Position {
                source,
                x,
                y,
                time,
                action,
            } => (atoms.position, [source, 0, pack(x, y), time, action]),
            Message::Status {
                target,
                accept,
                action,
            } => (
                atoms.status,
                // Bit 1: send a position for every move (no "quiet" rect),
                // as `QXcbDrop::handlePosition` answers.
                [
                    target,
                    u32::from(accept) | 2,
                    0,
                    0,
                    if accept { action } else { 0 },
                ],
            ),
            Message::Leave { source } => (atoms.leave, [source, 0, 0, 0, 0]),
            Message::Drop { source, time } => (atoms.drop, [source, 0, time, 0, 0]),
            Message::Finished {
                target,
                accepted,
                action,
            } => (
                atoms.finished,
                [
                    target,
                    u32::from(accepted),
                    if accepted { action } else { 0 },
                    0,
                    0,
                ],
            ),
        }
    }

    /// Reads a client message, `None` when it is not XDND.
    pub fn decode(atoms: &Atoms, kind: u32, l: [u32; 5]) -> Option<Message> {
        let k = |a: u32| a != 0 && a == kind;
        Some(if k(atoms.enter) {
            Message::Enter {
                source: l[0],
                version: l[1] >> 24,
                more: l[1] & 1 != 0,
                types: l[2..].iter().copied().filter(|&t| t != 0).collect(),
            }
        } else if k(atoms.position) {
            let (x, y) = unpack(l[2]);
            Message::Position {
                source: l[0],
                x,
                y,
                time: l[3],
                action: l[4],
            }
        } else if k(atoms.status) {
            Message::Status {
                target: l[0],
                accept: l[1] & 1 != 0,
                action: l[4],
            }
        } else if k(atoms.leave) {
            Message::Leave { source: l[0] }
        } else if k(atoms.drop) {
            Message::Drop {
                source: l[0],
                time: l[2],
            }
        } else if k(atoms.finished) {
            Message::Finished {
                target: l[0],
                accepted: l[1] & 1 != 0,
                action: l[2],
            }
        } else {
            return None;
        })
    }
}

fn pack(x: i16, y: i16) -> u32 {
    (u32::from(x as u16) << 16) | u32::from(y as u16)
}

fn unpack(v: u32) -> (i16, i16) {
    ((v >> 16) as u16 as i16, (v & 0xffff) as u16 as i16)
}

/// The window under the pointer, as the source sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Under {
    /// The XDND-aware top-level window.
    pub window: u32,
    /// Where its messages go: its `XdndProxy`, or the window itself.
    pub send_to: u32,
    /// Its `XdndAware` version.
    pub version: u32,
}

/// What the source has to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    /// Send `message` to window `to`, about window `window`.
    Send {
        /// The window the event is sent to (the proxy, if any).
        to: u32,
        /// The event's `window` field: the target itself.
        window: u32,
        /// The message.
        message: Message,
    },
    /// The drag is over.
    End(crate::SourceEnd),
}

/// Where a source drag is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Following the pointer.
    Moving,
    /// Let go while the target had not yet heard the last position: the
    /// drop (or the leave) waits for its answer, so the target drops where
    /// the pointer was let go.
    Releasing,
    /// Dropped on a target, waiting for `XdndFinished` (data requests are
    /// served meanwhile).
    Dropped,
    /// Over.
    Done,
}

/// A drag this program started, as `QXcbDrag::move`/`drop` run it, driven by
/// pointer samples and the target's answers.
#[derive(Clone, Debug)]
pub struct Source {
    /// This program's window that sends and owns `XdndSelection`.
    pub window: u32,
    /// The type atoms offered.
    pub types: Vec<u32>,
    /// The program's own top-level (its drops are its own business).
    pub own: u32,
    target: Option<Target>,
    phase: Phase,
}

#[derive(Clone, Copy, Debug)]
struct Target {
    under: Under,
    accepted: bool,
    /// A position was sent and not answered yet: the next one waits
    /// (`waiting_for_status`).
    waiting: bool,
    /// A position that came while waiting.
    pending: Option<(i16, i16)>,
    /// The last position sent.
    sent: Option<(i16, i16)>,
}

impl Source {
    /// A drag from `window` offering `types`; `own` is the program's
    /// top-level.
    pub fn new(window: u32, own: u32, types: Vec<u32>) -> Self {
        Self {
            window,
            types,
            own,
            target: None,
            phase: Phase::Moving,
        }
    }

    /// The drag is over.
    pub fn done(&self) -> bool {
        self.phase == Phase::Done
    }

    /// Waiting for the target to read the data.
    pub fn dropped(&self) -> bool {
        self.phase == Phase::Dropped
    }

    /// Let go, waiting for the target's answer to the last position.
    pub fn releasing(&self) -> bool {
        self.phase == Phase::Releasing
    }

    /// The target never answered the last position: drop if its last
    /// answer took the drag, leave if not.
    pub fn release_now(&mut self) -> Vec<Out> {
        if self.phase != Phase::Releasing {
            return Vec::new();
        }
        if let Some(t) = self.target.as_mut() {
            t.waiting = false;
            t.pending = None;
        }
        self.release(false)
    }

    fn enter(&self, under: Under) -> Out {
        Out::Send {
            to: under.send_to,
            window: under.window,
            message: Message::Enter {
                source: self.window,
                version: VERSION.min(under.version),
                more: self.types.len() > 3,
                types: self.types.iter().take(3).copied().collect(),
            },
        }
    }

    fn position(&self, under: Under, x: i16, y: i16, atoms: &Atoms) -> Out {
        Out::Send {
            to: under.send_to,
            window: under.window,
            message: Message::Position {
                source: self.window,
                x,
                y,
                time: 0,
                action: atoms.action_copy,
            },
        }
    }

    fn leave(&self, under: Under) -> Out {
        Out::Send {
            to: under.send_to,
            window: under.window,
            message: Message::Leave {
                source: self.window,
            },
        }
    }

    /// The pointer is at `x`, `y` on the root, over `under` (`None`: no
    /// XDND window, or one too old), with the button `down` or let go.
    pub fn pointer(
        &mut self,
        under: Option<Under>,
        x: i16,
        y: i16,
        down: bool,
        atoms: &Atoms,
    ) -> Vec<Out> {
        let mut out = Vec::new();
        if self.phase != Phase::Moving {
            return out;
        }
        // The program's own window takes its drags itself.
        let under = under.filter(|u| u.version >= MIN_VERSION);
        let over_own = under.is_some_and(|u| u.window == self.own);
        let under = under.filter(|u| u.window != self.own);
        if self.target.map(|t| t.under.window) != under.map(|u| u.window) {
            if let Some(old) = self.target.take() {
                out.push(self.leave(old.under));
            }
            if let Some(new) = under {
                out.push(self.enter(new));
                self.target = Some(Target {
                    under: new,
                    accepted: false,
                    waiting: false,
                    pending: None,
                    sent: None,
                });
            }
        }
        if !down {
            if let Some(t) = self.target.as_mut() {
                if t.waiting {
                    t.pending = Some((x, y));
                    self.phase = Phase::Releasing;
                    return out;
                }
                if t.sent != Some((x, y)) {
                    t.waiting = true;
                    t.sent = Some((x, y));
                    let under = t.under;
                    out.push(self.position(under, x, y, atoms));
                    self.phase = Phase::Releasing;
                    return out;
                }
            }
            out.extend(self.release(over_own));
            return out;
        }
        if let Some(t) = self.target.as_mut() {
            if t.waiting {
                t.pending = Some((x, y));
            } else if t.sent != Some((x, y)) {
                t.waiting = true;
                t.sent = Some((x, y));
                let under = t.under;
                out.push(self.position(under, x, y, atoms));
            }
        }
        out
    }

    /// The button is up and the target has heard where: drop if it said
    /// yes, leave if not.
    fn release(&mut self, over_own: bool) -> Vec<Out> {
        let mut out = Vec::new();
        {
            match self.target {
                Some(t) if t.accepted => {
                    out.push(Out::Send {
                        to: t.under.send_to,
                        window: t.under.window,
                        message: Message::Drop {
                            source: self.window,
                            time: 0,
                        },
                    });
                    self.phase = Phase::Dropped;
                }
                Some(t) => {
                    out.push(self.leave(t.under));
                    self.target = None;
                    self.phase = Phase::Done;
                    out.push(Out::End(crate::SourceEnd::Cancelled));
                }
                None => {
                    self.phase = Phase::Done;
                    out.push(Out::End(if over_own {
                        crate::SourceEnd::OverOwnWindow
                    } else {
                        crate::SourceEnd::Cancelled
                    }));
                }
            }
        }
        out
    }

    /// Escape: the drag is cancelled where it is (`QBasicDrag::cancel`).
    pub fn cancel(&mut self) -> Vec<Out> {
        let mut out = Vec::new();
        if self.phase == Phase::Done {
            return out;
        }
        if let Some(t) = self.target.take() {
            if matches!(self.phase, Phase::Moving | Phase::Releasing) {
                out.push(self.leave(t.under));
            }
        }
        self.phase = Phase::Done;
        out.push(Out::End(crate::SourceEnd::Cancelled));
        out
    }

    /// A message from a target.
    pub fn message(&mut self, message: &Message, atoms: &Atoms) -> Vec<Out> {
        let mut out = Vec::new();
        match *message {
            Message::Status { target, accept, .. } => {
                let Some(t) = self.target.as_mut().filter(|t| t.under.window == target) else {
                    return out;
                };
                t.accepted = accept;
                t.waiting = false;
                match (self.phase, t.pending.take()) {
                    (Phase::Moving | Phase::Releasing, Some((x, y))) if t.sent != Some((x, y)) => {
                        t.waiting = true;
                        t.sent = Some((x, y));
                        let under = t.under;
                        out.push(self.position(under, x, y, atoms));
                    }
                    (Phase::Releasing, _) => out.extend(self.release(false)),
                    _ => {}
                }
            }
            Message::Finished {
                target, accepted, ..
            } if self.phase == Phase::Dropped
                && self.target.is_some_and(|t| t.under.window == target) =>
            {
                self.phase = Phase::Done;
                self.target = None;
                out.push(Out::End(if accepted {
                    crate::SourceEnd::Dropped
                } else {
                    crate::SourceEnd::Cancelled
                }));
            }
            _ => {}
        }
        out
    }

    /// No `XdndFinished` came in time: the drop is taken as done, as Qt's
    /// `QXcbDrag` gives up waiting (`XdndDropTransactionTimeout`).
    pub fn give_up(&mut self) -> Vec<Out> {
        if self.phase != Phase::Dropped {
            return Vec::new();
        }
        self.phase = Phase::Done;
        self.target = None;
        vec![Out::End(crate::SourceEnd::Dropped)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SourceEnd;

    const ATOMS: Atoms = Atoms {
        enter: 101,
        position: 102,
        status: 103,
        leave: 104,
        drop: 105,
        finished: 106,
        action_copy: 107,
    };

    fn round_trip(m: Message) {
        let (kind, l) = m.encode(&ATOMS);
        assert_eq!(Message::decode(&ATOMS, kind, l), Some(m));
    }

    #[test]
    fn messages_read_back() {
        round_trip(Message::Enter {
            source: 7,
            version: 5,
            more: true,
            types: vec![1, 2, 3],
        });
        round_trip(Message::Enter {
            source: 7,
            version: 5,
            more: false,
            types: vec![1],
        });
        round_trip(Message::Position {
            source: 7,
            x: -5,
            y: 1080,
            time: 99,
            action: 107,
        });
        round_trip(Message::Status {
            target: 8,
            accept: true,
            action: 107,
        });
        round_trip(Message::Leave { source: 7 });
        round_trip(Message::Drop { source: 7, time: 5 });
        round_trip(Message::Finished {
            target: 8,
            accepted: true,
            action: 107,
        });
        assert_eq!(Message::decode(&ATOMS, 55, [0; 5]), None);
    }

    #[test]
    fn layout_is_the_specs() {
        // XdndEnter: version in the top byte, bit 0 = XdndTypeList.
        let (_, l) = Message::Enter {
            source: 7,
            version: 5,
            more: true,
            types: vec![1, 2, 3],
        }
        .encode(&ATOMS);
        assert_eq!(l, [7, 0x0500_0001, 1, 2, 3]);
        // XdndPosition: root x in the high 16 bits.
        let (_, l) = Message::Position {
            source: 7,
            x: 300,
            y: 20,
            time: 0,
            action: 107,
        }
        .encode(&ATOMS);
        assert_eq!(l[2], (300 << 16) | 20);
        // A refusal names no action.
        let (_, l) = Message::Status {
            target: 8,
            accept: false,
            action: 107,
        }
        .encode(&ATOMS);
        assert_eq!(l, [8, 2, 0, 0, 0]);
    }

    const QT: Under = Under {
        window: 500,
        send_to: 500,
        version: 5,
    };

    fn sent(out: &[Out]) -> Vec<Message> {
        out.iter()
            .filter_map(|o| match o {
                Out::Send { message, .. } => Some(message.clone()),
                Out::End(_) => None,
            })
            .collect()
    }

    #[test]
    fn enter_position_status_drop_finished() {
        let mut s = Source::new(9, 1, vec![201, 202]);
        let out = s.pointer(Some(QT), 10, 10, true, &ATOMS);
        assert!(matches!(
            sent(&out)[..],
            [Message::Enter { .. }, Message::Position { x: 10, .. }]
        ));
        // Moves while the target has not answered wait; the last one goes
        // with the answer.
        assert!(s.pointer(Some(QT), 11, 10, true, &ATOMS).is_empty());
        assert!(s.pointer(Some(QT), 12, 10, true, &ATOMS).is_empty());
        let out = s.message(
            &Message::Status {
                target: 500,
                accept: true,
                action: 107,
            },
            &ATOMS,
        );
        assert!(matches!(sent(&out)[..], [Message::Position { x: 12, .. }]));
        s.message(
            &Message::Status {
                target: 500,
                accept: true,
                action: 107,
            },
            &ATOMS,
        );
        let out = s.pointer(Some(QT), 12, 10, false, &ATOMS);
        assert!(matches!(sent(&out)[..], [Message::Drop { source: 9, .. }]));
        assert!(s.dropped());
        let out = s.message(
            &Message::Finished {
                target: 500,
                accepted: true,
                action: 107,
            },
            &ATOMS,
        );
        assert_eq!(out, vec![Out::End(SourceEnd::Dropped)]);
        assert!(s.done());
    }

    #[test]
    fn let_go_before_the_last_position_was_heard_drops_there() {
        let mut s = Source::new(9, 1, vec![201]);
        s.pointer(Some(QT), 10, 10, true, &ATOMS);
        // Let go at 30 while 10 is still unanswered: nothing yet.
        assert!(s.pointer(Some(QT), 30, 10, false, &ATOMS).is_empty());
        let status = Message::Status {
            target: 500,
            accept: true,
            action: 107,
        };
        // The answer to 10 sends 30; the answer to 30 drops.
        let out = s.message(&status, &ATOMS);
        assert!(matches!(sent(&out)[..], [Message::Position { x: 30, .. }]));
        let out = s.message(&status, &ATOMS);
        assert!(matches!(sent(&out)[..], [Message::Drop { .. }]));
        assert!(s.dropped());
    }

    #[test]
    fn a_target_that_never_answers_the_last_position_is_not_waited_for() {
        let mut s = Source::new(9, 1, vec![201]);
        s.pointer(Some(QT), 10, 10, true, &ATOMS);
        let yes = Message::Status {
            target: 500,
            accept: true,
            action: 107,
        };
        s.message(&yes, &ATOMS);
        s.pointer(Some(QT), 20, 10, true, &ATOMS);
        // Let go while 20 is unanswered, and no answer ever comes.
        assert!(s.pointer(Some(QT), 30, 10, false, &ATOMS).is_empty());
        assert!(s.releasing());
        // The last answer took the drag: it drops.
        let out = s.release_now();
        assert!(matches!(sent(&out)[..], [Message::Drop { .. }]));
        assert!(s.dropped());
        assert!(s.release_now().is_empty());

        // The last answer refused: it leaves and ends.
        let mut s = Source::new(9, 1, vec![201]);
        s.pointer(Some(QT), 10, 10, true, &ATOMS);
        assert!(s.pointer(Some(QT), 30, 10, false, &ATOMS).is_empty());
        let out = s.release_now();
        assert!(matches!(sent(&out)[..], [Message::Leave { .. }]));
        assert!(out.contains(&Out::End(SourceEnd::Cancelled)));
        assert!(s.done());
    }

    #[test]
    fn let_go_where_refused_leaves() {
        let mut s = Source::new(9, 1, vec![201]);
        s.pointer(Some(QT), 10, 10, true, &ATOMS);
        s.message(
            &Message::Status {
                target: 500,
                accept: false,
                action: 0,
            },
            &ATOMS,
        );
        let out = s.pointer(Some(QT), 10, 10, false, &ATOMS);
        assert!(matches!(sent(&out)[..], [Message::Leave { .. }]));
        assert_eq!(out.last(), Some(&Out::End(SourceEnd::Cancelled)));
    }

    #[test]
    fn own_window_is_left_to_the_program() {
        let own = Under {
            window: 1,
            send_to: 77,
            version: 5,
        };
        let mut s = Source::new(9, 1, vec![201]);
        s.pointer(Some(QT), 10, 10, true, &ATOMS);
        // Back over the program's own window: the target is left, nothing
        // is sent to the program itself.
        let out = s.pointer(Some(own), 5, 5, true, &ATOMS);
        assert!(matches!(sent(&out)[..], [Message::Leave { .. }]));
        let out = s.pointer(Some(own), 5, 5, false, &ATOMS);
        assert_eq!(out, vec![Out::End(SourceEnd::OverOwnWindow)]);
    }

    #[test]
    fn messages_go_to_the_proxy_about_the_window() {
        let proxied = Under {
            window: 500,
            send_to: 600,
            version: 4,
        };
        let mut s = Source::new(9, 1, vec![201, 202, 203, 204]);
        let out = s.pointer(Some(proxied), 0, 0, true, &ATOMS);
        match &out[0] {
            Out::Send {
                to,
                window,
                message:
                    Message::Enter {
                        version,
                        more,
                        types,
                        ..
                    },
            } => {
                assert_eq!((*to, *window, *version, *more), (600, 500, 4, true));
                assert_eq!(types.len(), 3);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn too_old_targets_and_bare_root_cancel() {
        let old = Under {
            window: 500,
            send_to: 500,
            version: 2,
        };
        let mut s = Source::new(9, 1, vec![201]);
        assert!(s.pointer(Some(old), 0, 0, true, &ATOMS).is_empty());
        assert_eq!(
            s.pointer(None, 0, 0, false, &ATOMS),
            vec![Out::End(SourceEnd::Cancelled)]
        );
    }

    #[test]
    fn no_finished_in_time_is_a_drop() {
        let mut s = Source::new(9, 1, vec![201]);
        s.pointer(Some(QT), 0, 0, true, &ATOMS);
        s.message(
            &Message::Status {
                target: 500,
                accept: true,
                action: 107,
            },
            &ATOMS,
        );
        s.pointer(Some(QT), 0, 0, false, &ATOMS);
        assert_eq!(s.give_up(), vec![Out::End(SourceEnd::Dropped)]);
        assert!(s.give_up().is_empty());
    }

    #[test]
    fn escape_leaves_the_target() {
        let mut s = Source::new(9, 1, vec![201]);
        s.pointer(Some(QT), 0, 0, true, &ATOMS);
        let out = s.cancel();
        assert!(matches!(sent(&out)[..], [Message::Leave { .. }]));
        assert!(s.done());
    }
}
