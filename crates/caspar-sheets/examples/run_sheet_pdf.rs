//! Writes a sample run sheet PDF: `cargo run -p caspar-sheets --example run_sheet_pdf -- out.pdf`.
use caspar_sheets::run_sheet::{export_pdf, Row, RunSheetSource};

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "run-sheet.pdf".into());
    let mut rows = vec![
        Row {
            label: "Opening titles".into(),
            kind: "MOVIE".into(),
            location: Row::location_of("Main", 1, 10),
            note: "Cue on presenter's \"good evening\".\nFade the music under.".into(),
            length: 32.0,
            ..Default::default()
        },
        Row {
            label: "Headlines".into(),
            kind: "GROUP".into(),
            length: 95.0,
            ..Default::default()
        },
    ];
    for i in 1..=30 {
        rows.push(Row {
            depth: 1,
            label: format!("Headline {i} – lower third with a long name that wraps"),
            kind: "TEMPLATE".into(),
            location: Row::location_of("Graphics", 2, 20),
            disabled: i % 7 == 0,
            length: 8.0,
            ..Default::default()
        });
    }
    let source = RunSheetSource {
        path: "/shows/Evening news.xml".into(),
        hard_out: "19:30:00".into(),
        rows,
    };
    match export_pdf(Some(&source), std::path::Path::new(&path)) {
        Ok(()) => println!("wrote {path}"),
        Err(e) => eprintln!("{e}"),
    }
}
