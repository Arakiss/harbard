//! The lobby: who else is working, told to a session on its way in.
//!
//! Every piece already existed (`hello`, `intent`, `#lobby`, the watcher) and
//! none of them was used: on 2026-11-28, 20 of 1,390 sessions had ever said
//! what they worked on and `#lobby` had never held a message. Each piece
//! depended on an agent remembering it. This module makes the arrival do the
//! work instead:
//!
//! - [`arrival`]: at SessionStart the newcomer reads who else is in this
//!   checkout, what each one is doing and whether it can be woken, and how
//!   many sessions work elsewhere.
//! - [`intent_hold`]: the first stop of a session that never said what it
//!   works on is held once, with the one line it has to write.
//! - [`announcement`]: the first intent reaches the live sessions of the same
//!   checkout as one quiet note, so a peer learns of a newcomer before both
//!   touch the same files.
//! - [`reach`]: whether a session is working, waiting with a watcher that a
//!   warning wakes, or waiting with nothing that can wake it.
//!
//! Subagents take no part: their lead speaks for them, and a lobby block per
//! helper would be fifteen copies of the same room.

use crate::context::Context;
use harbard_core::PidChecker;
use harbard_core::query::{Liveness, SessionView};
use harbard_core::{Event, EventKind, Role, Store, clock};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Most sessions of this checkout the arrival block lists by name.
const MAX_ROWS: usize = 6;
/// Most other checkouts the arrival block names in its "elsewhere" line.
const MAX_ELSEWHERE: usize = 4;
/// An intent longer than this is cut in the lobby; `ls` keeps it whole.
const MAX_INTENT_CHARS: usize = 90;

/// Where a session stands for someone who wants its attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// A turn is open: a warning lands mid-turn or at its end.
    Working,
    /// The turn ended and a watcher is armed: a warning wakes it in seconds.
    Wakeable,
    /// The turn ended and nothing watches: it reads the bus at its next
    /// prompt, which only a person can give it.
    Asleep,
    /// No recent signal and no process vouching for it.
    Stale,
    /// It said bye.
    Ended,
}

impl Reach {
    /// The words `ls`, the lobby and `ping` use.
    pub fn label(self) -> &'static str {
        match self {
            Reach::Working => "working",
            Reach::Wakeable => "waiting, a warning wakes it",
            Reach::Asleep => "waiting, cannot be woken until its next prompt",
            Reach::Stale => "stale",
            Reach::Ended => "ended",
        }
    }

    /// One word for `ls` and JSON: `working`, `wakeable`, `asleep`, `stale`,
    /// `ended`.
    pub fn key(self) -> &'static str {
        match self {
            Reach::Working => "working",
            Reach::Wakeable => "wakeable",
            Reach::Asleep => "asleep",
            Reach::Stale => "stale",
            Reach::Ended => "ended",
        }
    }

    /// Whether a warning, an ask or a handoff reaches it without a person.
    pub fn hears_warnings(self) -> bool {
        matches!(self, Reach::Working | Reach::Wakeable)
    }
}

/// Where `view` stands, from its cursors: the last prompt, the last stop and
/// the watcher that owns it, whose token starts with its PID.
pub fn reach(store: &Store, view: &SessionView) -> Reach {
    reach_with(store, view, &harbard_core::SystemPidChecker)
}

pub(crate) fn reach_with(store: &Store, view: &SessionView, pids: &dyn PidChecker) -> Reach {
    match view.liveness {
        Liveness::Ended => return Reach::Ended,
        Liveness::Stale => return Reach::Stale,
        Liveness::Live => {}
    }
    let prompt = harbard_core::cursor::read_brief_state(store, &view.session).hb;
    let stopped = harbard_core::cursor::read_turn_end(store, &view.session);
    // A stop older than the last prompt belongs to the previous turn. No stop
    // at all is a session that has not finished its first turn yet.
    if stopped == 0 || stopped < prompt {
        return Reach::Working;
    }
    if watcher_alive(store, &view.session, pids) {
        Reach::Wakeable
    } else {
        Reach::Asleep
    }
}

/// The watcher's token is `<pid>:<armed ms>`; the process must still run.
fn watcher_alive(store: &Store, session: &str, pids: &dyn PidChecker) -> bool {
    harbard_core::cursor::read_watch_owner(store, session)
        .and_then(|token| token.split(':').next()?.parse::<u32>().ok())
        .is_some_and(|pid| pids.is_alive(pid))
}

/// When each session last said what it works on, from the log.
pub fn intent_times(events: &[Event]) -> HashMap<&str, u64> {
    let mut out = HashMap::new();
    for event in events {
        if said_intent(event) {
            out.insert(event.session.as_str(), harbard_core::query::event_ms(event));
        }
    }
    out
}

fn said_intent(event: &Event) -> bool {
    matches!(event.event, EventKind::Intent | EventKind::Hello) && !event.text.trim().is_empty()
}

/// Whether `session` ever said what it works on.
pub fn has_intent(events: &[Event], session: &str) -> bool {
    events
        .iter()
        .any(|e| e.session == session && said_intent(e))
}

/// The repository a session belongs to: sibling worktrees share it.
fn repository(view: &SessionView) -> Option<&str> {
    view.repo_key.as_deref().or(view.repo.as_deref())
}

fn my_repository(ctx: &Context) -> Option<&str> {
    ctx.repo_key.as_deref().or(ctx.repo.as_deref())
}

/// Live top-level sessions other than `me`: the people in the room. A child
/// whose parent is live is its parent's business and counts under it.
fn others<'a>(views: &'a [SessionView], me: &str) -> Vec<&'a SessionView> {
    let live: HashSet<&str> = views
        .iter()
        .filter(|v| v.liveness == Liveness::Live)
        .map(|v| v.session.as_str())
        .collect();
    views
        .iter()
        .filter(|v| v.liveness == Liveness::Live && v.session != me)
        .filter(|v| {
            v.parent
                .as_deref()
                .is_none_or(|parent| !live.contains(parent))
        })
        .collect()
}

/// Live direct children of each session.
pub(crate) fn live_children(views: &[SessionView]) -> HashMap<&str, usize> {
    let mut out = HashMap::new();
    for v in views {
        if v.liveness == Liveness::Live
            && let Some(parent) = v.parent.as_deref()
        {
            *out.entry(parent).or_insert(0) += 1;
        }
    }
    out
}

fn short_intent(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() <= MAX_INTENT_CHARS {
        return line.to_string();
    }
    let cut: String = line.chars().take(MAX_INTENT_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

fn checkout_name(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
}

/// One row of the arrival block.
fn row(
    store: &Store,
    view: &SessionView,
    aliases: &harbard_core::alias::Aliases,
    said: &HashMap<&str, u64>,
    children: &HashMap<&str, usize>,
    deps: &[harbard_core::dependency::DependencyView],
    now: u64,
) -> String {
    let (name, _) = harbard_core::fleet::display_name(aliases, &view.session);
    let mut parts = vec![view.harness.clone()];
    if let Some(branch) = view.branch.as_deref() {
        parts.push(branch.to_string());
    }
    match view.intent.as_deref().filter(|t| !t.trim().is_empty()) {
        Some(intent) => {
            let age = said
                .get(view.session.as_str())
                .map(|ms| format!(" (said {})", clock::relative(now, *ms)))
                .unwrap_or_default();
            parts.push(format!("\"{}\"{age}", short_intent(intent)));
        }
        None => parts.push("has not said what it works on".to_string()),
    }
    parts.push(reach(store, view).label().to_string());
    let (waits_on, _) = waits(deps, &view.session);
    if let Some(first) = waits_on.first() {
        let (peer, _) = harbard_core::fleet::display_name(aliases, &first.responder_session);
        let more = match waits_on.len() {
            1 => String::new(),
            n => format!(" and {} more", n - 1),
        };
        parts.push(format!("waits on {peer}{more}"));
    }
    match children.get(view.session.as_str()).copied().unwrap_or(0) {
        0 => {}
        1 => parts.push("1 subagent".to_string()),
        n => parts.push(format!("{n} subagents")),
    }
    format!("  {name} · {}", parts.join(" · "))
}

/// The arrival block for a session starting now, or `None` for a subagent.
pub fn arrival(
    store: &Store,
    events: &[Event],
    views: &[SessionView],
    ctx: &Context,
    now: u64,
) -> Option<String> {
    if ctx.role != Role::Main || ctx.parent.is_some() {
        return None;
    }
    room(store, events, views, ctx, now)
}

/// `harbard lobby`: the same block, asked for. It answers alone on the bus
/// too, and for a subagent, which reads the room its lead is in.
pub fn on_demand(
    store: &Store,
    events: &[Event],
    views: &[SessionView],
    ctx: &Context,
    now: u64,
) -> String {
    room(store, events, views, ctx, now)
        .unwrap_or_else(|| "harbard · lobby · no other session is on the bus".to_string())
}

/// The lobby as data: every other live top-level session, this checkout's
/// first, with the facts each row of the block shows.
pub fn on_demand_json(
    store: &Store,
    events: &[Event],
    views: &[SessionView],
    ctx: &Context,
) -> serde_json::Value {
    let aliases = harbard_core::alias::read(store);
    let said = intent_times(events);
    let children = live_children(views);
    let deps = crate::dependency::cached_views(store).unwrap_or_default();
    let mine = my_repository(ctx);
    let mut rows: Vec<(bool, serde_json::Value)> = others(views, &ctx.session)
        .into_iter()
        .map(|v| {
            let here = mine.is_some() && repository(v) == mine;
            let (waits_on, _) = waits(&deps, &v.session);
            let row = serde_json::json!({
                "session": v.session,
                "name": harbard_core::fleet::display_name(&aliases, &v.session).0,
                "harness": v.harness,
                "repo": repository(v),
                "branch": v.branch,
                "here": here,
                "intent": v.intent.as_deref().filter(|t| !t.trim().is_empty()),
                "intent_ms": said.get(v.session.as_str()),
                "reach": reach(store, v).key(),
                "waits_on": waits_on.iter().map(|d| d.responder_session.clone()).collect::<Vec<_>>(),
                "subagents": children.get(v.session.as_str()).copied().unwrap_or(0),
            });
            (here, row)
        })
        .collect();
    rows.sort_by_key(|(here, _)| !*here);
    serde_json::Value::Array(rows.into_iter().map(|(_, row)| row).collect())
}

fn room(
    store: &Store,
    events: &[Event],
    views: &[SessionView],
    ctx: &Context,
    now: u64,
) -> Option<String> {
    let aliases = harbard_core::alias::read(store);
    let said = intent_times(events);
    let children = live_children(views);
    let deps = crate::dependency::cached_views(store).unwrap_or_default();
    let mine = my_repository(ctx);
    let (here, elsewhere): (Vec<&SessionView>, Vec<&SessionView>) = others(views, &ctx.session)
        .into_iter()
        .partition(|v| mine.is_some() && repository(v) == mine);

    // Alone on the bus there is nobody to introduce; the first stop still
    // asks for the intent, so whoever arrives next can read it.
    if here.is_empty() && elsewhere.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    let header = match (here.len(), elsewhere.len()) {
        (0, m) => format!("harbard · lobby · nobody else in this checkout, {m} elsewhere"),
        (n, m) => format!("harbard · lobby · {n} more in this checkout, {m} elsewhere"),
    };
    lines.push(header);
    for view in here.iter().take(MAX_ROWS) {
        lines.push(row(store, view, &aliases, &said, &children, &deps, now));
    }
    if here.len() > MAX_ROWS {
        lines.push(format!(
            "  and {} more: harbard ls --repo .",
            here.len() - MAX_ROWS
        ));
    }
    if !elsewhere.is_empty() {
        let mut by_checkout: BTreeMap<&str, usize> = BTreeMap::new();
        for v in &elsewhere {
            let place = checkout_name(repository(v).unwrap_or(&v.cwd));
            *by_checkout.entry(place).or_insert(0) += 1;
        }
        let mut counts: Vec<(&str, usize)> = by_checkout.into_iter().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let named: Vec<String> = counts
            .iter()
            .take(MAX_ELSEWHERE)
            .map(|(place, n)| format!("{place} {n}"))
            .collect();
        let rest = counts.len().saturating_sub(MAX_ELSEWHERE);
        let tail = if rest > 0 {
            format!(", {rest} more checkouts")
        } else {
            String::new()
        };
        lines.push(format!("  elsewhere: {}{tail}", named.join(", ")));
    }
    if ctx.role == Role::Main && ctx.parent.is_none() && !has_intent(events, &ctx.session) {
        lines.push(
            "Say what you are working on before your first stop: harbard intent \"…\". \
             The sessions in this checkout hear it once, quietly."
                .to_string(),
        );
    }
    Some(lines.join("\n"))
}

/// The reason `stop-check` holds a stop for, once per session, or `None`.
///
/// Only a main session that never said what it works on, and only on a turn
/// someone can continue: a one-shot `claude -p`, `codex exec` or `agy -p` run
/// would pay a second turn for a line nobody reads.
pub fn intent_hold(events: &[Event], ctx: &Context, already_held: bool) -> Option<String> {
    if already_held
        || ctx.role != Role::Main
        || ctx.parent.is_some()
        || recorded_as_subagent(events, &ctx.session)
        || has_intent(events, &ctx.session)
        || crate::context::one_shot_turn(&ctx.harness)
    {
        return None;
    }
    Some(
        "harbard: before you stop, say in one line what you are working on: \
         harbard intent \"…\". Other sessions read it in the lobby, and the ones in \
         this checkout hear it once. Asked once per session; change it when the work changes."
            .to_string(),
    )
}

/// A Stop hook does not always say a session is a subagent; its hello does.
fn recorded_as_subagent(events: &[Event], session: &str) -> bool {
    events
        .iter()
        .any(|e| e.session == session && (e.role != Role::Main || e.parent.is_some()))
}

/// The quiet note a session's first intent sends to its checkout, when
/// someone else is there to read it. `None` when it is not the first intent,
/// when it is a subagent, or when the checkout has no other live session.
pub fn announcement(
    events_before: &[Event],
    views: &[SessionView],
    ctx: &Context,
    intent: &str,
    aliases: &harbard_core::alias::Aliases,
) -> Option<(harbard_core::Recipient, String)> {
    if ctx.role != Role::Main || ctx.parent.is_some() || intent.trim().is_empty() {
        return None;
    }
    if has_intent(events_before, &ctx.session) || recorded_as_subagent(events_before, &ctx.session)
    {
        return None;
    }
    let mine = my_repository(ctx)?;
    let peers = others(views, &ctx.session)
        .into_iter()
        .filter(|v| repository(v) == Some(mine))
        .count();
    if peers == 0 {
        return None;
    }
    let repo = ctx.repo.as_deref()?;
    let to = crate::context::parse_recipient(&format!("repo:{repo}")).ok()?;
    let (name, _) = harbard_core::fleet::display_name(aliases, &ctx.session);
    let branch = ctx
        .branch
        .as_deref()
        .map(|b| format!(" on {b}"))
        .unwrap_or_default();
    let text = format!(
        "{name} ({}) started working in this checkout{branch}: {}",
        ctx.harness,
        short_intent(intent)
    );
    Some((to, text))
}

/// What `ping` prints, and the same facts as JSON.
pub struct PingReport {
    pub text: String,
    pub json: serde_json::Value,
}

/// When the watcher that owns `session` was armed, from its token.
fn watcher_armed_ms(store: &Store, session: &str) -> Option<u64> {
    harbard_core::cursor::read_watch_owner(store, session)?
        .split(':')
        .nth(1)?
        .parse()
        .ok()
}

/// Pending, unconsumed dependencies `session` opened (it waits on someone)
/// and the ones opened on it (someone waits on it).
pub(crate) fn waits<'a>(
    deps: &'a [harbard_core::dependency::DependencyView],
    session: &str,
) -> (
    Vec<&'a harbard_core::dependency::DependencyView>,
    Vec<&'a harbard_core::dependency::DependencyView>,
) {
    use harbard_core::dependency::DependencyState;
    let open = |d: &&harbard_core::dependency::DependencyView| {
        d.state == DependencyState::Pending && !d.consumed
    };
    (
        deps.iter()
            .filter(open)
            .filter(|d| d.requester_session == session)
            .collect(),
        deps.iter()
            .filter(open)
            .filter(|d| d.responder_session == session)
            .collect(),
    )
}

/// What a writer should expect from a session in this state.
fn advice(reach: Reach) -> &'static str {
    match reach {
        Reach::Working => "A warning lands during this turn or when it ends.",
        Reach::Wakeable => "A warning, an ask or a handoff wakes it within seconds.",
        Reach::Asleep => {
            "It reads the bus at its next prompt, and only a person can give it one; \
             for anything urgent, write to the operator: harbard note --to operator \"…\"."
        }
        Reach::Stale => "No sign of life lately; a note waits for it in case it comes back.",
        Reach::Ended => {
            "It ended, so a note to it reaches nobody; address its checkout instead: --to repo:<path>."
        }
    }
}

/// Everything the bus knows about one session, for someone about to write
/// to it. Reads only.
pub fn ping(
    store: &Store,
    events: &[Event],
    views: &[SessionView],
    view: &SessionView,
    deps: &[harbard_core::dependency::DependencyView],
    now: u64,
) -> PingReport {
    let aliases = harbard_core::alias::read(store);
    let name_of = |session: &str| harbard_core::fleet::display_name(&aliases, session).0;
    let name = name_of(&view.session);
    let said = intent_times(events).get(view.session.as_str()).copied();
    let state = reach(store, view);
    let armed = (state == Reach::Wakeable)
        .then(|| watcher_armed_ms(store, &view.session))
        .flatten();
    let (waits_on, waited_on_by) = waits(deps, &view.session);
    let opened = |id: &str| {
        events
            .iter()
            .find(|e| e.id == id)
            .map(harbard_core::query::event_ms)
    };
    let subagents = live_children(views)
        .get(view.session.as_str())
        .copied()
        .unwrap_or(0);

    let short_id: String = view.session.chars().take(8).collect();
    let mut lines = vec![format!(
        "harbard · ping · {name} · {} {short_id}",
        view.harness
    )];
    let place = view.repo.as_deref().unwrap_or(&view.cwd);
    let branch = view
        .branch
        .as_deref()
        .map(|b| format!(" ({b})"))
        .unwrap_or_default();
    lines.push(format!("  where: {place}{branch}"));
    match view.intent.as_deref().filter(|t| !t.trim().is_empty()) {
        Some(intent) => {
            let age = said
                .map(|ms| format!(" (said {})", clock::relative(now, ms)))
                .unwrap_or_default();
            lines.push(format!("  works on: \"{}\"{age}", short_intent(intent)));
        }
        None => lines.push("  works on: it has not said".to_string()),
    }
    lines.push(format!(
        "  last heard from: {}",
        clock::relative(now, view.last_signal_ms)
    ));
    let watcher = armed
        .map(|ms| format!(" (watcher armed {})", clock::relative(now, ms)))
        .unwrap_or_default();
    lines.push(format!("  now: {}{watcher}", state.label()));
    for d in &waits_on {
        let since = opened(&d.id)
            .map(|ms| format!(", since {}", clock::relative(now, ms)))
            .unwrap_or_default();
        lines.push(format!(
            "  waits on {}: {} (dependency {}{since})",
            name_of(&d.responder_session),
            short_intent(&d.condition),
            d.id
        ));
    }
    for d in &waited_on_by {
        lines.push(format!(
            "  {} waits on it: {} (dependency {})",
            name_of(&d.requester_session),
            short_intent(&d.condition),
            d.id
        ));
    }
    if subagents > 0 {
        lines.push(format!("  subagents: {subagents} live"));
    }
    lines.push(advice(state).to_string());

    let dep_json = |d: &harbard_core::dependency::DependencyView, peer: &str| {
        serde_json::json!({
            "id": d.id,
            "session": peer,
            "name": name_of(peer),
            "condition": d.condition,
        })
    };
    let json = serde_json::json!({
        "session": view.session,
        "name": name,
        "harness": view.harness,
        "repo": view.repo,
        "branch": view.branch,
        "intent": view.intent,
        "intent_ms": said,
        "last_signal_ms": view.last_signal_ms,
        "liveness": view.liveness.as_str(),
        "reach": state.key(),
        "hears_warnings": state.hears_warnings(),
        "watcher_armed_ms": armed,
        "waits_on": waits_on.iter().map(|d| dep_json(d, &d.responder_session)).collect::<Vec<_>>(),
        "waited_on_by": waited_on_by.iter().map(|d| dep_json(d, &d.requester_session)).collect::<Vec<_>>(),
        "subagents": subagents,
    });
    PingReport {
        text: lines.join("\n"),
        json,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static N: AtomicU64 = AtomicU64::new(0);

    /// A throwaway store root, removed on drop.
    struct Home(PathBuf);
    impl Home {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "harbard-lobby-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Home(path)
        }
        fn store(&self) -> Store {
            Store::at(&self.0)
        }
    }
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct Pids(Vec<u32>);
    impl PidChecker for Pids {
        fn is_alive(&self, pid: u32) -> bool {
            self.0.contains(&pid)
        }
        fn start_time(&self, _pid: u32) -> Option<u64> {
            None
        }
    }

    fn hello(session: &str, parent: Option<&str>, ms: u64) -> Event {
        serde_json::from_value(serde_json::json!({
            "v": 1, "id": ulid::Ulid::from_parts(ms, 0).to_string(),
            "ts": clock::rfc3339_utc(ms), "event": "hello", "session": session,
            "harness": "codex", "host": "h", "cwd": "/r", "repo": "/r",
            "branch": "main", "role": if parent.is_some() { "herd" } else { "main" },
            "parent": parent, "text": ""
        }))
        .unwrap()
    }

    fn view(store: &Store, session: &str, liveness: Liveness) -> SessionView {
        let now = clock::now_ms();
        let mut v = harbard_core::query::sessions(store, &[hello(session, None, now)], now, 900);
        let mut v = v.remove(0);
        v.liveness = liveness;
        v
    }

    #[test]
    fn a_session_whose_turn_ended_is_wakeable_only_while_its_watcher_runs() {
        let home = Home::new();
        let store = home.store();
        let v = view(&store, "s1", Liveness::Live);
        assert_eq!(reach_with(&store, &v, &Pids(vec![])), Reach::Working);
        let state = harbard_core::cursor::BriefState {
            hb: 100,
            ..Default::default()
        };
        harbard_core::cursor::write_brief_state(&store, "s1", &state).unwrap();
        harbard_core::cursor::write_turn_end(&store, "s1", 200).unwrap();
        assert_eq!(reach_with(&store, &v, &Pids(vec![])), Reach::Asleep);
        harbard_core::cursor::write_watch_owner(&store, "s1", "4242:150").unwrap();
        assert_eq!(reach_with(&store, &v, &Pids(vec![4242])), Reach::Wakeable);
        assert_eq!(reach_with(&store, &v, &Pids(vec![])), Reach::Asleep);
        // A new prompt reopens the turn.
        let state = harbard_core::cursor::BriefState {
            hb: 300,
            ..Default::default()
        };
        harbard_core::cursor::write_brief_state(&store, "s1", &state).unwrap();
        assert_eq!(reach_with(&store, &v, &Pids(vec![4242])), Reach::Working);
        let gone = view(&store, "s2", Liveness::Ended);
        assert_eq!(reach_with(&store, &gone, &Pids(vec![])), Reach::Ended);
    }

    #[test]
    fn a_long_intent_is_cut_on_a_character_boundary() {
        let long = "ñ".repeat(200);
        let cut = short_intent(&long);
        assert_eq!(cut.chars().count(), MAX_INTENT_CHARS);
        assert!(cut.ends_with('…'));
        assert_eq!(short_intent("first\nsecond"), "first");
    }

    #[test]
    fn a_child_of_a_live_lead_is_not_one_more_person_in_the_room() {
        let home = Home::new();
        let store = home.store();
        let lead = view(&store, "lead", Liveness::Live);
        let mut child = view(&store, "child", Liveness::Live);
        child.parent = Some("lead".into());
        let mut orphan = view(&store, "orphan", Liveness::Live);
        orphan.parent = Some("gone".into());
        let views = vec![lead, child, orphan];
        let seen: Vec<&str> = others(&views, "me")
            .iter()
            .map(|v| v.session.as_str())
            .collect();
        assert_eq!(seen, vec!["lead", "orphan"]);
        assert_eq!(live_children(&views).get("lead"), Some(&1));
    }

    #[test]
    fn only_a_session_that_never_said_its_work_has_an_intent_to_give() {
        let now = clock::now_ms();
        let mut said = hello("s1", None, now);
        said.event = EventKind::Intent;
        said.text = "Fixing the billing tests".into();
        assert!(has_intent(&[said.clone()], "s1"));
        assert!(!has_intent(&[said], "s2"));
        assert!(!has_intent(&[hello("s1", None, now)], "s1"));
    }
}
