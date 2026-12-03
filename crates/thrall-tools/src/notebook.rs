//! The notebook: Markdown pages Thrall keeps about what matters (a person, a project, a place, a
//! preference, how something is done at home), one file per page, `[[links]]` between them. Plain
//! files, so they open in any editor or Obsidian, and a page changed by hand is simply what the
//! page says now.
//!
//! Everyone has their own notebook (in their own folder); the household shares one more (in the
//! engine's folder) that everyone reads and grown-ups change.

use std::path::{Path, PathBuf};

use crate::constants::{
    HOUSEHOLD_NOTEBOOK_DIR, NOTEBOOK_DIR, NOTEBOOK_EXT, NOTEBOOK_HOUSEHOLD, NOTEBOOK_MINE,
    NOTEBOOK_NAME_BAD_CHARS, NOTEBOOK_NAME_MAX_CHARS, NOTEBOOK_SEARCH_LIMIT,
    NOTEBOOK_SUMMARY_CHARS,
};
use crate::tool::Asker;

/// Which notebook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Book {
    /// The person's own.
    Mine,
    /// The one the household shares.
    Household,
}

impl Book {
    /// From a tool argument or request (`mine` when left out).
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "" | NOTEBOOK_MINE => Some(Self::Mine),
            NOTEBOOK_HOUSEHOLD => Some(Self::Household),
            _ => None,
        }
    }

    /// As tools and requests name it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mine => NOTEBOOK_MINE,
            Self::Household => NOTEBOOK_HOUSEHOLD,
        }
    }

    /// Its folder: in the person's own folder, or the engine's for the household.
    pub fn dir(self, own: Option<&Path>, shared: Option<&Path>) -> Option<PathBuf> {
        match self {
            Self::Mine => own.map(|d| d.join(NOTEBOOK_DIR)),
            Self::Household => shared.map(|d| d.join(HOUSEHOLD_NOTEBOOK_DIR)),
        }
    }

    /// Whether `asker` may change it: everyone their own; the household's, anyone but a child.
    pub fn can_change(self, asker: &Asker) -> bool {
        match self {
            Self::Mine => true,
            Self::Household => !asker.child,
        }
    }
}

/// One page in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    /// Its name (the file's, without `.md`).
    pub name: String,
    /// When it last changed, Unix ms.
    pub updated: i64,
    /// Its first line of text.
    pub summary: String,
}

/// A page's name, cleaned, or why it can't be one.
pub fn page_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    let name = name
        .strip_suffix(&format!(".{NOTEBOOK_EXT}"))
        .unwrap_or(name)
        .trim();
    if name.is_empty() {
        return Err("give the page a name (what it's about: \"Tiff\", \"Bin night\")".to_owned());
    }
    if name.chars().count() > NOTEBOOK_NAME_MAX_CHARS {
        return Err(format!(
            "a page name is at most {NOTEBOOK_NAME_MAX_CHARS} characters"
        ));
    }
    if name.starts_with('.')
        || name
            .chars()
            .any(|c| NOTEBOOK_NAME_BAD_CHARS.contains(&c) || c.is_control())
    {
        return Err(format!(
            "a page name can't start with a dot or have any of {}",
            NOTEBOOK_NAME_BAD_CHARS.iter().collect::<String>()
        ));
    }
    Ok(name.to_owned())
}

fn modified_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The page files in a notebook: (name, path).
fn files(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(String, PathBuf)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|x| x.to_string_lossy().eq_ignore_ascii_case(NOTEBOOK_EXT))
        })
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
        .collect();
    out.sort_by_key(|(n, _)| n.to_lowercase());
    out
}

/// The page called `name` (any case), if there is one.
pub fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    files(dir)
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name.trim()))
        .map(|(_, p)| p)
}

/// The first line of a page's text that isn't a heading (a page's `# Title` only repeats its
/// name), list marks and bold taken off, cut short. A page of headings only: its first heading.
fn first_line(text: &str) -> String {
    let lines = || text.lines().map(str::trim).filter(|l| !l.is_empty());
    let line = lines()
        .find(|l| !l.starts_with('#'))
        .map(|l| l.trim_start_matches(['-', '*', '+', ' ']).replace("**", ""))
        .or_else(|| {
            lines()
                .next()
                .map(|l| l.trim_start_matches('#').trim().to_owned())
        })
        .unwrap_or_default();
    let line = line.trim();
    let mut out: String = line.chars().take(NOTEBOOK_SUMMARY_CHARS).collect();
    if line.chars().count() > NOTEBOOK_SUMMARY_CHARS {
        out.push('…');
    }
    out
}

/// Every page, by name.
pub fn list(dir: &Path) -> Vec<Summary> {
    files(dir)
        .into_iter()
        .map(|(name, path)| Summary {
            summary: first_line(&std::fs::read_to_string(&path).unwrap_or_default()),
            updated: modified_ms(&path),
            name,
        })
        .collect()
}

/// Pages that mention every word of `query` (in their name or text), best first: name matches,
/// then the most mentions.
pub fn search(dir: &Path, query: &str) -> Vec<Summary> {
    let words: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return list(dir);
    }
    let mut hits: Vec<(usize, Summary)> = files(dir)
        .into_iter()
        .filter_map(|(name, path)| {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let hay = format!("{name}\n{text}").to_lowercase();
            if !words.iter().all(|w| hay.contains(w.as_str())) {
                return None;
            }
            let lname = name.to_lowercase();
            let score = words
                .iter()
                .map(|w| {
                    hay.matches(w.as_str()).count()
                        + if lname.contains(w.as_str()) { 100 } else { 0 }
                })
                .sum();
            Some((
                score,
                Summary {
                    summary: first_line(&text),
                    updated: modified_ms(&path),
                    name,
                },
            ))
        })
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    hits.into_iter()
        .take(NOTEBOOK_SEARCH_LIMIT)
        .map(|(_, s)| s)
        .collect()
}

/// A page's text and when it last changed.
pub fn read(dir: &Path, name: &str) -> Option<(String, String, i64)> {
    let path = find(dir, name)?;
    let text = std::fs::read_to_string(&path).ok()?;
    let name = path.file_stem()?.to_string_lossy().into_owned();
    Some((name, text, modified_ms(&path)))
}

/// Write a whole page (an existing one keeps its file, whatever case it was named in). Returns the
/// page's name.
pub fn write(dir: &Path, name: &str, text: &str) -> Result<String, String> {
    let name = page_name(name)?;
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("couldn't make the notebook's folder: {e}"))?;
    let path = find(dir, &name).unwrap_or_else(|| dir.join(format!("{name}.{NOTEBOOK_EXT}")));
    let mut text = text.trim_end().to_owned();
    text.push('\n');
    std::fs::write(&path, text).map_err(|e| format!("couldn't save the page: {e}"))?;
    Ok(path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or(name))
}

/// Remove a page. False when there's no such page.
pub fn remove(dir: &Path, name: &str) -> Result<bool, String> {
    match find(dir, name) {
        Some(path) => std::fs::remove_file(path)
            .map(|()| true)
            .map_err(|e| format!("couldn't remove the page: {e}")),
        None => Ok(false),
    }
}

/// The pages a text links to (`[[Page]]` or `[[Page|shown as]]`), in order, once each.
pub fn links(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        rest = &rest[start + 2..];
        let Some(end) = rest.find("]]") else {
            break;
        };
        let inner = &rest[..end];
        let target = inner.split('|').next().unwrap_or_default().trim();
        if !target.is_empty() && !out.iter().any(|l| l.eq_ignore_ascii_case(target)) {
            out.push(target.to_owned());
        }
        rest = &rest[end + 2..];
    }
    out
}

/// The links in `text` to pages that don't exist yet in `dir`.
pub fn missing_links(dir: &Path, text: &str) -> Vec<String> {
    links(text)
        .into_iter()
        .filter(|l| find(dir, l).is_none())
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("thrall-notebook-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn pages_are_files_found_in_any_case_with_links() {
        let dir = temp("pages");
        assert_eq!(
            write(
                &dir,
                "Bin night",
                "# Bin night\nTuesday. See [[Council]] and [[Sam|him]]."
            )
            .unwrap(),
            "Bin night"
        );
        assert!(dir.join("Bin night.md").is_file());
        // Same page in another case: the same file.
        write(&dir, "bin NIGHT.md", "# Bin night\nWednesday now.").unwrap();
        assert_eq!(list(&dir).len(), 1);
        let (name, text, _) = read(&dir, "BIN NIGHT").unwrap();
        assert_eq!(name, "Bin night");
        assert!(text.contains("Wednesday"));
        assert_eq!(
            links("[[Council]] [[Sam|him]] [[council]]"),
            vec!["Council", "Sam"]
        );
        write(&dir, "Sam", "Likes the car wash.").unwrap();
        assert_eq!(
            missing_links(&dir, "[[Sam]] and [[Council]]"),
            vec!["Council"]
        );
        assert_eq!(search(&dir, "car wash")[0].name, "Sam");
        // The summary skips the page's own title.
        assert_eq!(list(&dir)[0].summary, "Wednesday now.");
        assert!(remove(&dir, "sam").unwrap());
        assert!(!remove(&dir, "sam").unwrap());
        assert!(page_name("../evil").is_err());
        assert!(page_name(".hidden").is_err());
        assert!(page_name("  ").is_err());
    }

    #[test]
    fn children_read_the_household_notebook_but_cant_change_it() {
        let child = Asker {
            owner: false,
            child: true,
        };
        let adult = Asker {
            owner: false,
            child: false,
        };
        assert!(!Book::Household.can_change(&child));
        assert!(Book::Mine.can_change(&child));
        assert!(Book::Household.can_change(&adult));
        let own = Path::new("/p/people/sam");
        let shared = Path::new("/p");
        assert_eq!(
            Book::Mine.dir(Some(own), Some(shared)).unwrap(),
            own.join("notebook")
        );
        assert_eq!(
            Book::Household.dir(Some(own), Some(shared)).unwrap(),
            shared.join("household-notebook")
        );
        assert_eq!(Book::parse(""), Some(Book::Mine));
        assert_eq!(Book::parse("Household"), Some(Book::Household));
        assert_eq!(Book::parse("work"), None);
    }
}
