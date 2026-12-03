// Settings → Notebook: the pages Thrall keeps (the person's own, and the household's shared one),
// to read, search, change by hand, start or remove. Thrall writes them with its notebook tools; the
// engine decides who may change what (a child reads the household notebook but can't change it).

import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";

import type { Engine, ReplyOf } from "../engine";
import { NOTEBOOK_BOOKS, NOTEBOOK_BUILD_HINT } from "../constants";
import { Markdown } from "./Markdown";

type Listed = ReplyOf<"notebook.listed">;
type Page = ReplyOf<"notebook.page">;
type Status = (s: { text: string; warn?: boolean }) => void;
type Book = (typeof NOTEBOOK_BOOKS)[number]["id"];

function said(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

function when(ms: number): string {
  return new Date(ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

/** The pages a page links to (`[[Page]]` or `[[Page|shown as]]`), once each. */
export function pageLinks(text: string): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(/\[\[([^\]|]+)(?:\|[^\]]*)?\]\]/g)) {
    const target = (m[1] ?? "").trim();
    if (target && !out.some((l) => l.toLowerCase() === target.toLowerCase())) out.push(target);
  }
  return out;
}

/** A page's text for reading: links shown as their words (they're listed below to open). */
export function readable(text: string): string {
  return text.replace(/\[\[([^\]|]+)(?:\|([^\]]*))?\]\]/g, (_m, target: string, shown?: string) => `**${(shown ?? target).trim()}**`);
}

export function Notebook({
  engine,
  onStatus,
  Group,
}: {
  engine: Engine | null;
  onStatus: Status;
  Group: (p: { title: string; note?: string; children: ReactNode }) => ReactNode;
}) {
  const [book, setBook] = useState<Book>("mine");
  const [listed, setListed] = useState<Listed | null>(null);
  const [query, setQuery] = useState("");
  const [page, setPage] = useState<Page | null>(null);
  // The page being written: its name (fixed for an existing page) and text.
  const [draft, setDraft] = useState<{ name: string; text: string; isNew: boolean } | null>(null);
  const [removing, setRemoving] = useState(false);

  const load = useCallback(
    (which: Book) => {
      engine
        ?.request<"notebook.listed">({ type: "notebook.list", book: which })
        .then(setListed)
        .catch((e: unknown) => onStatus({ text: said(e), warn: true }));
    },
    [engine, onStatus],
  );
  useEffect(() => {
    setPage(null);
    setDraft(null);
    load(book);
  }, [book, load]);

  const open = (name: string) =>
    engine
      ?.request<"notebook.page">({ type: "notebook.get", book, page: name })
      .then((p) => {
        setPage(p);
        setDraft(null);
        setRemoving(false);
      })
      .catch(() => setDraft({ name, text: `# ${name}\n\n`, isNew: true }));

  const save = () => {
    if (!draft) return;
    engine
      ?.request<"notebook.page">({ type: "notebook.save", book, page: draft.name, text: draft.text })
      .then((p) => {
        setPage(p);
        setDraft(null);
        onStatus({ text: `Saved ${p.name}.` });
        load(book);
      })
      .catch((e: unknown) => onStatus({ text: said(e), warn: true }));
  };

  const remove = () => {
    if (!page) return;
    engine
      ?.request<"notebook.listed">({ type: "notebook.remove", book, page: page.name })
      .then((l) => {
        setListed(l);
        setPage(null);
        setRemoving(false);
        onStatus({ text: `Removed ${page.name}.` });
      })
      .catch((e: unknown) => onStatus({ text: said(e), warn: true }));
  };

  const pages = useMemo(() => {
    const all = listed?.pages ?? [];
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    if (words.length === 0) return all;
    return all.filter((p) => words.every((w) => `${p.name} ${p.summary}`.toLowerCase().includes(w)));
  }, [listed, query]);
  const canChange = listed?.can_change ?? false;
  const known = (name: string) => (listed?.pages ?? []).some((p) => p.name.toLowerCase() === name.toLowerCase());
  const note =
    book === "household"
      ? "Shared by everyone at home: wifi, bin night, allergies, how the TV works. Changes Thrall makes to it are put to you first."
      : "Pages Thrall keeps about what matters to you, one per thing, kept up to date as it learns. Plain files you can also open in any editor.";

  return (
    <Group title="Notebook" note={note}>
      <div className="th-notebook-bar" role="tablist" aria-label="Which notebook">
        {NOTEBOOK_BOOKS.map((b) => (
          <button
            key={b.id}
            type="button"
            role="tab"
            aria-selected={book === b.id}
            className={`th-btn ${book === b.id ? "th-btn-primary" : "th-btn-quiet"}`}
            onClick={() => setBook(b.id)}
          >
            {b.label}
          </button>
        ))}
        <input
          className="th-input"
          type="search"
          placeholder="Search pages"
          aria-label="Search pages"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        {canChange ? (
          <button type="button" className="th-btn" onClick={() => setDraft({ name: "", text: "", isNew: true })}>
            New page
          </button>
        ) : null}
      </div>
      {!canChange && listed ? <p className="th-set-empty">You can read the household notebook; a grown-up changes it.</p> : null}

      {draft ? (
        <div className="th-notebook-edit">
          {draft.isNew ? (
            <input
              className="th-input"
              aria-label="Page name"
              placeholder="What it's about, e.g. Bin night"
              value={draft.name}
              autoFocus
              onChange={(e) => setDraft({ ...draft, name: e.target.value })}
            />
          ) : (
            <p className="th-notebook-title">{draft.name}</p>
          )}
          <textarea
            className="th-input th-skill-text"
            aria-label="Page text"
            value={draft.text}
            onChange={(e) => setDraft({ ...draft, text: e.target.value })}
          />
          <div className="th-set-add">
            <button type="button" className="th-btn th-btn-primary" disabled={!draft.name.trim() || !draft.text.trim()} onClick={save}>
              Save
            </button>
            <button type="button" className="th-btn th-btn-quiet" onClick={() => setDraft(null)}>
              Cancel
            </button>
          </div>
        </div>
      ) : page ? (
        <div className="th-notebook-page">
          <div className="th-notebook-head">
            <button type="button" className="th-btn th-btn-quiet" onClick={() => setPage(null)}>
              ← All pages
            </button>
            <span className="th-notebook-when">Updated {when(page.updated)}</span>
          </div>
          <div className="md-wrap">
            <Markdown text={readable(page.text)} />
          </div>
          {pageLinks(page.text).length > 0 ? (
            <div className="th-notebook-links">
              <span>Links:</span>
              {pageLinks(page.text).map((l) =>
                known(l) || canChange ? (
                  <button key={l} type="button" className="th-btn th-btn-quiet" onClick={() => void open(l)}>
                    {known(l) ? l : `${l} (new page)`}
                  </button>
                ) : (
                  <span key={l}>{l}</span>
                ),
              )}
            </div>
          ) : null}
          {page.can_change ? (
            <div className="th-set-add">
              <button type="button" className="th-btn" onClick={() => setDraft({ name: page.name, text: page.text, isNew: false })}>
                Edit
              </button>
              {removing ? (
                <>
                  <button type="button" className="th-btn th-btn-danger" onClick={remove}>
                    Remove {page.name}
                  </button>
                  <button type="button" className="th-btn th-btn-quiet" onClick={() => setRemoving(false)}>
                    Keep
                  </button>
                </>
              ) : (
                <button type="button" className="th-btn th-btn-quiet" onClick={() => setRemoving(true)}>
                  Remove…
                </button>
              )}
            </div>
          ) : null}
        </div>
      ) : listed && listed.pages.length === 0 ? (
        <p className="th-set-empty">No pages yet. {NOTEBOOK_BUILD_HINT}</p>
      ) : (
        <ul className="th-notebook-list">
          {pages.map((p) => (
            <li key={p.name}>
              <button type="button" className="th-notebook-item" onClick={() => void open(p.name)}>
                <span className="th-notebook-name">{p.name}</span>
                <span className="th-notebook-summary">{p.summary}</span>
                <span className="th-notebook-when">{when(p.updated)}</span>
              </button>
            </li>
          ))}
          {pages.length === 0 ? <li className="th-set-empty">No page matches.</li> : null}
        </ul>
      )}
    </Group>
  );
}
