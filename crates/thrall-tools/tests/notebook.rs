//! The notebook tools: pages Thrall keeps, the household's shared one, and who may change it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;
use thrall_store::{NewSession, SqliteStore, Store};
use thrall_tools::tools::{NotebookList, NotebookRead, NotebookWrite};
use thrall_tools::{Asker, Cancel, Effect, Tool, ToolContext};

async fn ctx(name: &str) -> (ToolContext, PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "thrall-notebook-tool-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let workspace = root.join("work");
    let data = root.join("data");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    let store = SqliteStore::open_in_memory().await.unwrap();
    store.ensure_user("u", "U", 1).await.unwrap();
    store
        .create_session(NewSession {
            id: "s".into(),
            user_id: "u".into(),
            workspace: None,
            at: 1,
        })
        .await
        .unwrap();
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    (
        ToolContext {
            workspace,
            store: Arc::new(store),
            user_id: "u".into(),
            session_id: "s".into(),
            http: reqwest::Client::new(),
            output: tx,
            reads: Default::default(),
            cancel: Cancel::never(),
            data_dir: Some(data.join("people").join("sam")),
            mcp: None,
            memory: None,
            browser: Default::default(),
            disabled_skills: Vec::new(),
            pc: None,
            asker: Default::default(),
            shared_dir: Some(data.clone()),
        },
        root,
    )
}

#[tokio::test]
async fn own_pages_change_quietly_household_ones_ask_and_children_only_read() {
    let (mut ctx, root) = ctx("rules").await;
    // Sam's own notebook: written straight away, in Sam's own folder.
    let mine = json!({"page": "Sam", "text": "# Sam\nLikes [[Car wash]] days.", "why": "new"});
    assert_eq!(NotebookWrite.precheck(&ctx, &mine), None);
    assert_eq!(NotebookWrite.effect(&ctx, &mine), Effect::Read);
    let out = NotebookWrite.run(&ctx, mine).await;
    assert!(out.ok, "{}", out.content);
    assert!(
        out.content.contains("Car wash"),
        "missing link named: {}",
        out.content
    );
    assert!(root.join("data/people/sam/notebook/Sam.md").is_file());

    // The household notebook: an adult's change is put to them, with the change shown.
    let house = json!({"book": "household", "page": "Bin night", "text": "Tuesday, green bin.", "why": "bins"});
    let Effect::AlwaysAsk { summary, diff, .. } = NotebookWrite.effect(&ctx, &house) else {
        panic!("a household change asks");
    };
    assert!(summary.contains("Everyone at home reads it"), "{summary}");
    assert!(diff.unwrap().unified.contains("green bin"));
    assert!(NotebookWrite.run(&ctx, house).await.ok);
    assert!(root.join("data/household-notebook/Bin night.md").is_file());

    // A child reads it, but can't change it (refused before any card).
    ctx.asker = Asker {
        owner: false,
        child: true,
    };
    let read = NotebookRead
        .run(&ctx, json!({"book": "household", "page": "bin night"}))
        .await;
    assert!(
        read.ok && read.content.contains("green bin"),
        "{}",
        read.content
    );
    let change = json!({"book": "household", "page": "Bin night", "text": "No bins!", "why": "x"});
    let why = NotebookWrite.precheck(&ctx, &change).unwrap();
    assert!(why.contains("grown-up"), "{why}");
    assert!(!NotebookWrite.run(&ctx, change).await.ok);
    // Their own notebook still works.
    let own = json!({"page": "Games", "text": "Minecraft.", "why": "new"});
    assert_eq!(NotebookWrite.precheck(&ctx, &own), None);

    // Searching finds the page by what it says.
    let found = NotebookList.run(&ctx, json!({"query": "car wash"})).await;
    assert!(found.content.contains("- Sam"), "{}", found.content);
    // Secrets don't go in.
    let key = json!({"page": "Keys", "text": "api key sk-proj-abcdefghijklmnopqrstuvwxyz0123456789", "why": "x"});
    assert!(NotebookWrite.precheck(&ctx, &key).is_some());
}
