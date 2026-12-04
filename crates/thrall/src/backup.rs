//! `thrall backup` and `thrall restore`.

use std::path::PathBuf;
use std::process::ExitCode;

use thrall_core::Paths;
use thrall_server::backup;

use crate::constants::{APP_NAME, EXIT_FAILURE};
use crate::discover;

/// Back up the data folder into the backups folder.
pub async fn make(paths: &Paths, keys: bool) -> anyhow::Result<ExitCode> {
    let folder = backup::folder(&paths.home);
    println!("Backing {APP_NAME} up…");
    match backup::make(&paths.home, &folder, keys).await {
        Ok(name) => {
            println!("Done: {}", folder.join(&name).display());
            if keys {
                println!("It holds keys (for moving to a new PC): keep it private.");
            }
            println!("AI keys stay in this computer's keychain and aren't in backups.");
            Ok(ExitCode::SUCCESS)
        }
        Err(why) => {
            eprintln!("{why}");
            Ok(ExitCode::from(EXIT_FAILURE))
        }
    }
}

/// Put a backup back now (the engine must not be running), or list them.
pub async fn restore(paths: &Paths, which: Option<String>) -> anyhow::Result<ExitCode> {
    let folder = backup::folder(&paths.home);
    let Some(which) = which.filter(|w| !w.trim().is_empty()) else {
        let items = backup::list(&folder);
        if items.is_empty() {
            println!("No backups in {} yet.", folder.display());
        } else {
            println!("Backups in {}:", folder.display());
            for item in items {
                let keys = if item.keys { "  (holds keys)" } else { "" };
                println!(
                    "  {}  {:.1} MB{keys}",
                    item.name,
                    item.size as f64 / 1_048_576.0
                );
            }
            println!("Put one back with `thrall restore <name>`.");
        }
        return Ok(ExitCode::SUCCESS);
    };
    if discover::running(paths).await.is_some() {
        eprintln!(
            "{APP_NAME} is running. Close it first (Quit from the tray icon, or Ctrl+C in \
             `thrall engine`), then run this again."
        );
        return Ok(ExitCode::from(EXIT_FAILURE));
    }
    // A path the person typed, or a backup's name in the backups folder.
    let typed = PathBuf::from(&which);
    let zip = if typed.is_file() {
        typed
    } else {
        match backup::find(&folder, &which) {
            Ok(path) => path,
            Err(why) => {
                eprintln!("{why}");
                return Ok(ExitCode::from(EXIT_FAILURE));
            }
        }
    };
    println!("Checking {}…", zip.display());
    if let Err(why) = backup::stage(&paths.home, &zip).await {
        eprintln!("{why}");
        return Ok(ExitCode::from(EXIT_FAILURE));
    }
    match backup::apply_pending(&paths.home) {
        Ok(Some(kept)) => {
            println!("Put back. What was there before is in {}.", kept.display());
            Ok(ExitCode::SUCCESS)
        }
        Ok(None) => Ok(ExitCode::SUCCESS),
        Err(why) => {
            eprintln!("{why}");
            Ok(ExitCode::from(EXIT_FAILURE))
        }
    }
}
