//! Prints the screens as `caspar_screens::query` sees them.

fn main() {
    match caspar_screens::query() {
        Some(screens) => {
            println!("units: {:?}", screens.units);
            for s in &screens.screens {
                println!(
                    "{:<16} geometry {:?} available {:?} scale {:?}{}",
                    s.name,
                    s.geometry,
                    s.available,
                    s.scale,
                    if s.primary { " primary" } else { "" }
                );
            }
        }
        None => println!("the OS does not say where screens are"),
    }
}
