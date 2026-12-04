//! A backup made, listed, checked and put back, in a throwaway data folder.
// Integration tests are their own crate, so the in-tests unwrap exemption doesn't reach helpers.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use thrall_core::ids::now_ms;
use thrall_server::backup;
use thrall_store::{SqliteStore, Store};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("thrall-backup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

const CONFIG: &str = "[mcp.servers.gh]\ncommand = \"npx\"\n\n[mcp.servers.gh.env]\n\
                      TOKEN = \"secret-123\"\nREF = \"keychain:gh\"\n";

#[tokio::test]
async fn a_backup_is_made_and_put_back() {
    let home = scratch("home");
    let folder = home.join("out");
    // A real database with one person in it, and the data folder's other things.
    let store = SqliteStore::open(&home.join("thrall.db")).await.unwrap();
    store.ensure_user("u_test", "Test", now_ms()).await.unwrap();
    write(&home.join("config.toml"), CONFIG);
    write(&home.join("skills/notes/SKILL.md"), "a skill");
    write(&home.join("experience.json"), "[]");
    write(&home.join("access-token"), "token");
    write(&home.join("logs/thrall.log"), "log");
    write(&home.join("browser-profile/Cookies"), "cookies");

    let name = backup::make(&home, &folder, false).await.unwrap();
    let items = backup::list(&folder);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, name);
    assert!(!items[0].keys);

    // What's inside: the person's things, never keys, logs or the browser profile.
    let zip = backup::find(&folder, &name).unwrap();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .collect();
    for want in [
        "thrall.db",
        "config.toml",
        "skills/notes/SKILL.md",
        "experience.json",
    ] {
        assert!(names.iter().any(|n| n == want), "{want} missing: {names:?}");
    }
    for never in ["access-token", "logs/thrall.log", "browser-profile/Cookies"] {
        assert!(!names.iter().any(|n| n == never), "{never} in the backup");
    }
    let mut config = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("config.toml").unwrap(), &mut config)
        .unwrap();
    assert!(!config.contains("secret-123"), "{config}");
    assert!(config.contains("keychain:gh"));
    assert!(
        !names.iter().any(|n| n.starts_with("out")),
        "the backups folder went in"
    );
    drop(archive);

    // Things change after the backup; putting it back brings the backup's versions back and
    // keeps this PC's MCP key.
    write(&home.join("skills/notes/SKILL.md"), "changed");
    drop(store);
    backup::stage(&home, &zip).await.unwrap();
    let kept = backup::apply_pending(&home).unwrap().expect("put back");
    assert_eq!(
        std::fs::read_to_string(home.join("skills/notes/SKILL.md")).unwrap(),
        "a skill"
    );
    assert_eq!(
        std::fs::read_to_string(kept.join("skills/notes/SKILL.md")).unwrap(),
        "changed"
    );
    let config = std::fs::read_to_string(home.join("config.toml")).unwrap();
    assert!(config.contains("secret-123"), "{config}");
    assert!(home.join("access-token").is_file(), "keys here now stay");
    let back = SqliteStore::open(&home.join("thrall.db")).await.unwrap();
    let people = back.list_people().await.unwrap();
    assert!(people.iter().any(|p| p.id == "u_test"), "{people:?}");
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn something_that_isnt_a_backup_is_refused() {
    let home = scratch("refuse");
    let fake = home.join("thrall-backup-fake.zip");
    let mut w = zip::ZipWriter::new(std::fs::File::create(&fake).unwrap());
    w.start_file(
        "thrall-backup.json",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    std::io::Write::write_all(&mut w, br#"{"format":1,"version":"x","made":1}"#).unwrap();
    w.start_file("../escape.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    w.finish().unwrap();
    assert!(backup::stage(&home, &fake).await.is_err());
    assert!(!home.join("restore-pending").exists());
    assert!(!home.parent().unwrap().join("escape.txt").exists());
    assert_eq!(backup::apply_pending(&home).unwrap(), None);
    let _ = std::fs::remove_dir_all(&home);
}
