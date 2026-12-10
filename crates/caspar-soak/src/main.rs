//! `caspar-soak`: see `README.md`.
#![deny(missing_docs)]
#![forbid(unsafe_code)]

use caspar_soak::args::{parse, Action, USAGE};

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let program = std::env::current_exe().unwrap_or_else(|_| "caspar-soak".into());
    match parse(&arguments, program) {
        Ok(Action::Help) => print!("{USAGE}"),
        Ok(Action::FakeServer { osc_port, stats }) => {
            if let Err(error) = caspar_soak::fake_server::run(osc_port, stats) {
                eprintln!("fake-server: {error}");
                std::process::exit(2);
            }
        }
        Ok(Action::Window(config)) => match caspar_soak::window::run(&config) {
            Ok(report) => {
                println!();
                print!(
                    "{}",
                    caspar_soak::window::window_summary(&config, &report.samples, &report.verdict)
                );
                if !report.verdict.passed() {
                    std::process::exit(1);
                }
            }
            Err(error) => {
                eprintln!("caspar-soak: {error}");
                std::process::exit(2);
            }
        },
        Ok(Action::Soak(config)) => match caspar_soak::soak::run(&config) {
            Ok(report) => {
                println!();
                print!(
                    "{}",
                    caspar_soak::soak::summary_markdown(&config, &report.samples, &report.verdict)
                );
                if !report.verdict.passed() {
                    std::process::exit(1);
                }
            }
            Err(error) => {
                eprintln!("caspar-soak: {error}");
                std::process::exit(2);
            }
        },
        Err(error) => {
            eprintln!("caspar-soak: {error}");
            std::process::exit(2);
        }
    }
}
