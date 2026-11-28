//! The lobby through the real binary: the arrival block, the one stop held
//! for a session that never said what it works on, and the quiet note its
//! first intent sends to the rest of its checkout.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

/// A git checkout with its own store, so `repo:` addressing has a root.
struct Lab(PathBuf);

impl Lab {
    fn new() -> Self {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("harbard-lobby-it-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("work")).unwrap();
        let git = Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.join("work"))
            .status()
            .unwrap();
        assert!(git.success());
        Lab(dir)
    }

    fn work(&self) -> String {
        self.0.join("work").display().to_string()
    }

    fn cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_harbard"));
        cmd.env_clear()
            .env("HOME", &self.0)
            .env("PATH", "/usr/bin:/bin")
            .args(["--home", self.0.join(".harbard").to_str().unwrap()]);
        cmd
    }

    fn run(&self, session: &str, args: &[&str]) -> Output {
        let out = self
            .cmd()
            .args(args)
            .args([
                "--session",
                session,
                "--harness",
                "codex",
                "--cwd",
                &self.work(),
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }

    fn stdout(&self, session: &str, args: &[&str]) -> String {
        String::from_utf8(self.run(session, args).stdout).unwrap()
    }

    /// A Codex Stop, as the hook sends it.
    fn stop(&self, session: &str, continued: bool) -> String {
        let payload = serde_json::json!({
            "session_id": session,
            "turn_id": "turn-1",
            "cwd": self.work(),
            "hook_event_name": "Stop",
            "stop_hook_active": continued,
        });
        let mut child = self
            .cmd()
            .args(["stop-check", "--hook", "codex"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.to_string().as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn held(stop: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(stop.trim()).ok()?;
    (v["decision"] == "block").then(|| v["reason"].as_str().unwrap_or("").to_string())
}

#[test]
fn the_first_stop_of_a_session_that_never_said_its_work_is_held_once() {
    let lab = Lab::new();
    lab.run("me", &["hello"]);
    let reason = held(&lab.stop("me", false)).expect("the first stop is held");
    assert!(reason.contains("harbard intent \"…\""), "{reason}");
    assert!(
        held(&lab.stop("me", false)).is_none(),
        "asked once, never twice"
    );
}

#[test]
fn a_stop_that_already_follows_a_held_one_is_not_held_for_the_intent() {
    let lab = Lab::new();
    lab.run("me", &["hello"]);
    assert!(held(&lab.stop("me", true)).is_none());
}

#[test]
fn a_session_that_said_its_work_and_a_subagent_are_never_held_for_it() {
    let lab = Lab::new();
    lab.run(
        "said",
        &["hello", "--intent", "Moving the store to one log"],
    );
    assert!(held(&lab.stop("said", false)).is_none());
    lab.run("lead", &["hello", "--intent", "Leading the store move"]);
    let child = lab
        .cmd()
        .args(["hello", "--session", "helper", "--harness", "codex"])
        .args(["--cwd", &lab.work(), "--role", "herd"])
        .output()
        .unwrap();
    assert!(child.status.success());
    assert!(held(&lab.stop("helper", false)).is_none());
}

#[test]
fn a_first_intent_tells_the_checkout_once_and_quietly() {
    let lab = Lab::new();
    lab.run(
        "peer",
        &["hello", "--intent", "Reviewing the billing tests"],
    );
    lab.run("peer", &["brief", "--touch"]);
    lab.run("newcomer", &["hello"]);

    // On its way in, the newcomer reads who is here and what they do.
    let start = lab.stdout("newcomer", &["brief"]);
    assert!(
        start.contains("harbard · lobby · 1 more in this checkout"),
        "{start}"
    );
    assert!(start.contains("\"Reviewing the billing tests\""), "{start}");

    lab.run("newcomer", &["intent", "Rewriting the invoice export"]);
    lab.run(
        "newcomer",
        &["intent", "Rewriting the invoice export, part two"],
    );
    let heard = lab.stdout("peer", &["brief", "--touch"]);
    assert_eq!(
        heard.matches("started working in this checkout").count(),
        1,
        "{heard}"
    );
    assert!(heard.contains("Rewriting the invoice export"), "{heard}");
    assert!(
        !heard
            .lines()
            .any(|l| l.starts_with("> note") && l.contains("part two")),
        "only the first intent is announced: {heard}"
    );
}

#[test]
fn a_first_intent_with_nobody_else_in_the_checkout_sends_nothing() {
    let lab = Lab::new();
    lab.run("alone", &["hello"]);
    let out = lab.run("alone", &["intent", "Working alone"]);
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("hear it once"),
        "nobody to tell"
    );
    let notes = lab.stdout("alone", &["search", "started working"]);
    assert!(
        !notes.contains("started working in this checkout"),
        "{notes}"
    );
}

fn ping(lab: &Lab, target: &str) -> serde_json::Value {
    let out = lab.run("asker", &["ping", target, "--json"]);
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn ping_tells_a_session_that_cannot_be_woken_from_one_a_warning_wakes() {
    let lab = Lab::new();
    lab.run("asker", &["hello", "--intent", "Asking around"]);
    lab.run("sleeper-0001", &["hello", "--intent", "Waiting on CI"]);
    lab.run("sleeper-0001", &["brief", "--touch"]);
    // Mid-turn: a warning lands in this turn or at its end.
    assert_eq!(ping(&lab, "sleeper-0001")["reach"], "working");

    lab.stop("sleeper-0001", true);
    let asleep = ping(&lab, "sleeper");
    assert_eq!(
        asleep["session"], "sleeper-0001",
        "a unique prefix resolves"
    );
    assert_eq!(asleep["reach"], "asleep");
    assert_eq!(asleep["hears_warnings"], false);
    assert_eq!(asleep["intent"], "Waiting on CI");

    // The writer learns it when it sends something that should interrupt.
    let warned = lab.run(
        "asker",
        &[
            "note",
            "--kind",
            "warning",
            "--to",
            "session:sleeper-0001",
            "The deploy is paused.",
        ],
    );
    let told = String::from_utf8_lossy(&warned.stderr);
    assert!(told.contains("nothing that can wake it"), "{told}");

    // A watcher that runs (this test's own process) makes it wakeable.
    let watch = lab
        .0
        .join(".harbard")
        .join("cursors")
        .join("sleeper-0001.watch");
    std::fs::write(&watch, format!("{}:1", std::process::id())).unwrap();
    let wakeable = ping(&lab, "sleeper-0001");
    assert_eq!(wakeable["reach"], "wakeable");
    assert_eq!(wakeable["hears_warnings"], true);
    let warned = lab.run(
        "asker",
        &[
            "note",
            "--kind",
            "warning",
            "--to",
            "session:sleeper-0001",
            "Still paused.",
        ],
    );
    assert!(!String::from_utf8_lossy(&warned.stderr).contains("nothing that can wake it"));
}

#[test]
fn ping_names_what_a_session_waits_on() {
    let lab = Lab::new();
    lab.run("waiter", &["hello", "--intent", "Shipping the export"]);
    lab.run("builder", &["hello", "--intent", "Fixing the build"]);
    lab.run(
        "waiter",
        &[
            "dependency",
            "open",
            "--to",
            "session:builder",
            "--condition",
            "the build is green on main",
            "--resume",
            "ship the export",
        ],
    );
    let waiter = ping(&lab, "waiter");
    assert_eq!(waiter["waits_on"][0]["session"], "builder");
    assert_eq!(
        waiter["waits_on"][0]["condition"],
        "the build is green on main"
    );
    let builder = ping(&lab, "builder");
    assert_eq!(builder["waited_on_by"][0]["session"], "waiter");
    let text = lab.stdout("asker", &["ping", "waiter"]);
    assert!(text.contains("waits on "), "{text}");
}

/// The room on demand: the block a session reads at its start, at any time,
/// and the same facts as data.
#[test]
fn harbard_lobby_lists_who_else_is_in_the_checkout() {
    let lab = Lab::new();
    lab.run("me", &["hello", "--intent", "Looking around"]);
    let alone = lab.stdout("me", &["lobby"]);
    assert!(alone.contains("no other session is on the bus"), "{alone}");

    lab.run(
        "peer",
        &["hello", "--intent", "Reviewing the billing tests"],
    );
    let text = lab.stdout("me", &["lobby"]);
    assert!(
        text.starts_with("harbard · lobby · 1 more in this checkout"),
        "{text}"
    );
    assert!(text.contains("\"Reviewing the billing tests\""), "{text}");
    assert!(!text.contains("harbard intent"), "it said its work: {text}");

    let rows: serde_json::Value =
        serde_json::from_str(&lab.stdout("me", &["lobby", "--json"])).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1, "{rows}");
    assert_eq!(rows[0]["session"], "peer");
    assert_eq!(rows[0]["here"], true);
    assert_eq!(rows[0]["intent"], "Reviewing the billing tests");
    assert_eq!(rows[0]["reach"], "working");
}
