//! The notebook's tools: list or search pages, read one, write one (see [`crate::notebook`]).

use futures::future::BoxFuture;
use serde_json::{Value, json};
use thrall_gates::Effect;
use thrall_protocol::Risk;

use crate::constants::{NOTEBOOK_CHILD_REFUSAL, NOTEBOOK_LIST, NOTEBOOK_READ, NOTEBOOK_WRITE};
use crate::notebook::{self, Book};
use crate::tool::{Tool, ToolContext, ToolOutput, arg_str};

/// The `book` argument, for every notebook tool.
fn book_param() -> Value {
    json!({
        "type": "string",
        "enum": ["mine", "household"],
        "description": "mine (default): this person's own notebook. household: the one everyone at home shares"
    })
}

/// The notebook a call is about, and its folder; or why it can't be used.
fn book_of(ctx: &ToolContext, args: &Value) -> Result<(Book, std::path::PathBuf), String> {
    let book = Book::parse(arg_str(args, "book")).ok_or("book is mine or household")?;
    let dir = book
        .dir(ctx.data_dir.as_deref(), ctx.shared_dir.as_deref())
        .ok_or("this Thrall has no data folder to keep a notebook in")?;
    Ok((book, dir))
}

fn when(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| t.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

/// List or search the notebook's pages.
pub struct NotebookList;

impl Tool for NotebookList {
    fn name(&self) -> &'static str {
        NOTEBOOK_LIST
    }
    fn description(&self) -> &'static str {
        "List the pages in the notebook, or search them: query finds pages that mention every \
         word (best first). Look here before answering about people, places, plans or how things \
         are done, and before writing a page (to update the one that exists)."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "book": book_param(),
                "query": { "type": "string", "description": "Words to look for; leave out to list every page" }
            }
        })
    }
    fn title(&self, args: &Value) -> String {
        let query = arg_str(args, "query");
        if query.trim().is_empty() {
            "Looking through the notebook".to_owned()
        } else {
            format!("Searching the notebook for {query}")
        }
    }
    fn precheck(&self, ctx: &ToolContext, args: &Value) -> Option<String> {
        book_of(ctx, args).err()
    }
    fn effect(&self, _ctx: &ToolContext, _args: &Value) -> Effect {
        Effect::Read
    }
    fn run<'a>(&'a self, ctx: &'a ToolContext, args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let (book, dir) = match book_of(ctx, &args) {
                Ok(b) => b,
                Err(e) => return ToolOutput::error(e),
            };
            let query = arg_str(&args, "query").trim().to_owned();
            let pages = if query.is_empty() {
                notebook::list(&dir)
            } else {
                notebook::search(&dir, &query)
            };
            if pages.is_empty() {
                let none = if query.is_empty() {
                    format!("The {} notebook has no pages yet.", book.as_str())
                } else {
                    format!(
                        "No page in the {} notebook mentions {query}.",
                        book.as_str()
                    )
                };
                return ToolOutput::ok(none, "No pages");
            }
            let lines: Vec<String> = pages
                .iter()
                .map(|p| format!("- {} (updated {}): {}", p.name, when(p.updated), p.summary))
                .collect();
            ToolOutput::ok(
                format!("{} notebook:\n{}", book.as_str(), lines.join("\n")),
                format!("{} page(s)", pages.len()),
            )
        })
    }
}

/// Read one page.
pub struct NotebookRead;

impl Tool for NotebookRead {
    fn name(&self) -> &'static str {
        NOTEBOOK_READ
    }
    fn description(&self) -> &'static str {
        "Read a page of the notebook in full (by its name, any case)."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "book": book_param(),
                "page": { "type": "string", "description": "The page's name" }
            },
            "required": ["page"]
        })
    }
    fn title(&self, args: &Value) -> String {
        format!("Reading the notebook page {}", arg_str(args, "page"))
    }
    fn precheck(&self, ctx: &ToolContext, args: &Value) -> Option<String> {
        book_of(ctx, args).err()
    }
    fn effect(&self, _ctx: &ToolContext, _args: &Value) -> Effect {
        Effect::Read
    }
    fn run<'a>(&'a self, ctx: &'a ToolContext, args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let (book, dir) = match book_of(ctx, &args) {
                Ok(b) => b,
                Err(e) => return ToolOutput::error(e),
            };
            let page = arg_str(&args, "page");
            match notebook::read(&dir, page) {
                Some((name, text, updated)) => ToolOutput::ok(
                    format!("{name} (updated {}):\n\n{text}", when(updated)),
                    format!("Read {name}"),
                ),
                None => ToolOutput::error(format!(
                    "there's no page called {page} in the {} notebook (notebook_list shows them)",
                    book.as_str()
                )),
            }
        })
    }
}

/// Write a whole page.
pub struct NotebookWrite;

impl NotebookWrite {
    fn check(
        ctx: &ToolContext,
        args: &Value,
    ) -> Result<(Book, std::path::PathBuf, String), String> {
        let (book, dir) = book_of(ctx, args)?;
        if !book.can_change(&ctx.asker) {
            return Err(NOTEBOOK_CHILD_REFUSAL.to_owned());
        }
        let name = notebook::page_name(arg_str(args, "page"))?;
        let text = arg_str(args, "text");
        if text.trim().is_empty() {
            return Err("give the page's whole text (Markdown)".to_owned());
        }
        thrall_gates::memory_gate(&format!("{name}\n{text}"))?;
        Ok((book, dir, name))
    }
}

impl Tool for NotebookWrite {
    fn name(&self) -> &'static str {
        NOTEBOOK_WRITE
    }
    fn description(&self) -> &'static str {
        "Write a page of the notebook: its whole text in Markdown (read it first if it exists, and \
         keep what's still true). One page per thing (a person, a project, a place, a preference, \
         how something is done), named for it; link other pages with [[Page]]. Your own notebook \
         changes quietly; a change to the household notebook is put to the person first."
    }
    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "book": book_param(),
                "page": { "type": "string", "description": "The page's name: what it's about (\"Tiff\", \"Bin night\")" },
                "text": { "type": "string", "description": "The whole page, Markdown" },
                "why": { "type": "string", "description": "What changed, in a few words" }
            },
            "required": ["page", "text", "why"]
        })
    }
    fn title(&self, args: &Value) -> String {
        format!("Writing the notebook page {}", arg_str(args, "page"))
    }
    fn precheck(&self, ctx: &ToolContext, args: &Value) -> Option<String> {
        Self::check(ctx, args).err()
    }
    /// The person's own notebook is Thrall's to keep; the household's is everyone's, so a change
    /// is put to the person with what it changes.
    fn effect(&self, ctx: &ToolContext, args: &Value) -> Effect {
        match Self::check(ctx, args) {
            Ok((Book::Household, dir, name)) => {
                let old = notebook::read(&dir, &name).map(|(_, t, _)| t);
                Effect::AlwaysAsk {
                    summary: format!(
                        "Change the household notebook page “{name}”? Everyone at home reads it. \
                         ({})",
                        arg_str(args, "why")
                    ),
                    risk: Risk::Medium,
                    diff: Some(crate::diff::make(
                        &format!("household notebook/{name}.md"),
                        old.as_deref(),
                        arg_str(args, "text"),
                    )),
                }
            }
            _ => Effect::Read,
        }
    }
    fn run<'a>(&'a self, ctx: &'a ToolContext, args: Value) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let (book, dir, name) = match Self::check(ctx, &args) {
                Ok(c) => c,
                Err(e) => return ToolOutput::error(e),
            };
            let text = arg_str(&args, "text").to_owned();
            let existed = notebook::find(&dir, &name).is_some();
            let name = match notebook::write(&dir, &name, &text) {
                Ok(n) => n,
                Err(e) => return ToolOutput::error(e),
            };
            let missing = notebook::missing_links(&dir, &text);
            let mut out = format!(
                "{} the {} notebook page {name}.",
                if existed { "Updated" } else { "Started" },
                book.as_str()
            );
            if !missing.is_empty() {
                out.push_str(&format!(
                    " It links to pages that don't exist yet: {} (write them when there's \
                     something to say).",
                    missing.join(", ")
                ));
            }
            ToolOutput::ok(out, format!("Notebook: {name}"))
        })
    }
}
