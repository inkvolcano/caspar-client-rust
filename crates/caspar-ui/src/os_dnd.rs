//! Rows and Library entries dragged to and from other programs: the C++
//! client, or a second window (EL-14b, `docs/egui-limits.md`), on X11,
//! Wayland and Windows.
//!
//! egui's drag and drop lives inside the window. [`caspar_dnd`] carries a
//! drag across the operating system in the C++ client's MIME formats; this
//! module joins the two:
//!
//! - **Out.** A rundown row drag copies the rows, as `mouseMoveEvent` does
//!   (`copySelectedItems`, so the clipboard holds them). When the pointer
//!   leaves the window with the button held, the rows (or the Library
//!   entries) are offered to other programs. The window's own drag goes on
//!   underneath, so coming back and letting go is still an ordinary drop.
//! - **In.** Another program's drag over the window becomes an egui drag
//!   with a [`DragPayload`], the pointer follows it, and letting go is a
//!   release: the rundown panel's own drop code takes it from there, drop
//!   line and all. Files from a file manager become egui's hovered and
//!   dropped files, as winit gave them before.

use caspar_dnd::{DragData, OsDnd, SourceEnd, TargetEvent};
use caspar_panel_library::LibraryDrag;
use caspar_panel_rundown::model::DragPayload;
use eframe::egui::{self, DragAndDrop, Event, PointerButton, Pos2, RawInput};

/// Where events go for a pointer that is nowhere on the window: a release
/// there drops on nothing.
const NOWHERE: Pos2 = Pos2::new(-100_000.0, -100_000.0);

/// The window's drags with other programs.
#[derive(Default)]
pub struct OsDrags {
    dnd: Option<OsDnd>,
    tried: bool,
    /// What the current drag out of the window carries, once worked out.
    outgoing: Option<Outgoing>,
    /// Another program's drag is over the window.
    incoming: Option<Incoming>,
    /// Input to hand egui at the next frame.
    pending: Vec<Event>,
}

struct Outgoing {
    /// Which egui drag it is (the payload's address while it lives).
    key: usize,
    started: bool,
}

struct Incoming {
    own: bool,
    files: Vec<std::path::PathBuf>,
    placeholder: bool,
}

impl OsDrags {
    /// Starts drag and drop with other programs for the window, once. Where
    /// the OS has no backend, the window keeps egui's own (in-window) drags.
    pub fn attach(
        &mut self,
        window: &(impl raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle),
        ctx: &egui::Context,
    ) {
        if std::mem::replace(&mut self.tried, true) {
            return;
        }
        let repaint = ctx.clone();
        self.dnd = OsDnd::attach(
            window,
            std::sync::Arc::new(move || repaint.request_repaint()),
        );
        if self.dnd.is_none() {
            log::debug!("Drag and drop with other programs is not available here");
        }
    }

    /// Whether another program's drag is over the window.
    pub fn incoming(&self) -> bool {
        self.incoming.is_some()
    }

    /// `eframe::App::raw_input_hook`: what other programs' drags did over
    /// the window, as egui input.
    pub fn raw_input(&mut self, ctx: &egui::Context, raw: &mut RawInput) {
        let events = match self.dnd.as_mut() {
            Some(dnd) => {
                // Wayland gives positions in the surface's logical units.
                if let Some(scale) = ctx.input(|i| i.viewport().native_pixels_per_point) {
                    dnd.set_scale(scale);
                }
                dnd.take_events()
            }
            None => Vec::new(),
        };
        // A press the window heard itself means no other program's drag is
        // over it any more, whatever that program said (it may have died
        // mid-drag without a leave).
        let pressed = raw
            .events
            .iter()
            .any(|e| matches!(e, Event::PointerButton { pressed: true, .. }));
        if pressed {
            if let Some(incoming) = self.incoming.take() {
                if incoming.placeholder {
                    DragAndDrop::clear_payload(ctx);
                }
            }
        }
        // egui-winit no longer has the hovered files (they come here), and
        // what is written into one frame's input is gone in the next: hand
        // them over every frame while they are over the window.
        if let Some(incoming) = self.incoming.as_ref() {
            raw.hovered_files = hovered(&incoming.files);
        }
        raw.events.append(&mut self.pending);
        let ppp = ctx.pixels_per_point();
        for event in events {
            self.target_event(ctx, raw, event, ppp);
        }
    }

    fn target_event(
        &mut self,
        ctx: &egui::Context,
        raw: &mut RawInput,
        event: TargetEvent,
        ppp: f32,
    ) {
        let modifiers = ctx.input(|i| i.modifiers);
        match event {
            TargetEvent::Enter { formats, own } => {
                let placeholder = !own
                    && placeholder(&formats).is_some_and(|p| {
                        DragAndDrop::set_payload(ctx, p);
                        true
                    });
                self.incoming = Some(Incoming {
                    own,
                    files: Vec::new(),
                    placeholder,
                });
            }
            TargetEvent::Files(paths) => {
                raw.hovered_files = paths
                    .iter()
                    .map(|p| egui::HoveredFile {
                        path: Some(p.clone()),
                        mime: String::new(),
                    })
                    .collect();
                if let Some(incoming) = self.incoming.as_mut() {
                    incoming.files = paths;
                }
            }
            TargetEvent::Over(at) => {
                let pos = Pos2::new(at.x / ppp, at.y / ppp);
                raw.events.push(Event::PointerMoved(pos));
                if let Some(incoming) = self.incoming.as_ref() {
                    raw.hovered_files = hovered(&incoming.files);
                }
            }
            TargetEvent::Leave => {
                if let Some(incoming) = self.incoming.take() {
                    if incoming.placeholder {
                        DragAndDrop::clear_payload(ctx);
                    }
                    if !incoming.own {
                        raw.events.push(Event::PointerGone);
                    }
                }
                raw.hovered_files.clear();
            }
            TargetEvent::Drop { at, data, own } => {
                let incoming = self.incoming.take();
                let pos = Pos2::new(at.x / ppp, at.y / ppp);
                raw.events.push(Event::PointerMoved(pos));
                if !own {
                    match dropped(&data) {
                        Some(payload) => DragAndDrop::set_payload(ctx, payload),
                        None => DragAndDrop::clear_payload(ctx),
                    }
                }
                let files = incoming.map(|i| i.files).unwrap_or_default();
                raw.dropped_files = files
                    .into_iter()
                    .map(|p| std::sync::Arc::new(PathFile(p)) as egui::DroppedFileHandle)
                    .collect();
                raw.hovered_files.clear();
                raw.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers,
                });
            }
        }
    }

    /// After the frame: a drag whose pointer has left the window, or is over
    /// another program's window on top of it, is copied and offered to
    /// other programs.
    pub fn after_frame(
        &mut self,
        ctx: &egui::Context,
        rundown: &mut crate::rundown_vm::CoreRundownVm,
    ) {
        if let Some(dnd) = self.dnd.as_mut() {
            if let Some(end) = dnd.take_source_end() {
                let hears = dnd.hears_release();
                self.source_ended(ctx, end, hears);
            }
        }
        let rows = DragAndDrop::payload::<DragPayload>(ctx);
        let library = DragAndDrop::payload::<LibraryDrag>(ctx);
        let key = rows
            .as_ref()
            .map(|p| std::sync::Arc::as_ptr(p) as *const u8 as usize)
            .or_else(|| {
                library
                    .as_ref()
                    .map(|p| std::sync::Arc::as_ptr(p) as *const u8 as usize)
            });
        let Some(key) = key else {
            self.outgoing = None;
            return;
        };
        if self.incoming.is_some() {
            return;
        }
        if self.outgoing.as_ref().map(|o| o.key) != Some(key) {
            self.outgoing = Some(Outgoing {
                key,
                started: false,
            });
        }
        let Some(dnd) = self.dnd.as_mut() else {
            return;
        };
        let Some(out) = self.outgoing.as_mut() else {
            return;
        };
        if out.started || dnd.dragging() {
            return;
        }
        let (down, pos) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
        if !down {
            return;
        }
        if !leaves_window(dnd.pointer_over_own_window(), pos, ctx.content_rect()) {
            return;
        }
        // Only now, as the drag goes to other programs, are the rows copied
        // (a C++ rundown that takes the drop reads the clipboard). A drag
        // that stays inside leaves the clipboard alone.
        let data = match (rows.as_deref(), library.as_deref()) {
            (
                Some(DragPayload::RundownItems {
                    source,
                    items,
                    linked_clone,
                }),
                _,
            ) => rundown.drag_started(*source, items).map(|xml| {
                let mut data = DragData::new(caspar_dnd::RUNDOWN_ITEM, xml);
                if *linked_clone {
                    data.set(caspar_dnd::RUNDOWN_CLONE, "1");
                }
                data
            }),
            (_, Some(drag)) => Some(DragData::new(drag.mime, drag.data.clone())),
            _ => None,
        };
        // One try per drag: rows that cannot be copied are not offered.
        out.started = match data {
            Some(data) => dnd.start_drag(data),
            None => true,
        };
    }

    fn source_ended(&mut self, ctx: &egui::Context, end: SourceEnd, hears_release: bool) {
        // Only the drag that went out ends here: the operator may already
        // be on the next one (on X11 the end comes after the target read
        // the data).
        if !self.outgoing.as_ref().is_some_and(|o| o.started) {
            return;
        }
        // Where the window did not see the button go up (Windows, macOS:
        // the OS drag had the pointer), it is let go nowhere, so the drag
        // ends.
        if !hears_release
            && end != SourceEnd::OverOwnWindow
            && ctx.input(|i| i.pointer.primary_down())
        {
            self.pending.push(Event::PointerButton {
                pos: NOWHERE,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            self.pending.push(Event::PointerGone);
            ctx.request_repaint();
        }
    }
}

/// Whether a drag held down at `pos` has gone to other programs: the
/// window system's word on the top window under the pointer when it has one
/// (another program's window lying on top of this one takes the drag even
/// inside this window's rect), the window's rect otherwise.
fn leaves_window(over_own: Option<bool>, pos: Option<egui::Pos2>, rect: egui::Rect) -> bool {
    match over_own {
        Some(own) => !own,
        None => pos.is_none_or(|p| !rect.contains(p)),
    }
}

/// A file another program dropped, as winit's own `NativeFile`.
#[derive(Debug)]
struct PathFile(std::path::PathBuf);

impl egui::DroppedFile for PathFile {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn hovered(files: &[std::path::PathBuf]) -> Vec<egui::HoveredFile> {
    files
        .iter()
        .map(|p| egui::HoveredFile {
            path: Some(p.clone()),
            mime: String::new(),
        })
        .collect()
}

/// What a drag from another program is while it is only over the window:
/// its kind, without the data (X11 hands that over at the drop).
fn placeholder(formats: &[String]) -> Option<DragPayload> {
    let has = |m: &str| formats.iter().any(|f| f == m);
    if has(caspar_dnd::RUNDOWN_ITEM) {
        Some(DragPayload::OtherClientRows {
            xml: String::new(),
            linked_clone: has(caspar_dnd::RUNDOWN_CLONE),
        })
    } else if has(caspar_dnd::LIBRARY_ITEM) {
        Some(DragPayload::LibraryItem(String::new()))
    } else if has(caspar_dnd::LIBRARY_DATA_ITEM) {
        Some(DragPayload::LibraryData(String::new()))
    } else {
        None
    }
}

/// `dropMimeData`'s order: Library entries first, then rows.
fn dropped(data: &DragData) -> Option<DragPayload> {
    if let Some(text) = data.text(caspar_dnd::LIBRARY_ITEM) {
        Some(DragPayload::LibraryItem(text))
    } else if let Some(xml) = data.text(caspar_dnd::RUNDOWN_ITEM) {
        Some(DragPayload::OtherClientRows {
            xml,
            linked_clone: data.has(caspar_dnd::RUNDOWN_CLONE),
        })
    } else {
        data.text(caspar_dnd::LIBRARY_DATA_ITEM)
            .map(DragPayload::LibraryData)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use caspar_dnd::Position;

    fn drags() -> (OsDrags, egui::Context) {
        let ctx = egui::Context::default();
        (OsDrags::default(), ctx)
    }

    fn feed(d: &mut OsDrags, ctx: &egui::Context, events: Vec<TargetEvent>) -> RawInput {
        let mut raw = RawInput::default();
        for e in events {
            d.target_event(ctx, &mut raw, e, 2.0);
        }
        raw
    }

    #[test]
    fn rows_from_the_cpp_client_are_a_drag_then_a_release() {
        let (mut d, ctx) = drags();
        let raw = feed(
            &mut d,
            &ctx,
            vec![
                TargetEvent::Enter {
                    formats: vec![
                        caspar_dnd::RUNDOWN_ITEM.into(),
                        caspar_dnd::RUNDOWN_CLONE.into(),
                    ],
                    own: false,
                },
                TargetEvent::Over(Position { x: 200.0, y: 100.0 }),
            ],
        );
        assert_eq!(
            raw.events,
            vec![Event::PointerMoved(Pos2::new(100.0, 50.0))]
        );
        assert_eq!(
            DragPayload::from_dnd(&ctx),
            Some(DragPayload::OtherClientRows {
                xml: String::new(),
                linked_clone: true
            })
        );
        assert!(d.incoming());
        let mut data = DragData::new(caspar_dnd::RUNDOWN_ITEM, "<items></items>\0\0");
        data.set(caspar_dnd::RUNDOWN_CLONE, "1");
        let raw = feed(
            &mut d,
            &ctx,
            vec![TargetEvent::Drop {
                at: Position { x: 200.0, y: 120.0 },
                data,
                own: false,
            }],
        );
        assert_eq!(
            DragPayload::from_dnd(&ctx),
            Some(DragPayload::OtherClientRows {
                xml: "<items></items>".into(),
                linked_clone: true
            })
        );
        assert!(matches!(
            raw.events[..],
            [
                Event::PointerMoved(_),
                Event::PointerButton {
                    pressed: false,
                    button: PointerButton::Primary,
                    ..
                }
            ]
        ));
        assert!(!d.incoming());
    }

    #[test]
    fn a_window_on_top_takes_the_drag_inside_the_rect() {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let inside = Some(egui::pos2(400.0, 300.0));
        let beyond = Some(egui::pos2(900.0, 300.0));
        // The C++ window covers the spot: the drag goes out.
        assert!(leaves_window(Some(false), inside, rect));
        assert!(!leaves_window(Some(true), inside, rect));
        // The window system knows best, even where the rect says otherwise.
        assert!(!leaves_window(Some(true), beyond, rect));
        // No word from it (Wayland): the rect.
        assert!(!leaves_window(None, inside, rect));
        assert!(leaves_window(None, beyond, rect));
        assert!(leaves_window(None, None, rect));
    }

    // difference: ui/drag-leaves-clipboard-alone
    #[test]
    fn a_row_drag_that_stays_leaves_the_clipboard_alone() {
        let mut vm = crate::rundown_vm::CoreRundownVm::in_memory();
        vm.edit(|r| {
            r.tree_mut().insert(
                None,
                0,
                crate::rundown_vm::new_item("MOVIE", "a", "a", "Server").unwrap(),
            );
        });
        let tab = vm.active_tab().unwrap();
        let row = vm.tab_rows(tab)[0].id;
        let before = vm.workspace().clipboard_text();
        let (mut d, ctx) = drags();
        DragAndDrop::set_payload(
            &ctx,
            DragPayload::RundownItems {
                source: caspar_panel_rundown::model::TabId(tab.0),
                items: vec![row],
                linked_clone: false,
            },
        );
        // A frame with the button down and the pointer outside the window:
        // with no window system to hand the drag to, nothing is copied.
        let mut raw = RawInput::default();
        raw.events
            .push(Event::PointerMoved(egui::pos2(5000.0, 5000.0)));
        raw.events.push(Event::PointerButton {
            pos: egui::pos2(5000.0, 5000.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        ctx.begin_pass(raw);
        d.after_frame(&ctx, &mut vm);
        ctx.end_pass().textures_delta.clear();
        assert_eq!(vm.workspace().clipboard_text(), before);
    }

    #[test]
    fn a_drag_that_leaves_takes_its_payload_with_it() {
        let (mut d, ctx) = drags();
        feed(
            &mut d,
            &ctx,
            vec![
                TargetEvent::Enter {
                    formats: vec![caspar_dnd::LIBRARY_ITEM.into()],
                    own: false,
                },
                TargetEvent::Leave,
            ],
        );
        assert_eq!(DragPayload::from_dnd(&ctx), None);
    }

    #[test]
    fn the_windows_own_drag_keeps_its_payload() {
        let (mut d, ctx) = drags();
        let own = DragPayload::RundownItems {
            source: caspar_panel_rundown::model::TabId(1),
            items: vec![],
            linked_clone: false,
        };
        DragAndDrop::set_payload(&ctx, own.clone());
        let raw = feed(
            &mut d,
            &ctx,
            vec![
                TargetEvent::Enter {
                    formats: vec![caspar_dnd::RUNDOWN_ITEM.into()],
                    own: true,
                },
                TargetEvent::Drop {
                    at: Position { x: 10.0, y: 10.0 },
                    data: DragData::new(caspar_dnd::RUNDOWN_ITEM, "<items/>"),
                    own: true,
                },
            ],
        );
        assert_eq!(DragPayload::from_dnd(&ctx), Some(own));
        assert_eq!(raw.events.len(), 2);
    }

    #[test]
    fn files_are_hovered_then_dropped() {
        let (mut d, ctx) = drags();
        let path = std::path::PathBuf::from("/tmp/logo.png");
        let raw = feed(
            &mut d,
            &ctx,
            vec![
                TargetEvent::Enter {
                    formats: vec![caspar_dnd::URI_LIST.into()],
                    own: false,
                },
                TargetEvent::Files(vec![path.clone()]),
                TargetEvent::Over(Position { x: 1.0, y: 1.0 }),
            ],
        );
        assert_eq!(raw.hovered_files[0].path.as_ref(), Some(&path));
        assert_eq!(DragPayload::from_dnd(&ctx), None);
        let raw = feed(
            &mut d,
            &ctx,
            vec![TargetEvent::Drop {
                at: Position { x: 1.0, y: 1.0 },
                data: DragData::default(),
                own: false,
            }],
        );
        assert_eq!(raw.dropped_files[0].path(), path.as_path());
    }

    #[test]
    fn hovered_files_stay_in_frames_without_a_move() {
        let (mut d, ctx) = drags();
        let path = std::path::PathBuf::from("/tmp/logo.png");
        feed(
            &mut d,
            &ctx,
            vec![
                TargetEvent::Enter {
                    formats: vec![caspar_dnd::URI_LIST.into()],
                    own: false,
                },
                TargetEvent::Files(vec![path.clone()]),
            ],
        );
        // A repaint (a clock) with nothing from the other program.
        let mut raw = RawInput::default();
        d.raw_input(&ctx, &mut raw);
        assert_eq!(raw.hovered_files.len(), 1);
        assert_eq!(raw.hovered_files[0].path.as_ref(), Some(&path));
    }

    #[test]
    fn a_press_in_the_window_ends_a_drag_whose_program_went_away() {
        let (mut d, ctx) = drags();
        feed(
            &mut d,
            &ctx,
            vec![TargetEvent::Enter {
                formats: vec![caspar_dnd::RUNDOWN_ITEM.into()],
                own: false,
            }],
        );
        assert!(d.incoming());
        let mut raw = RawInput::default();
        raw.events.push(Event::PointerButton {
            pos: Pos2::new(5.0, 5.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        d.raw_input(&ctx, &mut raw);
        assert!(!d.incoming());
        assert_eq!(DragPayload::from_dnd(&ctx), None);
    }

    #[test]
    fn a_late_end_leaves_the_next_drag_alone() {
        let (mut d, ctx) = drags();
        // The next drag has not gone out: an end now is the last one's.
        d.outgoing = Some(Outgoing {
            key: 1,
            started: false,
        });
        d.source_ended(&ctx, SourceEnd::Dropped, false);
        assert!(d.pending.is_empty());
        assert!(!d.outgoing.as_ref().unwrap().started);
    }

    #[test]
    fn only_a_window_that_missed_the_release_is_told() {
        let press = |ctx: &egui::Context| {
            let mut raw = RawInput::default();
            raw.events.push(Event::PointerButton {
                pos: Pos2::new(5.0, 5.0),
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
            ctx.begin_pass(raw);
        };
        for (hears, told) in [(false, true), (true, false)] {
            let (mut d, ctx) = drags();
            press(&ctx);
            d.outgoing = Some(Outgoing {
                key: 1,
                started: true,
            });
            d.source_ended(&ctx, SourceEnd::Cancelled, hears);
            assert_eq!(!d.pending.is_empty(), told, "hears_release {hears}");
        }
    }

    #[test]
    fn library_entries_win_over_rows_as_in_drop_mime_data() {
        let mut data = DragData::new(caspar_dnd::RUNDOWN_ITEM, "<items/>");
        data.set(caspar_dnd::LIBRARY_ITEM, "<treeWidgetVideo>,,x");
        assert_eq!(
            dropped(&data),
            Some(DragPayload::LibraryItem("<treeWidgetVideo>,,x".into()))
        );
        assert_eq!(placeholder(&["text/plain".into()]), None);
    }
}
