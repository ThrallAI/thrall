//! `import_skill`: add someone else's Agent Skills exactly as written. A skill folder, a pack (every
//! skill folder under one folder), a `SKILL.md`, or a link (a GitHub repository, folder or file, a
//! `.zip`, or a `SKILL.md` on the web). A link is downloaded into Thrall's data folder first and
//! its skills listed; the next call puts them all to the person on one card, every text file shown,
//! and copies them byte for byte under their own names. Nothing is rewritten and there's no size
//! limit: a very big one only says so on the card.

use std::path::{Path, PathBuf};

use futures::future::BoxFuture;
use serde_json::{Value, json};
use thrall_gates::Effect;
use thrall_protocol::Risk;

use crate::constants::{
    GITHUB_ZIP_URL, IMPORT_SKILL, SKILL_DOWNLOADS_DIR, SKILL_FILE, SKILL_IMPORT_BIG_BYTES,
    SKILL_IMPORT_DIFF_PATH, SKILL_IMPORT_LOCAL_WHY, SKILL_IMPORT_SCRIPT_EXTS,
    SKILL_IMPORT_SHOW_MAX_BYTES, SKILL_IMPORT_SKIP_DIRS, SKILL_PACK_MAX_DEPTH, SKILL_SOURCE_FILES,
};
use crate::paths::resolve;
use crate::skills::Rating;
use crate::tool::{Tool, ToolContext, ToolOutput, arg_str};

/// The file beside a download's `files` folder that says which link it came from.
const SOURCE_NOTE: &str = "source.txt";
/// The folder inside a download that holds what was downloaded.
const FILES_DIR: &str = "files";

/// Add someone else's skills as they are.
pub struct ImportSkill;

/// A file a skill brings: where it is now, and its path inside the skill.
type SkillFile = (PathBuf, PathBuf);

/// One skill to bring in.
struct Found {
    /// Its own name (front matter `name`, or its folder's), as a folder name.
    name: String,
    /// Its files, `SKILL.md` among them.
    files: Vec<SkillFile>,
    /// Their size in all.
    bytes: u64,
}

/// What a call would bring in from a folder on this computer.
struct Plan {
    skills: Vec<Found>,
    /// Names of the person's skills these would take the place of.
    replaced: Vec<String>,
    /// Where they came from, as the person gave it (the link, for a download).
    source: String,
    /// A download to clear away once it's in.
    download: Option<PathBuf>,
    rating: Rating,
    why: Vec<String>,
}

fn is_link(from: &str) -> bool {
    from.starts_with("https://") || from.starts_with("http://")
}

fn skipped(dir: &Path) -> bool {
    dir.file_name()
        .is_some_and(|n| SKILL_IMPORT_SKIP_DIRS.contains(&n.to_string_lossy().as_ref()))
}

/// Every file in a skill folder (not links, not tooling folders), with its path inside, and their
/// size in all.
fn skill_files(dir: &Path) -> (Vec<SkillFile>, u64) {
    let mut out = Vec::new();
    let mut bytes = 0u64;
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if !skipped(&path) {
                    todo.push(path);
                }
                continue;
            }
            if let Ok(inside) = path.strip_prefix(dir) {
                bytes += meta.len();
                out.push((path.clone(), inside.to_path_buf()));
            }
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    (out, bytes)
}

/// The skill folders at or under `root`: `root` itself if it holds a `SKILL.md`, otherwise every
/// folder below it that does (a pack), not looking inside a skill for more.
pub(crate) fn find_skills(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = todo.pop() {
        if dir.join(SKILL_FILE).is_file() {
            found.push(dir);
            continue;
        }
        if depth >= SKILL_PACK_MAX_DEPTH {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            let is_dir = std::fs::symlink_metadata(&path)
                .map(|m| m.is_dir())
                .unwrap_or(false);
            if is_dir && !skipped(&path) {
                todo.push((path, depth + 1));
            }
        }
    }
    found.sort();
    found
}

/// A skill's own name: its front matter `name`, or its folder's, as a folder name.
fn skill_name(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(SKILL_FILE)).ok()?;
    let (pairs, _) = crate::skills::front_matter(&text);
    let named = pairs
        .into_iter()
        .find(|(k, v)| k == "name" && !v.trim().is_empty())
        .map(|(_, v)| v);
    let folder = dir.file_name().map(|n| n.to_string_lossy().into_owned());
    crate::skills::slug(&named.or(folder)?)
}

/// The download a folder is in (the folder right under `skill-downloads`), if it's in one.
fn download_of(data: &Path, path: &Path) -> Option<PathBuf> {
    let downloads = std::fs::canonicalize(data.join(SKILL_DOWNLOADS_DIR)).ok()?;
    let path = std::fs::canonicalize(path).ok()?;
    let inside = path.strip_prefix(&downloads).ok()?;
    let first = inside.components().next()?;
    Some(downloads.join(first))
}

fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

impl ImportSkill {
    /// What `from` (a folder or `SKILL.md` on this computer) would bring in, or why it can't.
    fn plan(ctx: &ToolContext, args: &Value) -> Result<Plan, String> {
        let from = arg_str(args, "from").trim();
        let data = ctx
            .data_dir
            .as_deref()
            .ok_or("this Thrall has no data folder to keep skills in")?;
        let path = resolve(&ctx.workspace, from);
        let root = if path.is_file()
            && path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(SKILL_FILE))
        {
            path.parent().map(Path::to_path_buf).unwrap_or(path)
        } else if path.is_dir() {
            path
        } else {
            return Err(format!(
                "{from} isn't a skill folder, a pack of them or a SKILL.md on this computer (or a \
                 link starting https://)"
            ));
        };
        let dirs = find_skills(&root);
        if dirs.is_empty() {
            return Err(format!(
                "there's no SKILL.md in {} or the folders under it",
                root.display()
            ));
        }
        let mut skills: Vec<Found> = Vec::new();
        for dir in dirs {
            let name = skill_name(&dir)
                .ok_or_else(|| format!("the skill in {} has no usable name", dir.display()))?;
            if skills.iter().any(|s| s.name == name) {
                return Err(format!("two skills here are both called {name}"));
            }
            let (files, bytes) = skill_files(&dir);
            skills.push(Found { name, files, bytes });
        }
        let replace = args
            .get("replace")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mine = crate::skills::personal(data);
        let taken: Vec<String> = skills
            .iter()
            .filter(|s| mine.iter().any(|m| m.name.eq_ignore_ascii_case(&s.name)))
            .map(|s| s.name.clone())
            .collect();
        if !taken.is_empty() && !replace {
            return Err(format!(
                "you already have skill(s) called {}. Ask the user whether these should take their \
                 place; if so, call again with replace: true (the card says what's replaced)",
                taken.join(", ")
            ));
        }
        let download = download_of(data, &root);
        let source = download
            .as_ref()
            .and_then(|d| std::fs::read_to_string(d.join(SOURCE_NOTE)).ok())
            .map(|s| s.trim().to_owned())
            .unwrap_or_else(|| from.to_owned());
        let web = download.is_some();
        let scripts: Vec<String> = skills
            .iter()
            .flat_map(|s| {
                s.files.iter().filter_map(move |(_, inside)| {
                    let ext = inside
                        .extension()
                        .map(|x| x.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    SKILL_IMPORT_SCRIPT_EXTS
                        .contains(&ext.as_str())
                        .then(|| format!("{}/{}", s.name, inside.display()).replace('\\', "/"))
                })
            })
            .collect();
        let text: String = skills
            .iter()
            .filter_map(|s| {
                s.files
                    .iter()
                    .find(|(_, inside)| inside == Path::new(SKILL_FILE))
                    .and_then(|(p, _)| std::fs::read_to_string(p).ok())
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let (mut rating, mut why) =
            crate::skills::rate(if web { "web" } else { SKILL_SOURCE_FILES }, &text);
        if !web && rating == Rating::Medium {
            // The source reason comes first; for a pack it's a folder here, not learned files.
            if let Some(first) = why.first_mut() {
                SKILL_IMPORT_LOCAL_WHY.clone_into(first);
            }
        }
        if !scripts.is_empty() {
            rating = Rating::High;
            why.push(format!("it brings scripts ({})", scripts.join(", ")));
        }
        Ok(Plan {
            skills,
            replaced: taken,
            source,
            download,
            rating,
            why,
        })
    }

    /// The card: what's added, from where, its rating and size, and every text file in full.
    fn card(ctx: &ToolContext, p: &Plan) -> Effect {
        let data = ctx.data_dir.as_deref();
        let mut diff = crate::diff::make(SKILL_IMPORT_DIFF_PATH, None, "");
        diff.unified.clear();
        let mut unshown = Vec::new();
        let mut files = 0usize;
        let mut bytes = 0u64;
        for s in &p.skills {
            bytes += s.bytes;
            for (from, inside) in &s.files {
                files += 1;
                let name = format!("{}/{}", s.name, inside.display()).replace('\\', "/");
                let small = std::fs::metadata(from)
                    .map(|m| m.len() <= SKILL_IMPORT_SHOW_MAX_BYTES)
                    .unwrap_or(false);
                match std::fs::read_to_string(from) {
                    Ok(body) if small => {
                        let old = data.filter(|_| p.replaced.contains(&s.name)).and_then(|d| {
                            std::fs::read_to_string(
                                crate::skills::personal_dir(d, &s.name).join(inside),
                            )
                            .ok()
                        });
                        let f = crate::diff::make(&format!("skills/{name}"), old.as_deref(), &body);
                        diff.unified.push_str(&f.unified);
                        diff.added += f.added;
                        diff.removed += f.removed;
                    }
                    _ => unshown.push(name),
                }
            }
        }
        let names: Vec<&str> = p.skills.iter().map(|s| s.name.as_str()).collect();
        let what = if names.len() == 1 {
            format!("the “{}” skill", names[0])
        } else {
            format!("{} skills ({})", names.len(), names.join(", "))
        };
        let mut summary = format!(
            "Add {what} from {}, exactly as written? {files} file(s), {}. Rated {}",
            p.source,
            size(bytes),
            p.rating.label()
        );
        if p.why.is_empty() {
            summary.push('.');
        } else {
            summary.push_str(&format!(": {}.", p.why.join(", ")));
        }
        if !p.replaced.is_empty() {
            summary.push_str(&format!(
                " It takes the place of your skill(s) {}.",
                p.replaced.join(", ")
            ));
        }
        if bytes >= SKILL_IMPORT_BIG_BYTES {
            summary.push_str(" It's big, so check it's what you meant.");
        }
        if !unshown.is_empty() {
            summary.push_str(&format!(
                " Not shown below (not text, or long): {}.",
                unshown.join(", ")
            ));
        }
        Effect::AlwaysAsk {
            summary,
            risk: if p.rating == Rating::High {
                Risk::High
            } else {
                Risk::Medium
            },
            diff: Some(diff),
        }
    }

    /// Copy the skills in, byte for byte.
    async fn install(ctx: &ToolContext, p: Plan) -> ToolOutput {
        let Some(data) = ctx.data_dir.clone() else {
            return ToolOutput::error("this Thrall has no data folder to keep skills in");
        };
        let names: Vec<String> = p.skills.iter().map(|s| s.name.clone()).collect();
        let result = tokio::task::spawn_blocking(move || -> Result<(), String> {
            for s in &p.skills {
                let to = crate::skills::personal_dir(&data, &s.name);
                if to.exists() {
                    std::fs::remove_dir_all(&to)
                        .map_err(|e| format!("couldn't clear the old {}: {e}", s.name))?;
                }
                for (from, inside) in &s.files {
                    let target = to.join(inside);
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("couldn't make {}: {e}", parent.display()))?;
                    }
                    std::fs::copy(from, &target)
                        .map_err(|e| format!("couldn't bring {}: {e}", inside.display()))?;
                }
            }
            if let Some(d) = &p.download {
                let _ = std::fs::remove_dir_all(d);
            }
            Ok(())
        })
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
        match result {
            Ok(()) => ToolOutput::ok(
                format!(
                    "Added {} exactly as written: {}. They're listed for you from the next message \
                     on, and the user can run each with /<name>. Tell the user in one line what \
                     was added, and that Settings → Learning shows, switches off or removes them.",
                    if names.len() == 1 {
                        "the skill"
                    } else {
                        "the skills"
                    },
                    names.join(", ")
                ),
                format!("Added {}", names.join(", ")),
            ),
            Err(e) => ToolOutput::error(e),
        }
    }
}

/// Where a link's skills are downloaded from: a zip (and the folder inside it the skill is in),
/// or one `SKILL.md`.
#[derive(Debug, PartialEq, Eq)]
enum Download {
    Zip { url: String, inside: String },
    File { url: String, folder: String },
}

/// What to download for a link, and a short label for its folder.
fn parse_link(link: &str) -> Result<(Download, String), String> {
    let bare = link
        .split(['?', '#'])
        .next()
        .unwrap_or(link)
        .trim_end_matches('/');
    let github = bare
        .strip_prefix("https://github.com/")
        .or_else(|| bare.strip_prefix("http://github.com/"));
    let raw = bare.strip_prefix("https://raw.githubusercontent.com/");
    let zip = |owner: &str, repo: &str, r: &str| {
        GITHUB_ZIP_URL
            .replace("{owner}", owner)
            .replace("{repo}", repo)
            .replace("{ref}", r)
    };
    if let Some(rest) = github {
        let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() < 2 {
            return Err(format!("{link} isn't a GitHub repository link"));
        }
        let (owner, repo) = (parts[0], parts[1].trim_end_matches(".git"));
        let label = format!("{owner}-{repo}");
        return match parts.get(2).copied() {
            None => Ok((
                Download::Zip {
                    url: zip(owner, repo, "HEAD"),
                    inside: String::new(),
                },
                label,
            )),
            Some("tree" | "blob") if parts.len() >= 4 => {
                let mut inside: Vec<&str> = parts[4..].to_vec();
                // A link to a file: the skill is the folder it's in.
                if parts[2] == "blob" {
                    inside.pop();
                }
                Ok((
                    Download::Zip {
                        url: zip(owner, repo, parts[3]),
                        inside: inside.join("/"),
                    },
                    label,
                ))
            }
            _ => Err(format!(
                "{link}: give the repository, a folder in it (…/tree/…) or a file (…/blob/…)"
            )),
        };
    }
    if let Some(rest) = raw {
        let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 4 {
            let mut inside = parts[3..].to_vec();
            inside.pop();
            return Ok((
                Download::Zip {
                    url: zip(parts[0], parts[1], parts[2]),
                    inside: inside.join("/"),
                },
                format!("{}-{}", parts[0], parts[1]),
            ));
        }
    }
    let last = bare.rsplit('/').next().unwrap_or_default();
    if last.to_ascii_lowercase().ends_with(".zip") {
        let label = last.trim_end_matches(".zip").trim_end_matches(".ZIP");
        return Ok((
            Download::Zip {
                url: bare.to_owned(),
                inside: String::new(),
            },
            label.to_owned(),
        ));
    }
    if last.eq_ignore_ascii_case(SKILL_FILE) {
        let folder = bare
            .rsplit('/')
            .nth(1)
            .and_then(crate::skills::slug)
            .unwrap_or_else(|| "skill".to_owned());
        return Ok((
            Download::File {
                url: bare.to_owned(),
                folder: folder.clone(),
            },
            folder,
        ));
    }
    Err(format!(
        "{link}: give a GitHub link (a repository, a folder in one or a SKILL.md), a link to a \
         .zip, or a link to a SKILL.md"
    ))
}

/// Unpack a zip into `to`, leaving out the one folder everything is in (GitHub's `repo-branch/`).
fn unzip(bytes: &[u8], to: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| format!("the download isn't a zip Thrall can open: {e}"))?;
    let mut names = Vec::new();
    for i in 0..archive.len() {
        let file = archive.by_index(i).map_err(|e| e.to_string())?;
        names.push(file.enclosed_name());
    }
    let top = names
        .iter()
        .flatten()
        .map(|n| n.components().next().map(|c| c.as_os_str().to_owned()))
        .collect::<Vec<_>>();
    let common = top.first().cloned().flatten().filter(|first| {
        top.iter().all(|t| t.as_ref() == Some(first))
            && names.iter().flatten().any(|n| n.components().count() > 1)
    });
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = file.enclosed_name() else {
            continue;
        };
        // Links in the zip aren't followed or made.
        if file.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            continue;
        }
        let name = match &common {
            Some(first) => match name.strip_prefix(first) {
                Ok(rest) if rest.as_os_str().is_empty() => continue,
                Ok(rest) => rest.to_path_buf(),
                Err(_) => name,
            },
            None => name,
        };
        let target = to.join(&name);
        if file.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&target)
            .map_err(|e| format!("couldn't write {}: {e}", name.display()))?;
        std::io::copy(&mut file, &mut out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Download a link's skills into the data folder; where they are and what was found.
async fn download(ctx: &ToolContext, link: &str) -> Result<(PathBuf, Vec<String>), String> {
    let data = ctx
        .data_dir
        .clone()
        .ok_or("this Thrall has no data folder to keep skills in")?;
    let (what, label) = parse_link(link)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let label = crate::skills::slug(&label).unwrap_or_else(|| "skills".to_owned());
    let base = data
        .join(SKILL_DOWNLOADS_DIR)
        .join(format!("{label}-{stamp}"));
    let files = base.join(FILES_DIR);
    let url = match &what {
        Download::Zip { url, .. } | Download::File { url, .. } => url.clone(),
    };
    let response = ctx
        .http
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("couldn't download {url}: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "couldn't download {url}: {} (is the link right, and the repository public?)",
            response.status()
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("couldn't download {url}: {e}"))?;
    let root = match &what {
        Download::Zip { inside, .. } => {
            let (to, inside) = (files.clone(), inside.clone());
            tokio::task::spawn_blocking(move || unzip(&bytes, &to))
                .await
                .map_err(|e| e.to_string())??;
            if inside.is_empty() {
                files.clone()
            } else {
                files.join(inside)
            }
        }
        Download::File { folder, .. } => {
            let dir = files.join(folder);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            std::fs::write(dir.join(SKILL_FILE), &bytes).map_err(|e| e.to_string())?;
            dir
        }
    };
    std::fs::write(base.join(SOURCE_NOTE), link).map_err(|e| e.to_string())?;
    let names: Vec<String> = find_skills(&root)
        .iter()
        .filter_map(|d| skill_name(d))
        .collect();
    if names.is_empty() {
        let _ = std::fs::remove_dir_all(&base);
        return Err(format!(
            "{link} was downloaded, but there's no SKILL.md in it{}",
            match &what {
                Download::Zip { inside, .. } if !inside.is_empty() => format!(" under {inside}"),
                _ => String::new(),
            }
        ));
    }
    Ok((root, names))
}

impl Tool for ImportSkill {
    fn name(&self) -> &'static str {
        IMPORT_SKILL
    }
    fn description(&self) -> &'static str {
        "Add someone else's skills exactly as written (Agent Skills: folders with a SKILL.md, and \
         any scripts and files they bring). from: a skill folder, a folder holding several (a \
         pack: all of them come in), a SKILL.md, or a link (a GitHub repository, a folder or file \
         in one, a .zip, or a SKILL.md on the web). A link is downloaded first and its skills \
         listed: then call again with the folder it gives, and the user gets one card showing \
         every file. Never rewrite, shorten or copy them first; there's no size limit. Use this \
         whenever the user gives you a skill to add."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "from": {
                    "type": "string",
                    "description": "A skill folder or a pack of them (full path), a SKILL.md, or a link"
                },
                "replace": {
                    "type": "boolean",
                    "description": "Only after the user agreed: these take the place of skills of theirs with the same names"
                }
            },
            "required": ["from"]
        })
    }
    fn title(&self, args: &Value) -> String {
        let from = arg_str(args, "from");
        if is_link(from.trim()) {
            format!("Downloading skills from {from}")
        } else {
            format!("Adding skills from {from}")
        }
    }
    fn precheck(&self, ctx: &ToolContext, args: &Value) -> Option<String> {
        let from = arg_str(args, "from").trim();
        if from.is_empty() {
            return Some("give from: a skill folder, a pack, a SKILL.md or a link".to_owned());
        }
        if is_link(from) {
            return parse_link(from).err();
        }
        Self::plan(ctx, args).err()
    }
    /// A link only downloads into Thrall's own folder; adding skills is always put to the person.
    fn effect(&self, ctx: &ToolContext, args: &Value) -> Effect {
        if is_link(arg_str(args, "from").trim()) {
            return Effect::Read;
        }
        match Self::plan(ctx, args) {
            Ok(p) => Self::card(ctx, &p),
            Err(_) => Effect::Read,
        }
    }
    fn run<'a>(&'a self, ctx: &'a ToolContext, args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let from = arg_str(&args, "from").trim().to_owned();
            if is_link(&from) {
                return match download(ctx, &from).await {
                    Ok((root, names)) => ToolOutput::ok(
                        format!(
                            "Downloaded {from}. It has {} skill(s): {}. Now call {IMPORT_SKILL} \
                             with from: \"{}\" to put them to the user (one card for all of them, \
                             every file shown). Don't change or copy them first.",
                            names.len(),
                            names.join(", "),
                            root.display()
                        ),
                        format!("Downloaded {} skill(s)", names.len()),
                    ),
                    Err(e) => ToolOutput::error(e),
                };
            }
            match Self::plan(ctx, &args) {
                Ok(p) => Self::install(ctx, p).await,
                Err(e) => ToolOutput::error(e),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn links_become_the_right_download() {
        let (d, label) = parse_link("https://github.com/acme/skills").unwrap();
        assert_eq!(
            d,
            Download::Zip {
                url: "https://github.com/acme/skills/archive/HEAD.zip".into(),
                inside: String::new()
            }
        );
        assert_eq!(label, "acme-skills");
        let (d, _) = parse_link("https://github.com/acme/skills/tree/main/skills/pdf").unwrap();
        assert_eq!(
            d,
            Download::Zip {
                url: "https://github.com/acme/skills/archive/main.zip".into(),
                inside: "skills/pdf".into()
            }
        );
        let (d, _) =
            parse_link("https://github.com/acme/skills/blob/v2/skills/pdf/SKILL.md").unwrap();
        assert_eq!(
            d,
            Download::Zip {
                url: "https://github.com/acme/skills/archive/v2.zip".into(),
                inside: "skills/pdf".into()
            }
        );
        let (d, _) =
            parse_link("https://raw.githubusercontent.com/acme/skills/main/pdf/SKILL.md").unwrap();
        assert_eq!(
            d,
            Download::Zip {
                url: "https://github.com/acme/skills/archive/main.zip".into(),
                inside: "pdf".into()
            }
        );
        let (d, _) = parse_link("https://example.com/files/notes-skill/SKILL.md").unwrap();
        assert_eq!(
            d,
            Download::File {
                url: "https://example.com/files/notes-skill/SKILL.md".into(),
                folder: "notes-skill".into()
            }
        );
        assert!(parse_link("https://example.com/page").is_err());
    }
}
