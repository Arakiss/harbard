//! Regression coverage through the real CLI, with isolated stores only.

use harbard_core::Store;
use harbard_core::clock::{now_ms, rfc3339_utc};
use harbard_core::cursor::{BriefState, write_brief_state};
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);
const DAY: u64 = 86_400_000;

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!(
            "harbard-ls-regression-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        )))
    }

    fn event(&self, session: &str, ms: u64) {
        fs::create_dir_all(self.0.join("events")).unwrap();
        let ts = rfc3339_utc(ms);
        let date = ts[..10].replace('-', "");
        let event = json!({
            "v": 1, "id": ulid::Ulid::from_parts(ms, 0).to_string(), "ts": ts,
            "event": "hello", "session": session, "harness": "claude-code",
            "host": "test-host", "cwd": self.0, "repo": self.0,
            "branch": "main", "role": "main", "text": "Test session."
        });
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.0.join("events").join(format!("events-{date}.jsonl")))
            .unwrap();
        writeln!(file, "{event}").unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        let output = Command::new(env!("CARGO_BIN_EXE_harbard"))
            .env_clear()
            .args(args)
            .args(["--home", self.0.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        output
    }

    fn ls(&self, all: bool) -> Vec<Value> {
        let args = if all {
            vec!["ls", "--json", "--all"]
        } else {
            vec!["ls", "--json"]
        };
        serde_json::from_slice(&self.run(&args).stdout).unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn ls_default_only_reads_today_and_yesterday_even_with_an_old_sessions_fresh_cursor() {
    let home = Home::new();
    let now = now_ms();
    home.event("ancient", now - 96 * DAY);
    home.event("old-with-fresh-cursor", now - 3 * DAY);
    home.event("yesterday", now - DAY);
    home.event("today", now);
    write_brief_state(
        &Store::at(&home.0),
        "old-with-fresh-cursor",
        &BriefState {
            hb: now,
            ..Default::default()
        },
    )
    .unwrap();

    let recent = home.ls(false);
    let sessions: Vec<_> = recent
        .iter()
        .map(|row| row["session"].as_str().unwrap())
        .collect();
    assert_eq!(sessions, ["yesterday", "today"]);
    assert_eq!(home.ls(true).len(), 4, "--all keeps retained history");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn ls_and_brief_distinguish_a_quiet_running_process_from_recent_activity() {
    use harbard_core::{PidChecker, SystemPidChecker};

    let home = Home::new();
    let now = now_ms();
    home.event("prompt-observer", now - DAY);
    home.event("quiet", now - 23 * 60 * 60 * 1000);
    home.event("active", now);
    let signal = now - 22 * 60 * 60 * 1000;
    let store = Store::at(&home.0);
    let pid = std::process::id();
    let start = SystemPidChecker
        .start_time(pid)
        .expect("test process start marker");
    let bind = |hb, marker| {
        write_brief_state(
            &store,
            "quiet",
            &BriefState {
                hb,
                supervisor_pid: Some(pid),
                supervisor_start: Some(marker),
                ..Default::default()
            },
        )
        .unwrap();
    };
    bind(signal, start);

    let rows = home.ls(false);
    let quiet = rows.iter().find(|row| row["session"] == "quiet").unwrap();
    assert_eq!(quiet["liveness"], "live", "process remains addressable");
    assert_eq!(
        quiet["idle"], true,
        "a running PID does not prove recent activity"
    );
    assert_eq!(quiet["last_signal_ms"], signal);
    let text = String::from_utf8(home.run(&["ls"]).stdout).unwrap();
    assert!(
        text.lines()
            .any(|line| line.starts_with("idle ") && line.contains("quiet")),
        "{text}"
    );
    assert!(
        text.contains("22h ago"),
        "age follows the cursor, not just the event: {text}"
    );

    let observe = || {
        String::from_utf8(
            home.run(&[
                "brief",
                "--session",
                "observer",
                "--harness",
                "codex",
                "--cwd",
                home.0.to_str().unwrap(),
            ])
            .stdout,
        )
        .unwrap()
    };
    // Other sessions being alive asks nothing of the reader: on the way in it
    // reads who they are, in the lobby, and no digest.
    let silent = observe();
    assert!(
        silent.starts_with("harbard · lobby · nobody else in this checkout, 2 elsewhere"),
        "{silent}"
    );
    assert!(!silent.contains("live ·"), "{silent}");
    // A note does, and the digest that carries it counts live and idle apart.
    home.run(&[
        "note",
        "The staging deploy is paused until noon.",
        "--session",
        "active",
        "--harness",
        "claude-code",
        "--cwd",
        home.0.to_str().unwrap(),
    ]);
    let brief = observe();
    assert!(brief.contains("1 live · 1 idle"), "{brief}");
    assert!(brief.contains("> idle ["), "{brief}");
    let touched = String::from_utf8(
        home.run(&[
            "brief",
            "--touch",
            "--session",
            "prompt-observer",
            "--harness",
            "codex",
            "--cwd",
            home.0.to_str().unwrap(),
        ])
        .stdout,
    )
    .unwrap();
    assert!(touched.contains("1 live · 1 idle"), "{touched}");

    home.run(&[
        "note",
        "--kind",
        "handoff",
        "--to",
        "session:quiet",
        "Please review the result.",
        "--session",
        "observer",
        "--harness",
        "codex",
        "--cwd",
        home.0.to_str().unwrap(),
    ]);

    // A fresh hook signal is active even if the last event is from yesterday.
    bind(now_ms(), start);
    let rows = home.ls(false);
    let quiet = rows.iter().find(|row| row["session"] == "quiet").unwrap();
    assert_eq!(quiet["liveness"], "live");
    assert_ne!(quiet["idle"], true);

    // PID reuse cannot turn an expired signal into process-bound presence.
    bind(signal, start.wrapping_add(1));
    let rows = home.ls(false);
    let quiet = rows.iter().find(|row| row["session"] == "quiet").unwrap();
    assert_eq!(quiet["liveness"], "stale");
    assert_ne!(quiet["idle"], true);
}

/// A hello as a harness writes it, with an optional parent.
fn hello_line(home: &Home, session: &str, parent: Option<&str>, ms: u64) {
    fs::create_dir_all(home.0.join("events")).unwrap();
    let ts = rfc3339_utc(ms);
    let date = ts[..10].replace('-', "");
    let role = if parent.is_some() { "herd" } else { "main" };
    let event = json!({
        "v": 1, "id": ulid::Ulid::from_parts(ms, 0).to_string(), "ts": ts,
        "event": "hello", "session": session, "harness": "antigravity",
        "host": "test-host", "cwd": home.0, "repo": home.0,
        "branch": "main", "role": role, "parent": parent, "text": ""
    });
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(home.0.join("events").join(format!("events-{date}.jsonl")))
        .unwrap();
    writeln!(file, "{event}").unwrap();
}

#[test]
fn ls_lists_each_subagent_under_its_parent() {
    let home = Home::new();
    let now = now_ms();
    hello_line(&home, "lead-a", None, now - 5_000);
    hello_line(&home, "other-lead", None, now - 4_000);
    hello_line(&home, "helper-a1", Some("lead-a"), now - 3_000);
    hello_line(&home, "helper-a2", Some("lead-a"), now - 2_000);
    hello_line(&home, "orphan", Some("gone-lead"), now - 1_000);
    let out = home.run(&["ls"]);
    let text = String::from_utf8_lossy(&out.stdout);
    let rows: Vec<&str> = text.lines().collect();
    let at = |id: &str| rows.iter().position(|r| r.contains(id)).unwrap();
    assert!(at("lead-a") < at("helper-a1"), "{text}");
    assert_eq!(at("helper-a1") + 1, at("helper-a2"), "{text}");
    assert!(rows[at("helper-a1")].starts_with("└ "), "{text}");
    assert!(rows[at("helper-a2")].starts_with("└ "), "{text}");
    assert!(
        !rows[at("orphan")].starts_with("└ "),
        "a parent outside the list leaves the row a root: {text}"
    );
    assert!(!rows[at("other-lead")].starts_with("└ "), "{text}");
}

/// Antigravity runs its subagents in the lead's process and sends no parent
/// in the hook; the parent comes from its own conversation index.
#[test]
fn an_antigravity_subagent_takes_its_parent_from_the_conversation_index() {
    let home = Home::new();
    let user = home.0.join("user");
    let data = user.join(".gemini").join("antigravity-cli");
    fs::create_dir_all(&data).unwrap();
    let db = data.join("conversation_summaries.db");
    let made = Command::new("sqlite3")
        .arg(&db)
        .arg(
            "CREATE TABLE conversation_summaries (conversation_id text PRIMARY KEY, \
             parent_conversation_id text NOT NULL DEFAULT '', agent_name text NOT NULL DEFAULT ''); \
             INSERT INTO conversation_summaries VALUES ('lead-conv', '', ''); \
             INSERT INTO conversation_summaries VALUES ('helper-conv', 'lead-conv', 'verifier');",
        )
        .status()
        .unwrap();
    assert!(made.success());
    let hook = |conversation: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_harbard"))
            .env_clear()
            .env("HOME", &user)
            .args([
                "hello",
                "--hook",
                "antigravity",
                "--home",
                home.0.to_str().unwrap(),
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let payload = json!({
            "hookEventName": "SessionStart",
            "conversationId": conversation,
            "cwd": home.0,
        });
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.to_string().as_bytes())
            .unwrap();
        assert!(child.wait_with_output().unwrap().status.success());
    };
    hook("lead-conv");
    hook("helper-conv");
    let rows = home.ls(false);
    let row = |id: &str| rows.iter().find(|r| r["session"] == id).unwrap().clone();
    assert_eq!(row("helper-conv")["parent"], "lead-conv");
    assert_eq!(row("helper-conv")["role"], "herd");
    assert!(row("lead-conv")["parent"].is_null());
}

/// A subagent whose hello was written before Antigravity's index named its
/// parent (an older harbard, or an index not yet written) stays a root; its
/// next hook writes the parent, and it nests from then on.
#[test]
fn a_subagent_seen_before_its_parent_was_known_nests_at_its_next_hook() {
    let home = Home::new();
    let now = now_ms();
    hello_line(&home, "lead-conv", None, now - 9_000);
    hello_line(&home, "late-helper", None, now - 8_000);
    let user = home.0.join("user");
    let data = user.join(".gemini").join("antigravity-cli");
    fs::create_dir_all(&data).unwrap();
    let made = Command::new("sqlite3")
        .arg(data.join("conversation_summaries.db"))
        .arg(
            "CREATE TABLE conversation_summaries (conversation_id text PRIMARY KEY, \
             parent_conversation_id text NOT NULL DEFAULT '', agent_name text NOT NULL DEFAULT ''); \
             INSERT INTO conversation_summaries VALUES ('lead-conv', '', ''); \
             INSERT INTO conversation_summaries VALUES ('late-helper', 'lead-conv', 'verifier');",
        )
        .status()
        .unwrap();
    assert!(made.success());
    let parent_of = |rows: &[Value]| {
        rows.iter()
            .find(|r| r["session"] == "late-helper")
            .map(|r| r["parent"].clone())
            .unwrap()
    };
    assert!(
        parent_of(&home.ls(false)).is_null(),
        "a root before its next hook"
    );

    let mut child = Command::new(env!("CARGO_BIN_EXE_harbard"))
        .env_clear()
        .env("HOME", &user)
        .args(["brief", "--touch", "--hook", "antigravity"])
        .args(["--home", home.0.to_str().unwrap()])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let payload = json!({
        "hookEventName": "PreInvocation",
        "invocationNum": 0,
        "conversationId": "late-helper",
        "cwd": home.0,
    });
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes())
        .unwrap();
    assert!(child.wait_with_output().unwrap().status.success());

    assert_eq!(parent_of(&home.ls(false)), "lead-conv");
    // Once is enough: a second hook writes no second hello.
    let hellos = || {
        fs::read_dir(home.0.join("events"))
            .unwrap()
            .flatten()
            .map(|f| fs::read_to_string(f.path()).unwrap())
            .collect::<String>()
            .matches("\"session\":\"late-helper\"")
            .count()
    };
    let before = hellos();
    let again = Command::new(env!("CARGO_BIN_EXE_harbard"))
        .env_clear()
        .env("HOME", &user)
        .args([
            "brief",
            "--touch",
            "--hook",
            "antigravity",
            "--session",
            "late-helper",
        ])
        .args([
            "--home",
            home.0.to_str().unwrap(),
            "--cwd",
            home.0.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(again.status.success());
    assert_eq!(hellos(), before, "the parent is written once");
}
