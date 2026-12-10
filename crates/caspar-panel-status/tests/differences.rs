//! Tests for the entries of this crate's DIFFERENCES.md that no other test
//! names (item 219).

use caspar_panel_status::hover_note::{self, HoverSource};

struct Item {
    image: &'static str,
    note: &'static str,
}

impl HoverSource for Item {
    fn reference_image(&self) -> &str {
        self.image
    }
    fn note(&self) -> &str {
        self.note
    }
}

/// Hovers a button carrying `item` for a few frames and returns the texts
/// and the textures painted.
fn hover(item: &Item, picture: hover_note::Picture) -> (Vec<String>, Vec<egui::TextureId>) {
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut texts = Vec::new();
    let mut textures = Vec::new();
    for frame in 0..4 {
        // The pointer comes to rest on the button in frame 1; the tooltip
        // shows once it has rested Qt's wake-up delay.
        let events = if frame == 1 {
            vec![egui::Event::PointerMoved(egui::pos2(30.0, 15.0))]
        } else {
            vec![]
        };
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(frame as f64),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let response = ui.add_sized([100.0, 30.0], egui::Button::new("Key"));
            hover_note::attach(
                ui,
                response,
                item,
                picture,
                "Drag to reorder",
                egui::vec2(-2.0, 2.0),
                true,
            );
        });
        output.textures_delta.clear();
        if frame == 3 {
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut texts, &mut textures);
            }
        }
    }
    (texts, textures)
}

fn collect(shape: &egui::Shape, texts: &mut Vec<String>, textures: &mut Vec<egui::TextureId>) {
    match shape {
        egui::Shape::Text(t) => texts.push(t.galley.text().to_string()),
        egui::Shape::Mesh(m) => textures.push(m.texture_id),
        egui::Shape::Rect(r) => {
            if let Some(brush) = &r.brush {
                textures.push(brush.fill_texture_id);
            }
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, texts, textures)),
        _ => {}
    }
}

// difference: panel-status/reference-picture-hover
#[test]
fn the_hover_shows_the_hosts_picture_the_note_and_the_hint() {
    let picture = egui::TextureId::User(7);
    let item = Item {
        image: "data:image/png;base64,AAAA",
        note: "  Check the lower third  ",
    };
    let (texts, textures) = hover(&item, Some(picture));
    assert!(textures.contains(&picture), "{textures:?}");
    assert!(texts.iter().any(|t| t == "Note:"), "{texts:?}");
    assert!(
        texts.iter().any(|t| t == "Check the lower third"),
        "{texts:?}"
    );
    assert!(texts.iter().any(|t| t == "Drag to reorder"), "{texts:?}");
    // No Qt tooltip HTML anywhere.
    assert!(!texts.iter().any(|t| t.contains('<')), "{texts:?}");

    // A picture the host could not decode is left out; the note stays.
    let (texts, textures) = hover(&item, None);
    assert!(!textures.contains(&picture));
    assert!(texts.iter().any(|t| t == "Note:"), "{texts:?}");
}

/// The panel's own badge colour before it used `caspar_common` (the
/// stand-in removed by item 83): double-precision HSL at the defaults.
fn stand_in_badge_colour(channel: i32) -> [u8; 3] {
    let h = channel as f64 * 137.508 + 120.0;
    let hue = (h - ((h / 360.0) as i32) as f64 * 360.0) / 360.0;
    let (s, l) = (0.65, 0.30);
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        let v = if 6.0 * t < 1.0 {
            p + (q - p) * 6.0 * t
        } else if 2.0 * t < 1.0 {
            q
        } else if 3.0 * t < 2.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        let wide = (v * 65535.0).round() as u32;
        ((wide - (wide >> 8) + 0x80) >> 8) as u8
    };
    [
        channel(hue + 1.0 / 3.0),
        channel(hue),
        channel(hue - 1.0 / 3.0),
    ]
}

// difference: panel-status/no-stand-ins-left
#[test]
fn the_shared_badge_colour_matches_the_old_stand_in_on_channels_0_to_999() {
    for channel in 0..1000 {
        let [r, g, b] = stand_in_badge_colour(channel);
        assert_eq!(
            caspar_panel_status::activity::badge_colour(channel),
            egui::Color32::from_rgb(r, g, b),
            "channel {channel}"
        );
    }
}
