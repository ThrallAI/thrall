//! import_skill: someone else's skills come in exactly as written, a whole pack on one card.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use thrall_protocol::Risk;
use thrall_store::{NewSession, SqliteStore, Store};
use thrall_tools::tools::ImportSkill;
use thrall_tools::{Cancel, Effect, Tool, ToolContext};

async fn ctx(name: &str) -> (ToolContext, PathBuf) {
    let root = std::env::temp_dir().join(format!("thrall-import-{name}-{}", std::process::id()));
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
            data_dir: Some(data),
            mcp: None,
            memory: None,
            browser: Default::default(),
            disabled_skills: Vec::new(),
            pc: None,
            asker: Default::default(),
            shared_dir: None,
        },
        root,
    )
}

/// A pack like the popular ones: two skills under `skills/`, real YAML front matter, a script,
/// a long body and tooling folders that aren't part of the skill.
fn make_pack(root: &Path) -> PathBuf {
    let pack = root.join("their-pack");
    let pdf = pack.join("skills").join("pdf-tools");
    let notes = pack.join("skills").join("meeting-notes");
    std::fs::create_dir_all(pdf.join("scripts")).unwrap();
    std::fs::create_dir_all(notes.join("node_modules").join("x")).unwrap();
    std::fs::create_dir_all(pack.join(".git")).unwrap();
    let long = "Step.\n".repeat(20_000);
    std::fs::write(
        pdf.join("SKILL.md"),
        format!(
            "---\nname: pdf-tools\ndescription: >\n  Fill, split and merge PDF files\n  with the \
             bundled scripts.\nlicense: MIT\nmetadata:\n  name: not-this\n  version: 2\n---\n\n# \
             PDF tools\n\n{long}"
        ),
    )
    .unwrap();
    std::fs::write(pdf.join("scripts").join("fill.py"), "print('fill')\n").unwrap();
    std::fs::write(pdf.join("REFERENCE.md"), "# Reference\nForms.\n").unwrap();
    std::fs::write(
        notes.join("SKILL.md"),
        "---\nname: 'meeting-notes'\ndescription: \"Write up meeting notes.\"\n---\nNotes steps.\n",
    )
    .unwrap();
    std::fs::write(notes.join("node_modules").join("x").join("i.js"), "x").unwrap();
    pack
}

#[tokio::test]
async fn a_pack_comes_in_exactly_as_written_on_one_card() {
    let (ctx, root) = ctx("pack").await;
    let pack = make_pack(&root);
    let args = json!({ "from": pack.display().to_string() });
    assert_eq!(ImportSkill.precheck(&ctx, &args), None);

    // One card for the pack: both names, the script makes it High, every text file shown.
    let Effect::AlwaysAsk {
        summary,
        risk,
        diff,
    } = ImportSkill.effect(&ctx, &args)
    else {
        panic!("adding someone else's skills is always put to the person");
    };
    assert!(
        summary.contains("2 skills (meeting-notes, pdf-tools)"),
        "{summary}"
    );
    assert!(summary.contains("exactly as written"), "{summary}");
    assert!(summary.contains("pdf-tools/scripts/fill.py"), "{summary}");
    assert_eq!(risk, Risk::High);
    let unified = diff.unwrap().unified;
    assert!(
        unified.contains("skills/pdf-tools/REFERENCE.md"),
        "{unified}"
    );
    assert!(unified.contains("print('fill')"), "{unified}");
    assert!(
        !unified.contains("node_modules"),
        "tooling folders don't come"
    );

    let out = ImportSkill.run(&ctx, args.clone()).await;
    assert!(out.ok, "{}", out.content);
    let data = ctx.data_dir.clone().unwrap();
    // Byte for byte, under their own names (front matter, not a nested metadata name).
    for (from, to) in [
        ("skills/pdf-tools/SKILL.md", "skills/pdf-tools/SKILL.md"),
        (
            "skills/pdf-tools/scripts/fill.py",
            "skills/pdf-tools/scripts/fill.py",
        ),
        (
            "skills/meeting-notes/SKILL.md",
            "skills/meeting-notes/SKILL.md",
        ),
    ] {
        assert_eq!(
            std::fs::read(pack.join(from)).unwrap(),
            std::fs::read(data.join(to)).unwrap(),
            "{from}"
        );
    }
    assert!(!data.join("skills/not-this").exists());
    assert!(!data.join("skills/meeting-notes/node_modules").exists());

    // Read back whole (no cut), with the folded description on one line.
    let skills = thrall_tools::skills::personal(&data);
    let pdf = skills.iter().find(|s| s.name == "pdf-tools").unwrap();
    assert_eq!(
        pdf.description,
        "Fill, split and merge PDF files with the bundled scripts."
    );
    assert!(
        pdf.body.len() > 100_000,
        "the whole body: {}",
        pdf.body.len()
    );
    let notes = skills.iter().find(|s| s.name == "meeting-notes").unwrap();
    assert_eq!(notes.description, "Write up meeting notes.");

    // Again: they exist, so it asks before replacing; with replace it's allowed.
    let again = ImportSkill.precheck(&ctx, &args).unwrap();
    assert!(again.contains("replace: true"), "{again}");
    let replace = json!({ "from": pack.display().to_string(), "replace": true });
    assert_eq!(ImportSkill.precheck(&ctx, &replace), None);
    let Effect::AlwaysAsk { summary, .. } = ImportSkill.effect(&ctx, &replace) else {
        panic!("asks");
    };
    assert!(summary.contains("takes the place of"), "{summary}");
}

#[tokio::test]
async fn one_skill_from_its_skill_md_and_clear_refusals() {
    let (ctx, root) = ctx("one").await;
    let pack = make_pack(&root);
    let one = pack.join("skills/meeting-notes/SKILL.md");
    let args = json!({ "from": one.display().to_string() });
    let Effect::AlwaysAsk { summary, risk, .. } = ImportSkill.effect(&ctx, &args) else {
        panic!("asks");
    };
    assert!(summary.contains("the “meeting-notes” skill"), "{summary}");
    assert_eq!(risk, Risk::Medium, "no scripts, from this computer");
    let empty = root.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let why = ImportSkill
        .precheck(&ctx, &json!({ "from": empty.display().to_string() }))
        .unwrap();
    assert!(why.contains("no SKILL.md"), "{why}");
    let why = ImportSkill
        .precheck(&ctx, &json!({ "from": "https://example.com/page" }))
        .unwrap();
    assert!(why.contains("GitHub link"), "{why}");
    // A link only downloads into Thrall's own folder: nothing to ask yet.
    assert_eq!(
        ImportSkill.effect(&ctx, &json!({ "from": "https://github.com/acme/skills" })),
        Effect::Read
    );
}

/// A tiny HTTP server that answers every request with `body` once.
async fn serve_once(body: Vec<u8>) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = vec![0u8; 4096];
        let _ = sock.read(&mut buf).await;
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        sock.write_all(head.as_bytes()).await.unwrap();
        sock.write_all(&body).await.unwrap();
    });
    format!("http://{addr}/acme-skills-main.zip")
}

#[tokio::test]
async fn a_link_is_downloaded_then_put_to_the_person() {
    use std::io::Write;
    let (ctx, _root) = ctx("link").await;
    // Shaped like a GitHub archive: everything inside one repo-branch folder.
    let mut zipped = Vec::new();
    {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(&mut zipped));
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("skills-main/README.md", opts).unwrap();
        w.write_all(b"# A pack\n").unwrap();
        w.start_file("skills-main/skills/haiku/SKILL.md", opts)
            .unwrap();
        w.write_all(b"---\nname: haiku\ndescription: Write a haiku.\n---\nFive, seven, five.\n")
            .unwrap();
        w.start_file("skills-main/skills/haiku/run.sh", opts)
            .unwrap();
        w.write_all(b"echo hi\n").unwrap();
        w.finish().unwrap();
    }
    let link = serve_once(zipped).await;
    let out = ImportSkill.run(&ctx, json!({ "from": link })).await;
    assert!(out.ok, "{}", out.content);
    assert!(out.content.contains("1 skill(s): haiku"), "{}", out.content);
    let folder = out
        .content
        .split("from: \"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .unwrap()
        .to_owned();
    let args = json!({ "from": folder });
    let Effect::AlwaysAsk { summary, risk, .. } = ImportSkill.effect(&ctx, &args) else {
        panic!("asks");
    };
    // The card names the link it came from, and the web plus a script make it High.
    assert!(summary.contains(&link), "{summary}");
    assert_eq!(risk, Risk::High);
    let added = ImportSkill.run(&ctx, args).await;
    assert!(added.ok, "{}", added.content);
    let data = ctx.data_dir.clone().unwrap();
    assert_eq!(
        std::fs::read_to_string(data.join("skills/haiku/run.sh")).unwrap(),
        "echo hi\n"
    );
    // The download is cleared away once it's in.
    let left = std::fs::read_dir(data.join("skill-downloads"))
        .unwrap()
        .count();
    assert_eq!(left, 0);
}
