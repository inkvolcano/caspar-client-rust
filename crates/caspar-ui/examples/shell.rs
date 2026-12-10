//! Opens the shell with configuration rows given on the command line, on top
//! of the new-database defaults, to look at a layout or theme without a
//! database. The rundown starts with a few example rows:
//!
//! ```text
//! cargo run -p caspar-ui --example shell -- Theme=Light PanelSpan_Library=1
//! ```

fn main() -> eframe::Result {
    let mut config = caspar_ui::config::Config::schema_defaults();
    for arg in std::env::args().skip(1) {
        if let Some((name, value)) = arg.split_once('=') {
            config.set(name, value);
        }
    }
    caspar_ui::run(caspar_ui::Options {
        config: Some(config),
        demo: true,
        ..Default::default()
    })
}
