//! Accept-Language from the environment on Linux, as Qt's system locale
//! reads it (LC_ALL, then LC_MESSAGES, then LANG; LANGUAGE's first entry wins
//! unless the locale is C). Its own test binary with a single test, because
//! it changes the process environment. Added by mutation testing (item 364).

#![cfg(all(unix, not(target_os = "macos")))]

use caspar_web::http::system_accept_language;

#[test]
fn accept_language_follows_the_locale_variables() {
    let set = |lang: &str, lc_all: &str, lc_messages: &str, language: &str| {
        for (k, v) in [
            ("LANG", lang),
            ("LC_ALL", lc_all),
            ("LC_MESSAGES", lc_messages),
            ("LANGUAGE", language),
        ] {
            if v.is_empty() {
                std::env::remove_var(k);
            } else {
                std::env::set_var(k, v);
            }
        }
        system_accept_language()
    };
    assert_eq!(set("", "", "", ""), "en,*");
    assert_eq!(set("nl_NL.UTF-8", "", "", ""), "nl-NL,en,*");
    assert_eq!(set("nl_NL.UTF-8", "de_DE.UTF-8", "", ""), "de-DE,en,*");
    assert_eq!(set("nl_NL.UTF-8", "", "fr_FR.UTF-8", ""), "fr-FR,en,*");
    assert_eq!(
        set("nl_NL.UTF-8", "de_DE.UTF-8", "fr_FR.UTF-8", ""),
        "de-DE,en,*"
    );
    assert_eq!(set("nl_NL.UTF-8", "", "", "sv:da"), "sv-SE,en,*");
    // Qt 6.4.2 (oracle/locale_names/build/system run with these variables):
    // an unknown first LANGUAGE entry gives the C locale, and LANGUAGE wins
    // over a C locale too.
    assert_eq!(set("nl_NL.UTF-8", "", "", "xx:da"), "en,*");
    assert_eq!(set("C.UTF-8", "", "", "sv"), "sv-SE,en,*");
    assert_eq!(set("en_GB.UTF-8", "", "", ""), "en-GB,*");
}
