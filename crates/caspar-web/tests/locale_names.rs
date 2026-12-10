//! `QLocale(raw).name()` and, on Linux, `QLocale::system().name()` under
//! `LC_ALL`/`LC_MESSAGES`/`LANG`/`LANGUAGE`, against Qt 6.4.2
//! (`oracle/locale_names/build.sh` writes the golden file). The name is what
//! Accept-Language is built from.

use caspar_web::http::{linux_locale_name, qlocale_name};

#[test]
fn locale_names_match_qt() {
    let golden = include_str!("golden/locale_names.golden");
    let mut wrong = Vec::new();
    for line in golden.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let (got, want) = match f[0] {
            "name" => (qlocale_name(f[1]), f[2]),
            _ => {
                let vars = ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"];
                let got = linux_locale_name(|k| {
                    vars.iter()
                        .position(|v| *v == k)
                        .map(|i| f[1 + i].to_string())
                });
                (got, f[5])
            }
        };
        if got != want {
            wrong.push(format!("{line}: got {got}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
