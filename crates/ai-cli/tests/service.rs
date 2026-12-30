//! `6529-ai-cli service` on Linux, with a stand-in for `systemctl` that
//! says the system service is active.
#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

use serde_json::{json, Value};

/// A folder of the test's own: `bin` holds the stand-in, and the data
/// folder of someone whose home it is would be `.local/share/6529-ai`.
fn home(tag: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("ai-cli-service-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("bin")).unwrap();
    let systemctl = home.join("bin/systemctl");
    std::fs::write(&systemctl, "#!/bin/sh\necho active\n").unwrap();
    std::fs::set_permissions(&systemctl, std::fs::Permissions::from_mode(0o755)).unwrap();
    home
}

fn service(home: &PathBuf) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_6529-ai-cli"))
        .args(["service", "--json"])
        .env_clear()
        .env("HOME", home)
        .env("PATH", home.join("bin"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn a_service_whose_data_folder_this_account_cannot_read_is_not_called_starting() {
    let home = home("elsewhere");
    let v = service(&home);
    assert_eq!(v["state"], "unknown", "{v}");
    let line = v["lines"][0].as_str().unwrap();
    assert!(line.contains("sudo -u ai6529 6529-ai-cli --data /var/lib/6529-ai service"), "{line}");
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn a_service_that_has_not_answered_yet_is_starting() {
    let home = home("starting");
    let data = home.join(".local/share/6529-ai");
    std::fs::create_dir_all(data.join("run")).unwrap();
    assert_eq!(service(&home)["state"], "starting", "before it writes run/api.json");
    // A port that was free a moment ago, so nothing answers there.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let info = json!({"url": format!("http://127.0.0.1:{port}"), "token": "t", "pid": 1, "api": 1});
    std::fs::write(data.join("run/api.json"), info.to_string()).unwrap();
    assert_eq!(service(&home)["state"], "starting", "while its port refuses");
    std::fs::remove_dir_all(home).unwrap();
}
