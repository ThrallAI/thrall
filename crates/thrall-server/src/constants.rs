//! Named constants for `thrall-server`. Every limit, timeout and repeated string lives here.

use std::time::Duration;

/// The engine listens on this address only: nothing outside the computer can reach it.
pub const LOCAL_HOST: &str = "127.0.0.1";

/// Port the engine listens on unless told otherwise.
pub const DEFAULT_PORT: u16 = 7417;

/// Origins of the desktop app's window (Tauri on Windows, and on other systems), which may
/// connect besides the engine's own web app.
pub const DESKTOP_ORIGINS: &[&str] = &["http://tauri.localhost", "tauri://localhost"];

/// What this engine can do, sent in `welcome`.
pub const CAPABILITIES: &[&str] = &[
    "streaming",
    "diffs",
    "plan_mode",
    "tasks",
    "commands",
    "status",
];

/// Health check path.
pub const HEALTH_PATH: &str = "/v1/health";

/// Stored events read per page when replaying a session.
pub const REPLAY_PAGE: u32 = 500;

/// Sessions listed when a client doesn't say how many.
pub const DEFAULT_SESSION_LIST: u32 = 50;

/// Random bytes in a new access token.
pub const TOKEN_BYTES: usize = 32;

/// How often the engine checks whether a connection has gone quiet.
pub const SILENCE_CHECK: Duration = Duration::from_secs(5);

/// Upload path (protocol §2).
pub const FILES_PATH: &str = "/v1/files";

/// Where a client fetches a file attached to a message (`GET`, same token as uploads).
pub const FILE_PATH: &str = "/v1/files/{id}";

/// Largest file someone can attach, in bytes (25 MiB).
pub const MAX_UPLOAD_BYTES: usize = 25 * 1024 * 1024;

/// Header carrying an upload's file name (URL-encoded).
pub const FILE_NAME_HEADER: &str = "x-file-name";

/// Longest file name kept for an upload.
pub const FILE_NAME_MAX_CHARS: usize = 120;

/// Name for an upload that arrives without a usable one.
pub const FALLBACK_FILE_NAME: &str = "file";

/// The web app's page.
pub const INDEX_FILE: &str = "index.html";

/// Where the web app's built files live (their names carry content hashes).
pub const ASSETS_PREFIX: &str = "assets/";

/// The arguments hint autocomplete shows for a skill's `/name`.
pub const SKILL_ARGS_HINT: &str = "[what to do]";

/// Noise pattern for pairing a phone: the phone knows the engine's key (from the QR) and proves
/// it holds the one-time secret in its first message, so a wrong secret fails right there.
pub const NOISE_PAIR: &str = "Noise_IKpsk1_25519_ChaChaPoly_BLAKE2s";

/// Noise pattern for a paired phone connecting: both sides know each other's key.
pub const NOISE_CONNECT: &str = "Noise_IK_25519_ChaChaPoly_BLAKE2s";

/// Bound into every handshake, so a handshake made for anything else can't be replayed here.
pub const NOISE_PROLOGUE: &[u8] = b"thrall-remote-v1";

/// First byte of a phone's first message: pairing with a code.
pub const LINK_PAIR: u8 = 1;

/// First byte of a phone's first message: a paired phone connecting.
pub const LINK_CONNECT: u8 = 2;

/// First byte of a PC's first message: asking to join as someone's companion (PC listener only).
pub const LINK_ASK: u8 = 3;

/// Noise pattern for a PC asking to join: neither side knows the other's key yet, so the owner
/// compares (or types) the code both screens show instead.
pub const NOISE_ASK: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

/// How long a PC's request waits for the owner.
pub const ASK_LIFETIME: Duration = Duration::from_secs(10 * 60);

/// Requests waiting at once (a new one beyond this is turned away).
pub const ASK_MAX_OPEN: usize = 5;

/// The code both screens show is this many digits, from the handshake.
pub const ASK_CODE_MODULUS: u32 = 1_000_000;

/// The PCs blocked from asking, in the data folder.
pub const BLOCKED_PCS_FILE: &str = "blocked-pcs.json";

/// Name for a PC that didn't give one.
pub const PC_FALLBACK_NAME: &str = "PC";

/// What companions call this computer when it has no name.
pub const MASTER_FALLBACK_NAME: &str = "Thrall";

/// The PC listener listens on every network this computer is on (home or office, the tailnet).
pub const ANY_HOST: &str = "0.0.0.0";

/// A companion PC's joined Thrall and its own key pair, in its data folder.
pub use thrall_core::constants::COMPANION_FILE;

/// How often a companion PC's runner shows it's still there.
pub const COMPANION_PING: Duration = Duration::from_secs(20);

/// What the owner can see of someone's chats (`PersonRules::oversight`): titles and when.
pub const OVERSIGHT_SUMMARY: &str = "summary";
/// That, and the chats where something wasn't allowed.
pub const OVERSIGHT_FLAGGED: &str = "flagged";
/// Every chat.
pub const OVERSIGHT_FULL: &str = "full";
/// All three.
pub const OVERSIGHT_LEVELS: &[&str] = &[OVERSIGHT_SUMMARY, OVERSIGHT_FLAGGED, OVERSIGHT_FULL];

/// Most of someone's chats listed for the owner.
pub const OVERSIGHT_LIST_MAX: u32 = 200;

/// Events read per page when the owner reads a chat.
pub const OVERSIGHT_EVENTS_PAGE: u32 = 500;

/// The most events of one chat the owner is sent.
pub const OVERSIGHT_EVENTS_MAX: usize = 5000;

/// The audit log's name for the owner reading someone's chat.
pub const OVERSIGHT_GATE: &str = "oversight";

/// A chat with no title yet, as the owner sees it.
pub const UNTITLED_CHAT: &str = "New chat";

/// A child account's age bands (`PersonRules::child`).
pub const CHILD_BANDS: &[&str] = &["under_13", "13_15", "16_17"];

/// How long a companion window's one-time sign-in code works.
pub const BRIDGE_CODE_LIFETIME: Duration = Duration::from_secs(5 * 60);

/// How long a finished call's last output lines get to go out before its answer.
pub const OUTPUT_FLUSH: Duration = Duration::from_secs(1);

/// What a companion broadcasts to find Thrall on the network; anything else gets no answer.
pub const DISCOVER_HELLO: &[u8] = b"thrall-find-v1";

/// Bytes in a pairing code's id (sent in the clear, to pick the code).
pub const PAIR_ID_BYTES: usize = 16;

/// Bytes in a pairing secret (Noise pre-shared key size).
pub const PAIR_SECRET_BYTES: usize = 32;

/// How long a pairing code works.
pub const PAIR_LIFETIME: Duration = Duration::from_secs(5 * 60);

/// Wrong tries before a pairing code stops working.
pub const PAIR_MAX_TRIES: u32 = 5;

/// Pairing codes open at once (older ones are dropped).
pub const PAIR_MAX_OPEN: usize = 3;

/// Largest Noise message (the Noise limit).
pub const NOISE_MAX_MESSAGE: usize = 65_535;

/// Bytes Noise adds to each message (the authentication tag).
pub const NOISE_TAG: usize = 16;

/// Most plain bytes in one encrypted piece: the Noise limit less the tag and the piece marker.
pub const LINK_PIECE: usize = NOISE_MAX_MESSAGE - NOISE_TAG - 1;

/// Piece marker: more pieces of this frame follow.
pub const PIECE_MORE: u8 = 1;

/// Piece marker: this piece ends the frame.
pub const PIECE_LAST: u8 = 0;

/// Failed phone handshakes (of any kind) allowed per window before pairing pauses.
pub const LINK_MAX_FAILS: usize = 20;

/// The window failed handshakes are counted over, and how long pairing then stays paused.
pub const LINK_FAIL_WINDOW: Duration = Duration::from_secs(60);

/// Longest phone name kept.
pub const PHONE_NAME_MAX_CHARS: usize = 60;

/// Name for a phone that didn't give one.
pub const PHONE_FALLBACK_NAME: &str = "Phone";

/// The paired phones, in the data folder.
pub const PHONES_FILE: &str = "phones.json";

/// The engine's long-term phone-link key pair, in the data folder (private then public, hex).
pub const REMOTE_KEY_FILE: &str = "remote-key";

/// How often the engine checks whether the phone listener should be running.
pub const REMOTE_CHECK: Duration = Duration::from_secs(2);

/// Most entries one `folder.list` returns (the rest are left out, and the reply says so).
pub const FOLDER_LIST_MAX: usize = 500;

/// Largest file a step wrote that `step.file.read` sends to a phone or browser (1 GiB).
pub const STEP_FILE_MAX_BYTES: u64 = 1024 * 1024 * 1024;

/// `step.file.open` asks not yet passed to a desktop app (a burst of clicks; older ones drop).
pub const OPEN_ASKED_QUEUE: usize = 16;

/// Why a file a step wrote can't be opened from where the person is.
pub const OPEN_NEEDS_DESKTOP: &str =
    "Files open in Thrall's desktop app on the computer Thrall runs on, and it isn't running.";

/// Why a file a step wrote isn't there to open or fetch.
pub const STEP_FILE_GONE: &str = "That file isn't there any more (moved, renamed or deleted).";

/// Why a file a step wrote is too big to fetch.
pub const STEP_FILE_TOO_BIG: &str =
    "That file is too big to send here: open it on the computer Thrall runs on.";

/// How many folders down `folder.read` looks for a file named without its folder.
pub const FIND_DEPTH: usize = 4;

/// Most entries that search looks at before giving up.
pub const FIND_SCAN: usize = 5_000;

/// Folders that search skips (build output and dependencies, never what Thrall wrote).
pub const FIND_SKIP: &[&str] = &[
    "node_modules",
    "target",
    "__pycache__",
    "venv",
    "dist",
    "build",
];

/// Most recent folders `folder.places` offers.
pub const PLACES_MAX: usize = 8;

/// How many recent sessions `folder.places` looks through for their folders.
pub const PLACES_SCAN: u32 = 200;

/// Longest name `folder.create` accepts.
pub const FOLDER_NAME_MAX_CHARS: usize = 100;

/// Characters Windows doesn't allow in a folder name (besides control characters).
pub const FOLDER_NAME_BAD_CHARS: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// Names Windows keeps for devices: not usable as a folder, with or without an extension.
pub const RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// The phone app offered as an update, in the data folder: the APK and a description of it.
pub const PHONE_APP_DIR: &str = "phone-app";

/// That description (`version_code`, `version_name`, `file`, `sha256`, `notes`), written by
/// `scripts/release-android.ps1`.
pub const PHONE_APP_RELEASE_FILE: &str = "release.json";

/// What `file.part` calls the phone app.
pub const PHONE_APP_FILE_ID: &str = "app";

/// A backup's file name starts with this (then the date and time).
pub const BACKUP_PREFIX: &str = "thrall-backup-";

/// A backup's file name ends with this.
pub const BACKUP_EXT: &str = ".zip";

/// How a backup's date and time are written in its name (local time).
pub const BACKUP_STAMP: &str = "%Y-%m-%d-%H%M";

/// Inside a backup: what made it (format, version, when, whether it holds keys).
pub const BACKUP_MANIFEST: &str = "thrall-backup.json";

/// The backup format this Thrall writes and reads.
pub const BACKUP_FORMAT: u32 = 1;

/// While a backup is made: the database copy, in the data folder (removed after).
pub const BACKUP_DB_TEMP: &str = "backup-db.tmp";

/// While a backup is made: the zip being written, beside where it goes (renamed when done).
pub const BACKUP_PART_EXT: &str = ".part";

/// What's in the data folder but never goes in a backup: logs, the browser's own profile,
/// previews, test runs, the phone app, local AI models, the database's live files (a consistent
/// copy goes in instead), backups and restores themselves, and older hand-made copies.
pub const BACKUP_SKIP: &[&str] = &[
    "logs",
    "browser-profile",
    "previews",
    "bench",
    "phone-app",
    "models",
    "backups",
    "engine.json",
    "thrall.db",
    "thrall.db-wal",
    "thrall.db-shm",
    "thrall.db-journal",
    BACKUP_DB_TEMP,
    RESTORE_PENDING_DIR,
];

/// Names starting with these are never backed up (old restores and hand-made copies).
pub const BACKUP_SKIP_PREFIXES: &[&str] = &[BEFORE_RESTORE_PREFIX, "backup-before-"];

/// Names containing this are never backed up (`config.toml.bak-before-…`).
pub const BACKUP_SKIP_CONTAINS: &str = ".bak";

/// Files that hold keys: in a backup only when the person asks for keys (moving to a new PC).
pub const BACKUP_KEY_FILES: &[&str] = &["access-token", "remote-key", "phones.json"];

/// A backup being put back is unpacked here, in the data folder, and swapped in at the next start.
pub const RESTORE_PENDING_DIR: &str = "restore-pending";

/// Written last when a backup is fully unpacked: without it, a half-unpacked one is thrown away.
pub const RESTORE_READY_FILE: &str = ".ready";

/// What was there before a restore is kept in `before-restore-<date and time>` in the data folder.
pub const BEFORE_RESTORE_PREFIX: &str = "before-restore-";

/// How that folder's date and time are written.
pub const BEFORE_RESTORE_STAMP: &str = "%Y-%m-%d-%H%M%S";

/// Most bytes a backup may unpack to (a zip that claims more is refused: 64 GiB).
pub const RESTORE_MAX_BYTES: u64 = 64 * 1024 * 1024 * 1024;

/// Most files a backup may hold.
pub const RESTORE_MAX_FILES: usize = 200_000;

/// After answering `backup.restore`, the engine waits this long (so the answer gets out) and stops.
pub const RESTORE_STOP_DELAY: Duration = Duration::from_millis(800);

/// At start, how long a restore waits for the old engine to let go of its files.
pub const RESTORE_WAIT: Duration = Duration::from_secs(20);

/// How often it tries again in that time.
pub const RESTORE_RETRY: Duration = Duration::from_millis(250);

/// Why a backup can't be put back: it isn't one.
pub const NOT_A_BACKUP: &str = "That isn't a Thrall backup (it has no backup description or no \
     chats database).";

/// The scheme of the pairing link a QR holds.
pub const PAIR_LINK_PREFIX: &str = "thrall://pair?";

/// Where a browser trades a one-time sign-in code for its own device token (`POST`).
pub const SIGNIN_PATH: &str = "/v1/signin";

/// Random bytes in a sign-in code (hex in the link).
pub const SIGNIN_CODE_BYTES: usize = 16;

/// How long a sign-in link works.
pub const SIGNIN_CODE_LIFETIME: Duration = Duration::from_secs(30 * 60);

/// Sign-in links waiting to be used at once (the oldest goes first).
pub const SIGNIN_MAX_OPEN: usize = 20;

/// Longest name kept for a signed-in browser.
pub const DEVICE_NAME_MAX_CHARS: usize = 60;

/// Name for a browser that signs in without giving one.
pub const FALLBACK_DEVICE_NAME: &str = "A browser";

/// Longest model id a person's terms accept.
pub const MODEL_ID_MAX_CHARS: usize = 120;

/// Highest monthly spending limit a person can be given, in US dollars.
pub const MONTHLY_LIMIT_MAX_USD: f64 = 100_000.0;

/// Millionths of a dollar in a dollar (limits are stored as whole millionths).
pub const MICROS_PER_DOLLAR: f64 = 1_000_000.0;

/// The program that opens a folder in the file manager on this system.
pub const FILE_MANAGER: &str = if cfg!(windows) {
    "explorer"
} else if cfg!(target_os = "macos") {
    "open"
} else {
    "xdg-open"
};

/// Chat export (export.rs): the words in an exported chat document.
pub const EXPORT_UNTITLED: &str = "Untitled chat";
pub const EXPORT_MADE: &str = "Exported from Thrall";
pub const EXPORT_PERSON: &str = "You";
pub const EXPORT_THRALL: &str = "Thrall";
pub const EXPORT_ATTACHED: &str = "Attached:";
pub const EXPORT_PLAN: &str = "Plan";
pub const EXPORT_PLAN_APPROVED: &str = "Approved.";
pub const EXPORT_PLAN_TURNED_DOWN: &str = "Turned down.";
pub const EXPORT_STEP_UNFINISHED: &str = "didn't finish";
pub const EXPORT_NOTICE: &str = "Note:";
pub const EXPORT_ERROR: &str = "Error:";
/// An exported chat's file: `<title> <date>.md`, the title cut to this many characters.
pub const EXPORT_FILE_EXT: &str = "md";
pub const EXPORT_NAME_MAX_CHARS: usize = 80;
/// The date in an exported chat's file name, and the times inside it (local time).
pub const EXPORT_DATE_FORMAT: &str = "%Y-%m-%d";
pub const EXPORT_TIME_FORMAT: &str = "%-d %b %Y, %H:%M";
/// Most `<name> (n)` tries for a file name not taken yet.
pub const EXPORT_MAX_TRIES: u32 = 100;
