// Settings → Backup and restore (the owner's alone): back Thrall up now, the backups in the
// backups folder, and putting one back. The engine makes, checks and swaps them; this only asks.

import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";

import type { Engine, ReplyOf } from "../engine";
import { BACKUP_POLL_MS, CLIENT_KIND, RESTORE_TIMEOUT_MS } from "../constants";

type Listed = ReplyOf<"backup.listed">;
type Status = (s: { text: string; warn?: boolean }) => void;

function when(ms: number): string {
  return new Date(ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

function size(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

function why(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export function Backups({
  engine,
  onStatus,
  Row,
  Group,
}: {
  engine: Engine | null;
  onStatus: Status;
  Row: (p: { label: string; hint?: string; children: ReactNode }) => ReactNode;
  Group: (p: { title: string; note?: string; children: ReactNode }) => ReactNode;
}) {
  const [listed, setListed] = useState<Listed | null>(null);
  const [keys, setKeys] = useState(false);
  const [restoring, setRestoring] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const status = useRef(onStatus);
  status.current = onStatus;
  // The backup being made when this screen asked, so its end is told once.
  const waiting = useRef(false);

  const load = useCallback(() => {
    engine
      ?.request<"backup.listed">({ type: "backup.list" })
      .then((r) => {
        setListed(r);
        if (waiting.current && !r.making) {
          waiting.current = false;
          if (r.failed) status.current({ text: r.failed, warn: true });
          else if (r.made) status.current({ text: `Backed up: ${r.made}` });
        }
      })
      // Not the owner, or an engine without backups: the group stays hidden.
      .catch(() => setListed(null));
  }, [engine]);

  useEffect(load, [load]);
  // While one is being made, ask now and then until it's done.
  useEffect(() => {
    if (!listed?.making) return;
    const t = setTimeout(load, BACKUP_POLL_MS);
    return () => clearTimeout(t);
  }, [listed, load]);

  if (!listed) return null;
  const desktop = CLIENT_KIND === "desktop";

  const make = () => {
    waiting.current = true;
    engine
      ?.request<"backup.listed">({ type: "backup.make", keys })
      .then(setListed)
      .catch((e: unknown) => {
        waiting.current = false;
        status.current({ text: why(e), warn: true });
      });
  };
  const show = (name: string) => {
    engine?.request({ type: "backup.show", name }).catch((e: unknown) => status.current({ text: why(e), warn: true }));
  };
  const download = (name: string) => {
    setBusy(name);
    engine
      ?.readBackup(name)
      .then((blob) => {
        const url = URL.createObjectURL(blob);
        const link = document.createElement("a");
        link.href = url;
        link.download = name;
        document.body.append(link);
        link.click();
        link.remove();
        setTimeout(() => URL.revokeObjectURL(url), 60_000);
      })
      .catch((e: unknown) => status.current({ text: why(e), warn: true }))
      .finally(() => setBusy(null));
  };
  const restore = (name: string) => {
    setRestoring(null);
    setBusy(name);
    status.current({ text: "Checking the backup…" });
    engine
      ?.request({ type: "backup.restore", name }, RESTORE_TIMEOUT_MS)
      .then(() =>
        status.current({
          text: "Putting the backup back: Thrall restarts in a few seconds. What was here before is kept in a before-restore folder in the data folder.",
        }),
      )
      .catch((e: unknown) => status.current({ text: why(e), warn: true }))
      .finally(() => setBusy(null));
  };

  return (
    <Group
      title="Backup and restore"
      note="Your chats, memory, skills, people, attached files and settings, in one zip. AI keys stay in this computer's keychain and are never in a backup: add them again after restoring on a new PC."
    >
      <Row
        label="Back up now"
        hint={
          keys
            ? "With keys: MCP servers' keys, paired phones and PCs come too, for moving to a new PC. Keep that zip private"
            : "Keys are left out (safe to keep anywhere). Tick to include them, for moving to a new PC"
        }
      >
        <label className="th-set-check">
          <input type="checkbox" checked={keys} onChange={(e) => setKeys(e.target.checked)} /> Include keys
        </label>
        <button type="button" className="th-btn th-btn-primary" disabled={listed.making} onClick={make}>
          {listed.making ? "Backing up…" : "Back up now"}
        </button>
      </Row>
      <Row label="Backups folder" hint="To restore on another PC, copy a backup into this folder there">
        <span className="th-set-mono">{listed.folder}</span>
        {desktop ? (
          <button type="button" className="th-btn" onClick={() => show("")}>
            Open
          </button>
        ) : null}
      </Row>
      {listed.items.length === 0 ? (
        <Row label="No backups yet" hint="Back up now makes the first one">
          <span />
        </Row>
      ) : (
        listed.items.map((b) => (
          <Row key={b.name} label={when(b.made)} hint={`${b.name} · ${size(b.size)}${b.version ? ` · Thrall ${b.version}` : ""}`}>
            {b.keys ? (
              <span className="th-badge is-warn" title="Holds keys: keep it private">
                Keys
              </span>
            ) : null}
            {desktop ? (
              <button type="button" className="th-btn" onClick={() => show(b.name)}>
                Show
              </button>
            ) : (
              <button type="button" className="th-btn" disabled={busy !== null} onClick={() => download(b.name)}>
                {busy === b.name ? "Downloading…" : "Download"}
              </button>
            )}
            {restoring === b.name ? (
              <>
                <button type="button" className="th-btn th-btn-danger" onClick={() => restore(b.name)}>
                  Put it back
                </button>
                <button type="button" className="th-btn th-btn-quiet" onClick={() => setRestoring(null)}>
                  Cancel
                </button>
              </>
            ) : (
              <button type="button" className="th-btn" disabled={busy !== null} onClick={() => setRestoring(b.name)}>
                Restore
              </button>
            )}
          </Row>
        ))
      )}
      {restoring ? (
        <p className="th-set-note">
          Restoring replaces the chats, memory and settings here with the backup's, then Thrall restarts. What's here now is kept
          in a before-restore folder, so nothing is lost. Anything Thrall is doing stops.
        </p>
      ) : null}
    </Group>
  );
}
