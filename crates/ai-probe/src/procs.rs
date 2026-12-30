//! The memory each of a few processes holds with the processes it started:
//! their resident memory, from sysinfo, and on NVIDIA GPUs the GPU memory
//! nvidia-smi says they use. `GET /metrics` reads them for the engines the
//! service started. vLLM's server starts its engine core as a process of
//! its own, which holds the GPU memory, so a process alone misses it.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::cmd;

/// How long nvidia-smi may take before its answer is dropped.
const NVIDIA_SMI_DEADLINE: Duration = Duration::from_secs(3);

/// A process and every process under it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessTree {
    /// The root first, then the processes it started, theirs, and so on.
    pub pids: Vec<u32>,
    /// Their resident memory, summed.
    pub resident_bytes: u64,
}

/// The tree of each process of `roots` that runs, by the parent of each
/// process as the system gives it. A root that ended, or that this user
/// may not read, is left out.
pub fn process_trees(roots: &[u32]) -> BTreeMap<u32, ProcessTree> {
    if roots.is_empty() {
        return BTreeMap::new();
    }
    let mut sys = System::new();
    // Without this, sysinfo lists each thread on Linux as a child process of
    // its own that holds all of its process's memory.
    let what = ProcessRefreshKind::nothing().with_memory().without_tasks();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, what);
    let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (pid, proc) in sys.processes() {
        if let Some(parent) = proc.parent() {
            children.entry(parent.as_u32()).or_default().push(pid.as_u32());
        }
    }
    let mut trees = BTreeMap::new();
    for &root in roots {
        if sys.process(Pid::from_u32(root)).is_none() {
            continue;
        }
        let mut tree = ProcessTree::default();
        let mut next = vec![root];
        // A pid seen twice, as a reused one can be, is counted once.
        while let Some(pid) = next.pop() {
            if tree.pids.contains(&pid) {
                continue;
            }
            tree.resident_bytes += sys.process(Pid::from_u32(pid)).map_or(0, |p| p.memory());
            tree.pids.push(pid);
            next.extend(children.get(&pid).into_iter().flatten().copied());
        }
        trees.insert(root, tree);
    }
    trees
}

/// GPU memory in bytes by process, summed over the GPUs, from nvidia-smi.
/// None when nvidia-smi is missing, fails or takes over 3 seconds.
pub fn nvidia_gpu_bytes() -> Option<BTreeMap<u32, u64>> {
    let args = ["--query-compute-apps=pid,used_memory", "--format=csv,noheader,nounits"];
    let deadline = Instant::now() + NVIDIA_SMI_DEADLINE;
    // Both branches compile on every system, as in gpu.rs: with #[cfg] the
    // closure was a bare None off Windows, which clippy refuses there.
    let out = cmd::run("nvidia-smi", &args, deadline).or_else(|| {
        // Older Windows drivers install nvidia-smi here without adding it to PATH.
        if cfg!(windows) {
            cmd::run(r"C:\Program Files\NVIDIA Corporation\NVSMI\nvidia-smi.exe", &args, deadline)
        } else {
            None
        }
    })?;
    Some(parse_compute_apps(&out))
}

/// nvidia-smi's `pid, used_memory` lines, the memory in MiB. A process on
/// two GPUs has a line for each, and they add up. A line it can't read,
/// such as `[N/A]` for the memory, is skipped.
fn parse_compute_apps(out: &str) -> BTreeMap<u32, u64> {
    let mut by_pid = BTreeMap::new();
    for line in out.lines() {
        let mut cells = line.split(',').map(str::trim);
        let (Some(pid), Some(mib)) = (cells.next(), cells.next()) else { continue };
        let (Ok(pid), Ok(mib)) = (pid.parse::<u32>(), mib.parse::<u64>()) else { continue };
        *by_pid.entry(pid).or_insert(0) += mib.saturating_mul(1 << 20);
    }
    by_pid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_smi_lines_add_up_by_process() {
        let out = "4242, 1024\n4242, 512\n77, [N/A]\nnot a line\n5, 3\n";
        let got = parse_compute_apps(out);
        assert_eq!(got.get(&4242), Some(&(1536u64 << 20)));
        assert_eq!(got.get(&5), Some(&(3u64 << 20)));
        assert_eq!(got.get(&77), None);
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn a_tree_holds_the_process_it_started_and_a_missing_root_none() {
        let mut command = if cfg!(windows) {
            let mut c = std::process::Command::new("ping");
            c.args(["-n", "30", "127.0.0.1"]);
            c
        } else {
            let mut c = std::process::Command::new("sleep");
            c.arg("30");
            c
        };
        let mut child = command.stdout(std::process::Stdio::null()).spawn().expect("a child process");
        let me = std::process::id();
        let trees = process_trees(&[me, u32::MAX - 1]);
        let _ = child.kill();
        let _ = child.wait();
        let mine = trees.get(&me).expect("this process's tree");
        assert_eq!(mine.pids[0], me);
        assert!(mine.pids.contains(&child.id()), "{mine:?}");
        assert!(mine.resident_bytes > 0);
        assert!(!trees.contains_key(&(u32::MAX - 1)));
        assert!(process_trees(&[]).is_empty());
    }

    /// Set in the copies of this test program that [`a_program_with_threads`] starts.
    #[cfg(target_os = "linux")]
    const THREADS: &str = "AI_PROBE_TEST_THREADS";

    /// Not a test by itself: the program the two tests below measure. It
    /// starts as many threads as `THREADS` says, prints a line, and waits
    /// until its standard input closes.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_with_threads() {
        let Some(threads) = std::env::var(THREADS).ok().and_then(|n| n.parse::<usize>().ok()) else { return };
        let started = std::sync::Arc::new(std::sync::Barrier::new(threads + 1));
        for _ in 0..threads {
            let started = started.clone();
            std::thread::spawn(move || {
                started.wait();
                std::thread::park();
            });
        }
        started.wait();
        println!("ready");
        let _ = std::io::stdin().read_line(&mut String::new());
    }

    /// Starts a program with `threads` threads more than it has by itself.
    /// Gives what its tree holds, and its resident memory as the kernel
    /// says it, in bytes.
    #[cfg(target_os = "linux")]
    fn measured(threads: usize) -> (ProcessTree, u64) {
        use std::io::BufRead;
        use std::process::Stdio;
        let mut child = std::process::Command::new(std::env::current_exe().expect("this test program"))
            .args(["--exact", "--nocapture", "procs::tests::a_program_with_threads"])
            .env(THREADS, threads.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("a child process");
        let mut lines = std::io::BufReader::new(child.stdout.take().expect("its output")).lines();
        // The test program writes "test ... " before it on the same line.
        let ready = lines.any(|l| l.is_ok_and(|l| l.ends_with("ready")));
        let pid = child.id();
        let tree = process_trees(&[pid]).remove(&pid);
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let _ = child.kill();
        let _ = child.wait();
        assert!(ready, "the program didn't start");
        let field = |name: &str| {
            let line = status.lines().find_map(|l| l.strip_prefix(name)).unwrap_or_default();
            line.split_whitespace().next().and_then(|n| n.parse::<u64>().ok()).unwrap_or(0)
        };
        assert!(field("Threads:") > threads as u64, "{status}");
        (tree.expect("its tree"), field("VmRSS:") * 1024)
    }

    /// Threads share their process's memory, so they add nothing to it.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_with_many_threads_is_counted_once() {
        let (tree, resident) = measured(32);
        assert!(resident > 0);
        assert!(
            tree.resident_bytes < 2 * resident,
            "{} bytes counted for a program that holds {resident}, as {} processes",
            tree.resident_bytes,
            tree.pids.len()
        );
        assert_eq!(tree.pids.len(), 1, "{tree:?}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_with_few_threads_holds_about_what_the_kernel_says() {
        let (tree, resident) = measured(0);
        assert!(tree.resident_bytes > resident / 2, "{tree:?}, {resident}");
        assert!(tree.resident_bytes < 4 * resident, "{tree:?}, {resident}");
    }
}
