//! Writes docs/accessibility-contrast.md: every text colour each theme paints
//! on each background, with its WCAG contrast ratio, plus the findings of the
//! large-font and high-contrast sweep (item 121).
//!
//! ```text
//! cargo run -p caspar-ui --example contrast_report > docs/accessibility-contrast.md
//! ```

use caspar_ui::color::Rgba;
use caspar_ui::theme::contrast::{pairs_of, Pair};
use caspar_ui::theme::high_contrast::{BLACK, WHITE};
use caspar_ui::theme::Theme;

const HEAD: &str = include_str!("contrast_report_head.md");

fn hex(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

fn table(name: &str, pairs: &[Pair]) {
    println!("### {name}\n");
    println!("| Text | Colour | On | Ratio | Needs | |");
    println!("|---|---|---|---:|---:|---|");
    for p in pairs {
        println!(
            "| {} | `{}` | `{}` | {:.2} | {} | {} |",
            p.what,
            hex(p.text),
            hex(p.background),
            p.ratio(),
            p.needs,
            if p.passes() { "pass" } else { "**FAIL**" }
        );
    }
    println!();
}

fn main() {
    print!("{HEAD}");
    for theme in Theme::ALL {
        table(theme.name(), &pairs_of(&theme.palette()));
    }
    table("High Contrast Black", &pairs_of(&BLACK.palette()));
    table("High Contrast White", &pairs_of(&WHITE.palette()));
}
