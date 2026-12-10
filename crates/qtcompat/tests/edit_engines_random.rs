//! Random edit, undo and redo sequences on `LineControl`: nothing panics and
//! the cursor and selection stay inside the text (deep review batch 12: a
//! redo left the selection start at -1).

use qtcompat::line_control::LineControl;

/// A small xorshift, so the sequences are the same on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn check(c: &LineControl, step: &str) {
    let len = c.chars().len();
    assert!(
        c.cursor() <= len,
        "{step}: cursor {} past {len}",
        c.cursor()
    );
    assert!(
        c.anchor() <= len,
        "{step}: anchor {} past {len}",
        c.anchor()
    );
    assert_eq!(
        c.has_selected_text(),
        c.anchor() != c.cursor(),
        "{step}: selection {}..{} vs has_selected_text",
        c.anchor(),
        c.cursor()
    );
    let _ = c.selected_text();
}

// difference: qtcompat/line-control-redo-cursor-clamped
#[test]
fn random_edits_with_undo_and_redo_keep_the_selection_inside_the_text() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..500 {
        let mut c = LineControl::new("hello world");
        let mut log = Vec::new();
        for _ in 0..40 {
            let len = c.chars().len();
            let op = rng.next(14);
            let pos = rng.next(len as u64 + 1) as usize;
            log.push(format!("{op}@{pos}"));
            match op {
                0 => c.insert("ab"),
                1 => c.backspace(),
                2 => c.del(),
                3 => c.undo(),
                4 => c.redo(),
                5 => c.undo(),
                6 => c.redo(),
                7 => c.move_cursor(pos, true),
                8 => c.move_cursor(pos, false),
                9 => c.select_all(),
                10 => c.cursor_word_backward(true),
                11 => c.paste("x y"),
                12 => {
                    let _ = c.cut();
                }
                _ => c.double_click(pos),
            }
            check(&c, &log.join(" "));
        }
    }
}

/// The same for the multi-line engine (`QTextDocument` undo).
#[test]
fn random_text_edits_with_undo_and_redo_keep_the_cursor_inside_the_text() {
    use qtcompat::text_control::TextControl;
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for _ in 0..500 {
        let mut c = TextControl::new("hello\nworld");
        let mut log = Vec::new();
        for _ in 0..40 {
            let len = c.text().chars().count();
            let op = rng.next(14);
            let pos = rng.next(len as u64 + 1) as usize;
            log.push(format!("{op}@{pos}"));
            match op {
                0 => c.insert_text("ab"),
                1 => c.delete_previous_char(),
                2 => c.delete_char(),
                3 | 5 => c.undo(),
                4 | 6 => c.redo(),
                7 => c.set_cursor(pos, true),
                8 => c.set_cursor(pos, false),
                9 => c.select_all(),
                10 => c.insert_block(),
                11 => c.paste("x\ny"),
                12 => {
                    let _ = c.cut();
                }
                _ => c.triple_click(pos),
            }
            let len = c.text().chars().count();
            let step = log.join(" ");
            assert!(
                c.position() <= len,
                "{step}: cursor {} past {len}",
                c.position()
            );
            assert!(
                c.anchor() <= len,
                "{step}: anchor {} past {len}",
                c.anchor()
            );
            let _ = c.selected_text();
        }
    }
}
