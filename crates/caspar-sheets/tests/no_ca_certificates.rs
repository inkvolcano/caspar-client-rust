//! Without CA certificates (no ca-certificates package) the relay and the
//! sheet reader still start, instead of panicking at `build()`. Its own test
//! binary, because it points the process's certificate store at an empty
//! file.
#![cfg(target_os = "linux")]

use caspar_sheets::project::SheetsProjectRegistry;
use caspar_sheets::relay::RelayClient;
use caspar_sheets::resolver::SheetDataResolver;
use caspar_sheets::{InstallerPacks, MemorySettings, Settings, TemplatePacks};
use std::sync::{Arc, RwLock};

#[test]
fn relay_and_resolver_start_without_ca_certificates() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty.pem");
    std::fs::write(&empty, "").unwrap();
    // The only test in this binary, so nothing else reads the store.
    std::env::set_var("SSL_CERT_FILE", &empty);
    std::env::set_var("SSL_CERT_DIR", dir.path());
    assert!(
        reqwest::Client::builder().build().is_err(),
        "the store should look empty to reqwest, or this test proves nothing"
    );

    let settings: Arc<dyn Settings> = Arc::new(MemorySettings::new());
    let packs: Arc<dyn TemplatePacks> = Arc::new(InstallerPacks::new(settings.clone()));
    let _relay = RelayClient::new(settings.clone(), packs);
    let registry = Arc::new(RwLock::new(SheetsProjectRegistry::default()));
    let _resolver = SheetDataResolver::new(settings, registry);
}
