//! The notebook's requests from the apps (`notebook.list`, `.get`, `.save`, `.remove`): the same
//! pages Thrall keeps with its notebook tools, read and changed by hand.

use thrall_protocol::{NotebookPageInfo, Reply};
use thrall_tools::Asker;
use thrall_tools::constants::NOTEBOOK_CHILD_REFUSAL;
use thrall_tools::notebook::{self, Book};

use crate::state::AppState;

/// Who's asking, as the notebook tools see them.
fn asker(state: &AppState) -> Asker {
    Asker {
        owner: state.user_id == state.owner_id,
        child: state.companions.rules(&state.user_id).child.is_some(),
    }
}

/// The notebook named, and its folder.
fn book(state: &AppState, name: &str) -> Result<(Book, std::path::PathBuf), String> {
    let book = Book::parse(name).ok_or("The notebook is mine or household.")?;
    let dir = book
        .dir(state.my_dir().as_deref(), state.data_dir.as_deref())
        .ok_or("This Thrall has no data folder to keep a notebook in.")?;
    Ok((book, dir))
}

/// A notebook's pages.
pub fn list(state: &AppState, name: &str) -> Result<Reply, String> {
    let (book, dir) = book(state, name)?;
    Ok(Reply::NotebookListed {
        book: book.as_str().to_owned(),
        pages: notebook::list(&dir)
            .into_iter()
            .map(|p| NotebookPageInfo {
                name: p.name,
                updated: p.updated,
                summary: p.summary,
            })
            .collect(),
        can_change: book.can_change(&asker(state)),
    })
}

/// One page in full.
pub fn get(state: &AppState, name: &str, page: &str) -> Result<Reply, String> {
    let (book, dir) = book(state, name)?;
    let (page, text, updated) =
        notebook::read(&dir, page).ok_or_else(|| format!("There's no page called {page}."))?;
    Ok(Reply::NotebookPage {
        book: book.as_str().to_owned(),
        name: page,
        text,
        updated,
        can_change: book.can_change(&asker(state)),
    })
}

/// Save a page the person wrote.
pub fn save(state: &AppState, name: &str, page: &str, text: &str) -> Result<Reply, String> {
    let (book, dir) = book(state, name)?;
    if !book.can_change(&asker(state)) {
        return Err(capitalised(NOTEBOOK_CHILD_REFUSAL));
    }
    if text.trim().is_empty() {
        return Err("A page needs some text (or remove it).".to_owned());
    }
    thrall_gates::memory_gate(&format!("{page}\n{text}")).map_err(|e| capitalised(&e))?;
    let saved = notebook::write(&dir, page, text).map_err(|e| capitalised(&e))?;
    get(state, name, &saved)
}

/// Remove a page.
pub fn remove(state: &AppState, name: &str, page: &str) -> Result<Reply, String> {
    let (book, dir) = book(state, name)?;
    if !book.can_change(&asker(state)) {
        return Err(capitalised(NOTEBOOK_CHILD_REFUSAL));
    }
    if !notebook::remove(&dir, page).map_err(|e| capitalised(&e))? {
        return Err(format!("There's no page called {page}."));
    }
    list(state, name)
}

/// A tool's lower-case reason as a sentence for the apps.
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    let mut out: String = chars
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    out.push_str(chars.as_str());
    if !out.ends_with('.') {
        out.push('.');
    }
    out
}
