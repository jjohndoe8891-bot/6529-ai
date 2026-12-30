//! What every backend that sleeps keeps beside a sleeping session's files:
//! the record of its latest sleep, `sleep.json` in the session's folder.
//! The backend writes it, so the service, or the sandbox helper, finds the
//! session again after either starts anew.

use crate::backend::{SessionPaths, SleepRecord};
use crate::spec::SessionId;

/// The sleep's record, beside its files.
pub fn record_path(paths: &SessionPaths) -> String {
    format!("{}/sleep.json", paths.dir)
}

/// The record of the session's latest sleep, if it has slept.
pub fn read_record(paths: &SessionPaths) -> Option<SleepRecord> {
    let bytes = std::fs::read(record_path(paths)).ok()?;
    match serde_json::from_slice::<SleepRecord>(&bytes) {
        Ok(r) if r.format == 1 => Some(r),
        Ok(r) => {
            log::warn!(
                "{} is a sleep record of format {}, which this build doesn't read",
                record_path(paths),
                r.format
            );
            None
        }
        Err(e) => {
            log::warn!("{} can't be read as a sleep's record: {e}", record_path(paths));
            None
        }
    }
}

/// Writes the record through a new file renamed over the old and flushed
/// to the disk, so a crash leaves one whole record, and a generation marked
/// woken stays marked.
pub fn write_record(paths: &SessionPaths, record: &SleepRecord) -> std::io::Result<()> {
    let path = record_path(paths);
    let tmp = format!("{path}.tmp");
    write_flushed(&tmp, record)?;
    put_in_place(paths, &tmp)
}

fn write_flushed(file: &str, record: &SleepRecord) -> std::io::Result<()> {
    let body = serde_json::to_vec_pretty(record).map_err(std::io::Error::other)?;
    let mut f = std::fs::File::create(file)?;
    std::io::Write::write_all(&mut f, &body)?;
    f.sync_all()
}

fn put_in_place(paths: &SessionPaths, file: &str) -> std::io::Result<()> {
    std::fs::rename(file, record_path(paths))?;
    if let Ok(dir) = std::fs::File::open(&paths.dir) {
        let _ = dir.sync_all();
    }
    Ok(())
}

fn held_path(paths: &SessionPaths) -> String {
    format!("{}.held", record_path(paths))
}

/// Writes a coming sleep's record beside the session's own, for a backend
/// whose VM ends with the save: a write the disk has no room for then
/// fails while the session still runs. It counts for nothing until
/// [`keep_held_record`].
pub fn hold_record(paths: &SessionPaths, record: &SleepRecord) -> std::io::Result<()> {
    write_flushed(&held_path(paths), record)
}

/// Makes the held record the session's: a rename, which writes no file.
pub fn keep_held_record(paths: &SessionPaths) -> std::io::Result<()> {
    put_in_place(paths, &held_path(paths))
}

pub fn drop_held_record(paths: &SessionPaths) {
    let _ = std::fs::remove_file(held_path(paths));
}

/// Whether the session's folder holds a sleep that hasn't woken: then
/// nothing but its own wake may touch the workspace, which the saved guest
/// holds half in memory.
pub fn sleeping(paths: &SessionPaths) -> bool {
    read_record(paths).is_some_and(|r| r.woken_ms.is_none())
}

/// Removes the session folders in `sessions_dir` that no session has any
/// more: folders named by a session's ID that hold a VM's workspace image.
/// One that `holds` claims stays, and so does one with a sleep's record,
/// unless this build reads the record and the sleep has woken.
pub fn remove_left_sessions(sessions_dir: &str, holds: &dyn Fn(&SessionId) -> bool) {
    let Ok(entries) = std::fs::read_dir(sessions_dir) else { return };
    for entry in entries.flatten() {
        let Ok(id) = SessionId::new(&entry.file_name().to_string_lossy()) else { continue };
        let dir = entry.path();
        // A link to a folder is none of a session's.
        if !entry.file_type().is_ok_and(|t| t.is_dir()) || !dir.join("workspace.img").is_file() || holds(&id) {
            continue;
        }
        let paths = SessionPaths::new(sessions_dir, &id);
        let recorded = std::fs::symlink_metadata(record_path(&paths));
        let no_record = recorded.is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
        if !no_record && read_record(&paths).is_none_or(|r| r.woken_ms.is_none()) {
            continue;
        }
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => log::info!("removed {}, which a run before left", dir.display()),
            Err(e) => log::warn!("cannot remove {}, which a run before left: {e}", dir.display()),
        }
    }
}

/// Bytes of the disk a file, or a folder's files, hold: their blocks,
/// holes left out. Zero where the host can't tell.
pub fn allocated(path: &str) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let Ok(meta) = std::fs::symlink_metadata(path) else { return 0 };
        if meta.is_dir() {
            let Ok(entries) = std::fs::read_dir(path) else { return 0 };
            return entries.flatten().map(|e| allocated(&e.path().to_string_lossy())).sum();
        }
        meta.blocks() * 512
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::SleepInfo;
    use crate::net::{SessionNet, SessionRange, DEFAULT_PROXY};

    #[test]
    fn a_record_reads_back_and_a_woken_one_isnt_sleeping() {
        let dir = std::env::temp_dir().join(format!("ai-host-sleep-record-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("s1")).unwrap();
        let spec = crate::fixtures::spec();
        let paths = SessionPaths::new(&dir.to_string_lossy(), &spec.id);
        std::fs::create_dir_all(&paths.dir).unwrap();
        assert!(!sleeping(&paths) && read_record(&paths).is_none());
        let mut r = SleepRecord {
            format: 1,
            backend: "firecracker".into(),
            spec,
            net: SessionNet::for_index(SessionRange::DEFAULT, 4, DEFAULT_PROXY),
            info: SleepInfo {
                generation: 1,
                slept_ms: 5,
                disk_bytes: 10,
                memory_bytes: 20,
                memory_kept_bytes: 5,
                took_ms: 1,
            },
            woken_ms: None,
            layout: 0,
        };
        write_record(&paths, &r).unwrap();
        assert!(sleeping(&paths));
        assert_eq!(read_record(&paths).unwrap(), r);
        r.woken_ms = Some(6);
        write_record(&paths, &r).unwrap();
        assert!(!sleeping(&paths));
        // A record of a format this build doesn't know is left alone.
        r.format = 2;
        write_record(&paths, &r).unwrap();
        assert!(read_record(&paths).is_none());
        std::fs::write(record_path(&paths), "not json").unwrap();
        assert!(read_record(&paths).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
