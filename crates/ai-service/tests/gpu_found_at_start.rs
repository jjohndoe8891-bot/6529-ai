//! What the service gives models when nvidia-smi takes a while to answer
//! as it starts, as it does on a computer whose GPU driver isn't loaded
//! yet. The real program runs with a stand-in nvidia-smi first on PATH,
//! until it logs the memory it gives models, before it opens a port.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The service's line on the memory it gives models, when nvidia-smi
/// answers after `seconds` with one H200.
fn budget_line(seconds: u32) -> String {
    let dir: PathBuf = std::env::temp_dir().join(format!("ai-service-gpu-{}-{seconds}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let smi = dir.join("nvidia-smi");
    std::fs::write(&smi, format!("#!/bin/sh\nsleep {seconds}\necho 'NVIDIA H200, 143771'\n")).unwrap();
    std::fs::set_permissions(&smi, std::fs::Permissions::from_mode(0o755)).unwrap();
    let config = dir.join("6529-ai.toml");
    std::fs::write(&config, format!("mode = \"local\"\ndata_dir = \"{}\"\n", dir.join("data").display())).unwrap();
    let path = format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default());
    let mut service = Command::new(env!("CARGO_BIN_EXE_6529-ai"))
        .arg("--config")
        .arg(&config)
        .env("PATH", path)
        .env("AI_6529_LOG", "info")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut seen = Vec::new();
    let mut found = None;
    for line in BufReader::new(service.stderr.take().unwrap()).lines() {
        let line = line.unwrap();
        if line.contains("the models served at once may take") {
            found = Some(line);
            break;
        }
        seen.push(line);
    }
    let _ = service.kill();
    let _ = service.wait();
    let _ = std::fs::remove_dir_all(&dir);
    found.unwrap_or_else(|| panic!("no line on the models' memory in:\n{}", seen.join("\n")))
}

/// 85% of the H200's 143,771 MiB.
const THE_GPUS_SHARE: &str = "about 128.1 GB of memory";

#[test]
fn a_gpu_whose_driver_answers_at_once_gives_models_its_memory() {
    let line = budget_line(0);
    assert!(line.contains(THE_GPUS_SHARE), "{line}");
}

#[test]
fn a_gpu_whose_driver_answers_after_four_seconds_gives_models_its_memory_too() {
    let line = budget_line(4);
    assert!(line.contains(THE_GPUS_SHARE), "{line}");
}
