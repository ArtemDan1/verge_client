use std::sync::{Arc, Mutex};

use verge_tunnel::dns::{NetworkSetup, Run};
use verge_tunnel::tunnel::Dns;

type Calls = Arc<Mutex<Vec<String>>>;

/// Поддельный `networksetup`.
fn fake(current: &'static str) -> (Calls, Run) {
    let calls = Calls::default();
    let log = calls.clone();
    let run = Box::new(move |args: &[&str]| {
        log.lock().unwrap().push(args.join(" "));
        Ok(match args[0] {
            "-listallnetworkservices" => "An asterisk (*) denotes that a network service is disabled.\nWi-Fi\nThunderbolt Bridge\n".into(),
            "-getdnsservers" => current.into(),
            _ => String::new(),
        })
    });
    (calls, run)
}

fn changes(calls: &Calls) -> Vec<String> {
    calls.lock().unwrap().iter().filter(|c| c.starts_with("-setdnsservers")).cloned().collect()
}

#[test]
fn override_and_restore() {
    let dir = tempfile::tempdir().unwrap();
    let (calls, run) = fake("192.168.1.1\n8.8.8.8\n");
    let mut dns = NetworkSetup::new(dir.path().join("dns"), run);
    dns.set("Wi-Fi").unwrap();
    dns.restore();
    dns.restore();
    assert_eq!(changes(&calls), ["-setdnsservers Wi-Fi 1.1.1.1", "-setdnsservers Wi-Fi 192.168.1.1 8.8.8.8"]);
}

#[test]
fn saved_dns_is_restored_on_start() {
    let dir = tempfile::tempdir().unwrap();
    let saved = dir.path().join("dns");
    let (_, run) = fake("There aren't any DNS Servers set on Wi-Fi.\n");
    // Демон убит, не успев вернуть DNS.
    NetworkSetup::new(saved.clone(), run).set("Wi-Fi").unwrap();
    let (calls, run) = fake("1.1.1.1\n");
    NetworkSetup::new(saved.clone(), run);
    assert_eq!(changes(&calls), ["-setdnsservers Wi-Fi empty"]);
    assert!(!saved.exists());
}

#[test]
fn unknown_network_service_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (calls, run) = fake("");
    let mut dns = NetworkSetup::new(dir.path().join("dns"), run);
    assert!(dns.set("-setwebproxy").is_err());
    assert!(changes(&calls).is_empty());
}

#[test]
fn failed_restore_does_not_forget_the_original_dns() {
    let dir = tempfile::tempdir().unwrap();
    let saved = dir.path().join("dns");
    let (_, run) = fake("192.168.1.1\n");
    NetworkSetup::new(saved.clone(), run).set("Wi-Fi").unwrap();
    // После перезагрузки вернуть DNS с первого раза не вышло.
    let calls = Calls::default();
    let log = calls.clone();
    // Падают обе первые попытки: при старте демона и перед новой подменой.
    let mut failures = 2;
    let run: Run = Box::new(move |args| {
        log.lock().unwrap().push(args.join(" "));
        if args[0] == "-setdnsservers" && failures > 0 {
            failures -= 1;
            return Err(std::io::Error::other("не готово"));
        }
        Ok(match args[0] {
            "-listallnetworkservices" => "header\nWi-Fi\n".into(),
            "-getdnsservers" => "1.1.1.1\n".into(),
            _ => String::new(),
        })
    });
    let mut dns = NetworkSetup::new(saved.clone(), run);
    dns.set("Wi-Fi").unwrap();
    dns.restore();
    assert_eq!(changes(&calls).last().unwrap(), "-setdnsservers Wi-Fi 192.168.1.1");
}
