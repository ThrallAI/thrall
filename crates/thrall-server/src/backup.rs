//! Backing Thrall up and putting a backup back.
//!
//! A backup is one zip in the backups folder (`Documents\Thrall Backups`): a consistent copy of
//! the database (every chat and memory), and everything else in the data folder that's the
//! person's (skills, people, attached files, lessons, settings), but never logs, the browser's
//! profile, previews or local AI models. Keys stay out unless the person asks for them (to move
//! to a new PC): the config then has its MCP servers' keys blanked, and the access token, phone
//! link key and paired phones are left out. AI keys live in the system's keychain, never in a
//! backup.
//!
//! Putting one back can't happen while the engine has the database open, so it's done in two
//! halves: [`stage`] checks the backup and unpacks it into `restore-pending`, the engine stops,
//! and at the next start [`apply_pending`] moves what's there now into `before-restore-<when>`
//! and the backup's files into their place.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thrall_core::constants::{CONFIG_FILE, DB_FILE, HOME_ENV_VAR};
use thrall_core::ids::now_ms;
use thrall_protocol::BackupItem;

use crate::constants::{
    BACKUP_DB_TEMP, BACKUP_EXT, BACKUP_FORMAT, BACKUP_KEY_FILES, BACKUP_MANIFEST, BACKUP_PART_EXT,
    BACKUP_PREFIX, BACKUP_SKIP, BACKUP_SKIP_CONTAINS, BACKUP_SKIP_PREFIXES, BACKUP_STAMP,
    BEFORE_RESTORE_PREFIX, BEFORE_RESTORE_STAMP, NOT_A_BACKUP, RESTORE_MAX_BYTES,
    RESTORE_MAX_FILES, RESTORE_PENDING_DIR, RESTORE_READY_FILE, RESTORE_RETRY, RESTORE_WAIT,
};

/// What a backup says about itself (`thrall-backup.json` inside it).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Manifest {
    format: u32,
    version: String,
    made: i64,
    #[serde(default)]
    keys: bool,
}

/// Where backups go for the data folder `home`: `Documents\Thrall Backups`, or `backups` inside a
/// data folder set with `THRALL_HOME` (a test or a second Thrall keeps its backups to itself).
pub fn folder(home: &Path) -> PathBuf {
    if std::env::var_os(HOME_ENV_VAR).is_some_and(|v| !v.is_empty()) {
        return home.join(thrall_core::constants::BACKUPS_FALLBACK_DIR);
    }
    thrall_core::Paths::backups_folder(home)
}

/// Whether a top-level name in the data folder goes in a backup (`keys`: the person asked for keys).
fn included(name: &str, keys: bool) -> bool {
    if BACKUP_SKIP.iter().any(|s| s.eq_ignore_ascii_case(name))
        || BACKUP_SKIP_PREFIXES.iter().any(|p| name.starts_with(p))
        || name.contains(BACKUP_SKIP_CONTAINS)
    {
        return false;
    }
    keys || !BACKUP_KEY_FILES
        .iter()
        .any(|k| k.eq_ignore_ascii_case(name))
}

/// A free name for a new backup in `folder`.
fn new_name(folder: &Path) -> String {
    let stamp = chrono::Local::now().format(BACKUP_STAMP).to_string();
    let mut name = format!("{BACKUP_PREFIX}{stamp}{BACKUP_EXT}");
    let mut n = 2;
    while folder.join(&name).exists() {
        name = format!("{BACKUP_PREFIX}{stamp}-{n}{BACKUP_EXT}");
        n += 1;
    }
    name
}

/// A backup's name as the client sent it, if it's a plain backup file name (never a path).
fn plain_name(name: &str) -> Option<&str> {
    let ok = name.starts_with(BACKUP_PREFIX)
        && name.ends_with(BACKUP_EXT)
        && !name.contains(['/', '\\', ':'])
        && !name.contains("..");
    ok.then_some(name)
}

/// The backup called `name` in `folder`, if it's there.
pub fn find(folder: &Path, name: &str) -> Result<PathBuf, String> {
    let name = plain_name(name).ok_or_else(|| "That isn't a backup's name.".to_owned())?;
    let path = folder.join(name);
    if path.is_file() {
        Ok(path)
    } else {
        Err("That backup isn't in the backups folder any more.".to_owned())
    }
}

/// A backup being made in the background, and how the last one went.
#[derive(Debug, Default, Clone)]
pub struct Progress {
    /// One is being made now.
    pub making: bool,
    /// The last one made (since the engine started).
    pub made: Option<String>,
    /// Why the last one failed, if it did.
    pub failed: Option<String>,
}

static PROGRESS: std::sync::Mutex<Progress> = std::sync::Mutex::new(Progress {
    making: false,
    made: None,
    failed: None,
});

/// How the background backup is going.
pub fn progress() -> Progress {
    PROGRESS.lock().map(|p| p.clone()).unwrap_or_default()
}

/// Start making a backup in the background (it can take a while: the connection that asked
/// stays free, and asks [`progress`] how it went). Refused while one is being made.
pub fn start(home: PathBuf, folder: PathBuf, keys: bool) -> Result<(), String> {
    {
        let mut p = PROGRESS
            .lock()
            .map_err(|_| "Backups are stuck: restart Thrall.".to_owned())?;
        if p.making {
            return Err("A backup is being made already.".to_owned());
        }
        *p = Progress {
            making: true,
            ..Progress::default()
        };
    }
    tokio::spawn(async move {
        let done = make(&home, &folder, keys).await;
        if let Ok(mut p) = PROGRESS.lock() {
            p.making = false;
            match done {
                Ok(name) => {
                    tracing::info!(backup = %name, "backup made");
                    p.made = Some(name);
                }
                Err(why) => {
                    tracing::warn!(%why, "backup failed");
                    p.failed = Some(why);
                }
            }
        }
    });
    Ok(())
}

/// Back up the data folder `home` into `folder` (made if needed). Returns the backup's name.
pub async fn make(home: &Path, folder: &Path, keys: bool) -> Result<String, String> {
    std::fs::create_dir_all(folder)
        .map_err(|e| format!("Couldn't make the backups folder {}: {e}", folder.display()))?;
    let db_copy = home.join(BACKUP_DB_TEMP);
    let _ = std::fs::remove_file(&db_copy);
    let db = home.join(DB_FILE);
    if db.is_file() {
        thrall_store::sqlite::copy_database(&db, &db_copy)
            .await
            .map_err(|e| format!("Couldn't copy the chats database: {e}"))?;
    }
    let name = new_name(folder);
    let (home, folder_owned, name_owned) = (home.to_path_buf(), folder.to_path_buf(), name.clone());
    let written =
        tokio::task::spawn_blocking(move || write_zip(&home, &folder_owned, &name_owned, keys))
            .await
            .map_err(|e| format!("The backup stopped: {e}"))?;
    let _ = std::fs::remove_file(&db_copy);
    written.map(|()| name)
}

fn write_zip(home: &Path, folder: &Path, name: &str, keys: bool) -> Result<(), String> {
    let part = folder.join(format!("{name}{BACKUP_PART_EXT}"));
    let file = std::fs::File::create(&part)
        .map_err(|e| format!("Couldn't write the backup in {}: {e}", folder.display()))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
    let done = (|| {
        let manifest = Manifest {
            format: BACKUP_FORMAT,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            made: now_ms(),
            keys,
        };
        let text = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        add_bytes(&mut zip, BACKUP_MANIFEST, &text)?;
        let db_copy = home.join(BACKUP_DB_TEMP);
        if db_copy.is_file() {
            add_file(&mut zip, DB_FILE, &db_copy)?;
        }
        let entries =
            std::fs::read_dir(home).map_err(|e| format!("Couldn't read the data folder: {e}"))?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // The backups folder itself, when it's inside the data folder, never goes in.
            if !included(&name, keys) || entry.path() == folder {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                add_dir(&mut zip, &entry.path(), &name)?;
            } else if name.eq_ignore_ascii_case(CONFIG_FILE) && !keys {
                let text = std::fs::read_to_string(entry.path())
                    .map_err(|e| format!("Couldn't read {name}: {e}"))?;
                // A config that doesn't parse can't be cleaned: leave it out rather than risk keys.
                if let Some(clean) = thrall_core::config::without_secrets(&text) {
                    add_bytes(&mut zip, &name, clean.as_bytes())?;
                }
            } else {
                add_file(&mut zip, &name, &entry.path())?;
            }
        }
        Ok::<(), String>(())
    })();
    let finished = zip.finish().map_err(|e| e.to_string());
    let result = done.and(finished.map(|_| ()));
    match result {
        Ok(()) => std::fs::rename(&part, folder.join(name))
            .map_err(|e| format!("Couldn't finish the backup: {e}")),
        Err(why) => {
            let _ = std::fs::remove_file(&part);
            Err(format!("Couldn't make the backup: {why}"))
        }
    }
}

type Zip = zip::ZipWriter<std::io::BufWriter<std::fs::File>>;

fn options(size: u64) -> zip::write::SimpleFileOptions {
    zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(size > u64::from(u32::MAX))
}

fn add_bytes(zip: &mut Zip, name: &str, bytes: &[u8]) -> Result<(), String> {
    zip.start_file(name, options(bytes.len() as u64))
        .map_err(|e| format!("{name}: {e}"))?;
    zip.write_all(bytes).map_err(|e| format!("{name}: {e}"))
}

fn add_file(zip: &mut Zip, name: &str, path: &Path) -> Result<(), String> {
    // A file that's in use or gone (a log rolling over, an upload being written) is skipped.
    let Ok(mut file) = std::fs::File::open(path) else {
        return Ok(());
    };
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    zip.start_file(name, options(size))
        .map_err(|e| format!("{name}: {e}"))?;
    std::io::copy(&mut file, zip).map_err(|e| format!("{name}: {e}"))?;
    Ok(())
}

fn add_dir(zip: &mut Zip, dir: &Path, name: &str) -> Result<(), String> {
    zip.add_directory(format!("{name}/"), zip::write::SimpleFileOptions::default())
        .map_err(|e| format!("{name}: {e}"))?;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let inner = format!("{name}/{}", entry.file_name().to_string_lossy());
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            add_dir(zip, &entry.path(), &inner)?;
        } else {
            add_file(zip, &inner, &entry.path())?;
        }
    }
    Ok(())
}

/// What a backup zip says about itself, if it's a Thrall backup.
fn manifest_of(path: &Path) -> Option<Manifest> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut entry = zip.by_name(BACKUP_MANIFEST).ok()?;
    let mut text = String::new();
    entry.read_to_string(&mut text).ok()?;
    serde_json::from_str(&text).ok()
}

/// The backups in `folder`, newest first.
pub fn list(folder: &Path) -> Vec<BackupItem> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut items: Vec<BackupItem> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            plain_name(&name)?;
            let size = entry.metadata().ok()?.len();
            let m = manifest_of(&entry.path())?;
            Some(BackupItem {
                name,
                size,
                made: m.made,
                keys: m.keys,
                version: m.version,
            })
        })
        .collect();
    items.sort_by(|a, b| b.made.cmp(&a.made).then_with(|| b.name.cmp(&a.name)));
    items
}

/// A name inside a backup as a safe path below the folder it's unpacked into.
fn inside_path(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// Check the backup at `zip_path` and unpack it into `restore-pending` in `home`, ready for
/// [`apply_pending`] at the next start.
pub async fn stage(home: &Path, zip_path: &Path) -> Result<(), String> {
    let pending = home.join(RESTORE_PENDING_DIR);
    let (zip_owned, pending_owned) = (zip_path.to_path_buf(), pending.clone());
    let unpacked = tokio::task::spawn_blocking(move || unpack(&zip_owned, &pending_owned))
        .await
        .map_err(|e| format!("The restore stopped: {e}"))?;
    let checked = match unpacked {
        Ok(()) if thrall_store::sqlite::is_thrall_database(&pending.join(DB_FILE)).await => {
            std::fs::write(pending.join(RESTORE_READY_FILE), b"")
                .map_err(|e| format!("Couldn't get the restore ready: {e}"))
        }
        Ok(()) => Err(NOT_A_BACKUP.to_owned()),
        Err(why) => Err(why),
    };
    if checked.is_err() {
        let _ = std::fs::remove_dir_all(&pending);
    }
    checked
}

fn unpack(zip_path: &Path, pending: &Path) -> Result<(), String> {
    let manifest = manifest_of(zip_path).ok_or_else(|| NOT_A_BACKUP.to_owned())?;
    if manifest.format > BACKUP_FORMAT {
        return Err(format!(
            "That backup was made by a newer Thrall ({}): update Thrall first.",
            manifest.version
        ));
    }
    let _ = std::fs::remove_dir_all(pending);
    std::fs::create_dir_all(pending).map_err(|e| format!("Couldn't unpack the backup: {e}"))?;
    let file = std::fs::File::open(zip_path).map_err(|e| format!("Couldn't open it: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| NOT_A_BACKUP.to_owned())?;
    if zip.len() > RESTORE_MAX_FILES {
        return Err("That backup holds too many files to be one of Thrall's.".to_owned());
    }
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| format!("Part of the backup can't be read: {e}"))?;
        if entry.is_symlink() {
            continue;
        }
        let name = entry.name().map(|n| n.into_owned()).unwrap_or_default();
        let Some(rel) = inside_path(&name) else {
            return Err(format!(
                "The backup has a file that would land outside Thrall's folder ({name})."
            ));
        };
        // Only what a backup can hold goes back: never logs, the browser profile and the like.
        let top = rel
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_default();
        if top != BACKUP_MANIFEST && top != DB_FILE && !included(&top, true) {
            continue;
        }
        let target = pending.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| format!("{name}: {e}"))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{name}: {e}"))?;
        }
        let mut out = std::fs::File::create(&target).map_err(|e| format!("{name}: {e}"))?;
        let room = RESTORE_MAX_BYTES.saturating_sub(total);
        let copied = std::io::copy(&mut (&mut entry).take(room + 1), &mut out)
            .map_err(|e| format!("{name}: {e}"))?;
        total += copied;
        if total > RESTORE_MAX_BYTES {
            return Err("That backup unpacks to more than Thrall would ever hold.".to_owned());
        }
    }
    Ok(())
}

/// Move `from` to `to`, trying again for a while if the file is still in use (an engine that's
/// stopping may still hold the database for a moment).
fn move_retrying(from: &Path, to: &Path) -> std::io::Result<()> {
    let started = std::time::Instant::now();
    loop {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if started.elapsed() < RESTORE_WAIT => {
                tracing::debug!(%e, path = %from.display(), "waiting to move it");
                std::thread::sleep(RESTORE_RETRY);
            }
            Err(e) => return Err(e),
        }
    }
}

/// Move a file out of the way. One that's already gone counts as moved: a stopping engine's
/// SQLite deletes its -wal and -shm files as it closes, which can land between our look and the
/// move (Windows CI, PR #63).
fn move_away(from: &Path, to: &Path) -> std::io::Result<()> {
    let started = std::time::Instant::now();
    loop {
        if !from.exists() {
            return Ok(());
        }
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(_) if !from.exists() => return Ok(()),
            Err(e) if started.elapsed() < RESTORE_WAIT => {
                tracing::debug!(%e, path = %from.display(), "waiting to move it");
                std::thread::sleep(RESTORE_RETRY);
            }
            Err(e) => return Err(e),
        }
    }
}

/// At start, before anything opens the data folder: put back a backup [`stage`] got ready.
/// What was there is kept in `before-restore-<when>`; returns that folder. A half-unpacked
/// backup (the engine stopped while unpacking) is thrown away.
pub fn apply_pending(home: &Path) -> Result<Option<PathBuf>, String> {
    let pending = home.join(RESTORE_PENDING_DIR);
    if !pending.exists() {
        return Ok(None);
    }
    if !pending.join(RESTORE_READY_FILE).is_file() {
        let _ = std::fs::remove_dir_all(&pending);
        return Ok(None);
    }
    let keys = std::fs::read_to_string(pending.join(BACKUP_MANIFEST))
        .ok()
        .and_then(|t| serde_json::from_str::<Manifest>(&t).ok())
        .is_some_and(|m| m.keys);
    let stamp = chrono::Local::now()
        .format(BEFORE_RESTORE_STAMP)
        .to_string();
    let kept = home.join(format!("{BEFORE_RESTORE_PREFIX}{stamp}"));
    std::fs::create_dir_all(&kept).map_err(|e| format!("Couldn't make {}: {e}", kept.display()))?;
    // A backup without keys keeps the MCP servers' keys this PC has now.
    let config = pending.join(CONFIG_FILE);
    if !keys
        && config.is_file()
        && let (Ok(backup), Ok(now)) = (
            std::fs::read_to_string(&config),
            std::fs::read_to_string(home.join(CONFIG_FILE)),
        )
        && let Some(merged) = thrall_core::config::with_secrets_from(&backup, &now)
    {
        std::fs::write(&config, merged).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    }
    let entries = std::fs::read_dir(&pending).map_err(|e| format!("Couldn't read it: {e}"))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == BACKUP_MANIFEST || name == RESTORE_READY_FILE {
            continue;
        }
        let here = home.join(&name);
        if name == DB_FILE {
            // The database's live files go with it, or SQLite would replay them onto the backup.
            for side in ["-wal", "-shm", "-journal"] {
                let f = home.join(format!("{DB_FILE}{side}"));
                move_away(&f, &kept.join(format!("{DB_FILE}{side}")))
                    .map_err(|e| format!("{DB_FILE}{side} is still in use: {e}"))?;
            }
        }
        move_away(&here, &kept.join(&name)).map_err(|e| format!("{name} is still in use: {e}"))?;
        move_retrying(&entry.path(), &here)
            .map_err(|e| format!("Couldn't put {name} back: {e}"))?;
    }
    let _ = std::fs::remove_dir_all(&pending);
    tracing::info!(kept = %kept.display(), "a backup was put back");
    Ok(Some(kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_in_a_backup() {
        for name in [
            "skills",
            "people",
            "uploads",
            "experience.json",
            "config.toml",
            "THRALL.md",
        ] {
            assert!(included(name, false), "{name}");
        }
        for name in [
            "logs",
            "browser-profile",
            "previews",
            "thrall.db",
            "thrall.db-wal",
            "engine.json",
            "restore-pending",
            "before-restore-2026-11-16-143000",
            "backup-before-m1-m2-2026-10-27",
            "config.toml.bak-before-mcp",
            "models",
        ] {
            assert!(!included(name, true), "{name}");
        }
        assert!(!included("access-token", false));
        assert!(included("access-token", true));
        assert!(!included("phones.json", false));
    }

    #[test]
    fn only_plain_backup_names_are_found() {
        assert!(plain_name("thrall-backup-2026-11-16-1430.zip").is_some());
        assert!(plain_name("..\\thrall-backup-x.zip").is_none());
        assert!(plain_name("thrall-backup-../../x.zip").is_none());
        assert!(plain_name("C:thrall-backup-x.zip").is_none());
        assert!(plain_name("notes.zip").is_none());
        assert!(inside_path("skills/a/SKILL.md").is_some());
        assert!(inside_path("../x").is_none());
        assert!(inside_path("/etc/x").is_none());
        assert!(inside_path("skills/../../x").is_none());
    }

    #[test]
    fn a_file_that_is_already_gone_counts_as_moved() {
        let dir = std::env::temp_dir().join(format!("thrall-move-away-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let gone = dir.join("thrall.db-wal");
        let to = dir.join("kept-wal");
        assert!(move_away(&gone, &to).is_ok());
        assert!(!to.exists());
        std::fs::write(&gone, b"x").unwrap();
        assert!(move_away(&gone, &to).is_ok());
        assert!(to.is_file() && !gone.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
