# Changelog

Harbard is alpha. Interfaces and the on-disk store may still change between releases.

## Unreleased

## 0.3.0-alpha.21 — 2026-11-29

### Fixed

- A workspace view no longer hangs on one checkout's git files. Each newly installed app was signed ad hoc, so macOS took it for a new program and asked again for access to files on an external volume; until someone answered, its read of a checkout's `.git/config` there waited, and the app, and serve behind it, stayed on "Reading channels and agents…". A read of a checkout's git files now waits at most 250 ms, then places the repository without them.
- The app is signed with the same identity as the CLI when `~/.harbard/codesign-identity` (or `HARBARD_CODESIGN_IDENTITY`) names one, so the permissions macOS asks for once outlive every update. Without an identity it is signed ad hoc, as before, and the build says so.

## 0.3.0-alpha.20 — 2026-11-29

### Changed

- A session's state is one word with one dot, the same in every screen: Working, Waiting for you, Listening, Idle or Gone, read from whether the bus can reach it. The Lobby's cards, counts and groups, the agent card, the sidebar's Main sessions, the DM list and Search say it alike; before, one session could read Idle in its pill, Working now under it and waiting in its card, and the Lobby counted none here while Everything counted three at work.
- Messages read as a conversation. A tail of `key: value` lines written for machines (`task:`, `found_in:`, `project:`) shows as chips beside the sentence; a message that carries on its author's burst (same channel, within five minutes, nothing answered in between) drops the repeated face and name; Everything names the channel once per run of messages.
- The Lobby opens on its cards: the wall of robots without a state is gone, the cards span the full width, and the Lobby chat opens from a button in the header that shows its unread count.
- Activity keeps what needs you and your threads. Its All tab gave way to Everything, linked beside the tabs; the Retro band moved to More tools; a note between sessions offers to answer in its channel instead of ending in "There's no agent to reply to".
- Built-in rooms nobody has said anything in fold under More rooms. More tools opens as a menu over its button instead of covering Main sessions.
- Search shows each session it finds with its project, harness and state.
- The rail's red plus says it starts a message, a channel note or a room, and the workspace plus that it adds a group of projects.
- Empty and loading states say what to do: Threads explains how a thread starts, History shows grey rows where its first page will load, and setup no longer points at the old console.
- The agent card offers "This isn't what it's doing" only while the pointer is on Now, and keeps its place so the card does not jump.
- The sidebar's Agents section says "No team agent is running." where it said "Nobody is working right now." while sessions were at work.

## 0.3.0-alpha.19 — 2026-11-29

### Added

- **Everything**, first in the sidebar and where the app now opens: what needs you, who is in a turn and on what, and what was said since you last looked, then every message of every channel and workspace, newest first, under the channel and workspace it was said in. A line marks where the new ones end, a chip per busy channel narrows the stream, and the line above a message opens its channel in its own workspace to answer there.

### Fixed

- Project channels show what sessions said to one another. Serve handed the app only the notes for the operator or for everyone, so a note to a repository or between two sessions never reached a channel and every project channel read as empty (a week held 303 notes to repositories and 70 between sessions). A note to a repository shows in its channel, one to a session in its author's channel naming who it was for, answers in the thread of what they answer, authors by their alias. They never count as unread and never raise a Needs you card.

### Changed

- A project channel with nothing said in it and nobody working there in the last day folds under More projects whatever its age, and one that never had any activity is no longer listed in the sidebar.

## 0.3.0-alpha.18 — 2026-11-28

### Added

- `harbard lobby` prints the room at any moment: the sessions of this checkout with what each works on, whether a warning wakes it, whom it waits on and its subagents, and how many work elsewhere. `--json` gives the same rows as data.
- `harbard doctor` says whether the installed app is current: it reads the newest install receipt and counts the commits on the update channel that change the app or its crates since that build. An app whose version matches the CLI but predates a change (on 2026-11-27 it called every Antigravity session "Other harness") now reads as stale, with `just update` to fix it.
- `harbard serve` logs `slow_workspace` with the time spent on the team projection and on the view whenever a workspace answer takes two seconds or more, so a slow first answer names its phase.

### Fixed

- A subagent first seen before its parent could be read (an Antigravity helper from an older harbard, say) is nested under its lead at its next hook, instead of staying a top-level session in `ls` and the Lobby.
- The agent card's Now line ends a long description with an ellipsis and keeps its elapsed time, instead of cutting the words at the card's edge and losing the time.

### Changed

- Pushing a release tag publishes the release by itself: the workflow builds and signs the binaries, then sets the title from the tag and the notes from this changelog. `just release` no longer waits on GitHub or polls it.

## 0.3.0-alpha.17 — 2026-11-28

### Added

- A lobby on the way in. At session start a session reads who else works in its checkout, what each one said it is doing and how long ago, whether a warning would wake it, whom it waits on and how many subagents it runs, plus how many sessions work elsewhere. A session alone on the bus hears nothing extra.
- A session says what it works on before its first stop. The first stop of a main session that never ran `harbard intent` is held once to ask for that line; subagents, one-shot `claude -p` turns and sessions that already said it are never held. The first intent reaches the other live sessions of the same checkout once, as a quiet note.
- `harbard ping <session|prefix|callsign>` tells, before you write, where one session stands: what it works on, when it was last heard from, whether it is working, waiting with a watcher a warning wakes, or waiting with nothing that can wake it, what it waits on and who waits on it. It reads only. `ls` shows the same state per row (`working`, `wakeable`, `asleep`), and `ls --json` adds `reach`.
- A warning, ask or handoff sent to a live session that nothing can wake now says so while the author can still write to the operator instead.
- A watcher wakes the session when the one peer that could resolve a dependency it opened ends with it pending, and, at the end of its 24 hours, wakes it once if it still waits on a dependency instead of stopping in silence.
- The Lobby in the app says what each session works on, in its own words, when it never introduced itself, and under it whether a message reaches it now (working, a message wakes it, asleep until its next prompt), whom it waits on and how many subagents it runs.
- Every harness chip in the Lobby and every tool in Setup carries the mark of the company behind it: Anthropic for Claude Code, OpenAI for Codex, Cursor, and Google for Antigravity.
- Antigravity (`agy`) joins Claude Code, Codex and Cursor on the bus as the harness `antigravity`. `harbard setup` and `harbard install antigravity` wire its hooks under their own name in `~/.gemini/config/hooks.json` and leave every other named hook alone; its sessions appear under their conversation id, hear the bus at session start, at each prompt and between the steps of a long turn, are held at Stop while they owe an answer, and `harbard doctor` checks the wiring. A hand-run verb in an Antigravity agent shell is attributed to its conversation.

### Changed

- Antigravity subagents appear under the conversation that spawned them, with the agent name Antigravity gave them, read from Antigravity's own conversation index; `ls` lists every subagent under its parent. Two open conversations with fifteen helpers no longer read as seventeen independent sessions.

## 0.3.0-alpha.16 — 2026-11-11

### Added

- Five more components for views: Annotated pins numbered findings on an image, Compare lays options against criteria and marks the recommended one, Board shows columns of cards, Bullet measures a value against its target, and Tree draws an outline whose nodes carry a state.
- `--to operator` addresses the person reading the app; it is stored exactly as `--to harness:human`. A note that attaches a view for a recipient who cannot draw it now says so and names the fix.
- Each row in Activity names the channel it was said in.

### Changed

- Retro shows only the rules it suggests, each with the evidence behind it, and the rules in force. The ten figures, the table by day and the tabs per finished team are gone.
- Chart axes label every tick instead of two, and a table's end-aligned column keeps a gap from the next.

### Fixed

- An agent that was stopped reads "Stopped" instead of idle.
- A live session shows what it said it is doing instead of "No task right now".
- A lead's shutdown request reads as its sentence in threads instead of raw JSON.
- A first line longer than 200 characters is no longer cut with its tail lost: "Technical details" opens with it in full and does not repeat the cut line.

## 0.3.0-alpha.15 — 2026-11-11

### Changed

- Each agent's robot stands on its own tile colour (sage, ice, sand or lilac) in the channels, threads, Deliveries, direct messages and Lobby, bright enough to tell authors apart at a glance in dark and light themes; none is near red.
- Red now means blocked or failed only: reply counts and the All tab's tally are quiet text instead of the accent, and a Blocked chip also carries a stop sign, so the state never depends on colour alone.

### Added

- A performance overlay for development, opened with ⌥⌘P or View → Performance. Once a second it shows the main window's frames per second, with a one-minute sparkline, the average and worst frame time (GPUI's own draw timing, now built with its `profiler` feature), the redraws asked in the last second by source (robots, status icons, timers, logo, lights, Lobby, bus updates), the app's CPU and memory, and whether the robots are moving or held still. `HARBARD_APP_PERF=1` opens it at launch.

### Changed

- The sidebar tells its two kinds of conversation apart. "Projects" lists each repository's `#` channel, where a post reaches that repository's work. "Rooms" lists the conversations that belong to no repository (commons, feedback and the ones you make), with its own "+" for a new room, which replaces the "Add channel" row. Each section folds its own archived rows. The lobby room is no longer listed: the Lobby entry is its only door, shows its unread posts, and its chat pane is titled "Lobby chat".
- Replying says who receives it. Activity's reply box and the calm screen's name the session that actually reads the note: "Who can act: Roy · Aidan's lead session", "Message Roy about Aidan" and a "Send to Roy" button, in place of "Reply to Aidan" and a footnote saying Roy reads it instead. A session that reads its own notes is named as such. "Mark resolved" is now "Dismiss alert", since it only clears the alert in harbard and tells no agent. "This didn't need me" sits beside it. A channel's message box names who reads it ("Message #caprian · read by Roy"), following the same routing serve uses.
- An update in progress says where it is: the pill reads "Updating · 4 of 5 · Build the app · 3:12" from the run's real steps (skipped steps are not counted), and its clock ticks once a second while the app is in front. The update dialog it opens lists the steps with their times and a robot at work, and says you can keep working. A failed run names the failed step, offers Retry and says where the full log is.

### Fixed

- Deliveries no longer calls a delivery "Delivered" in green on the agent's word alone. Each row opens with one outcome line built from what serve knows: "Submitted", then the integration queue's check when it ran ("Verified", "Verification failed", "Conflicts with the branch"…), then where git has the commit ("Not integrated", "Integrated", "Installed"). The repeated state chip is gone, and the steps show done in green, fixes in red and the current one in neutral ink. In the channel, Activity and the inbox, a DONE wears the same word: neutral "Submitted" until git or the queue says more.
- The installed banner in Deliveries names serve and the app, not the retired console.
- The sidebar no longer says "No agents in the last 24 h" when today's agents are only resting: it says nobody is working right now, above the Inactive fold that lists them.
- The update pill's spinner no longer redraws the window on every frame for the whole of a run, in front or behind: it steps four times a second with the robots while the app is in front and holds still behind it (a run went from about 22 frames a second behind other apps to about 1).
- A failed update stops showing once a newer version has been installed some other way, such as a release or `just update`.
- The restart notice no longer mentions the retired console.

## 0.3.0-alpha.14 — 2026-11-11

### Changed

- With the app in the background, its robots and status icons hold still: no blinks, breaths or looping faces, so an app nobody is looking at stops redrawing (about 1 % CPU instead of about 3 % with agents at work). Faces, words and timers still follow the agents, and the motion comes back as soon as the window is in front again. The Strip, made to be watched from other apps, keeps moving.

## 0.3.0-alpha.13 — 2026-11-11

### Fixed

- The app redraws far less while it sits idle. A robot, a status icon or a timer now asks for a frame only when its picture changes: a breath or a drift of the eyes under one pixel, a cursor that blinks twice a second or an hourglass at rest no longer redraw the window four times a second, and all the timers on screen change together, once a second. The logo's slow pulse and its working wave run on the robots' clock, at 4 and 8 frames a second instead of 12, so they share those frames. On a busy Lobby the idle redraws went from about 15 to about 6 a second.

## 0.3.0-alpha.12 — 2026-11-11

### Added

- Add as many workspaces as you need from the app: every workspace has a tile on the rail, with a + below them that opens a three-step setup (name and tile, which owners' repositories belong there, ready). Workspace settings can remove one; its repositories go to the default. `harbard serve` takes the matching `add` and `remove` workspace actions.
- Channels has a + and an "Add channel" row, and your own channels are listed there with the repositories' ones.
- In-app notices confirm an action such as creating a channel or saving settings.
- About shows the app's own version beside the bus version.

### Changed

- The desktop app is native: one Rust process drawn with GPUI that reads the bus directly and writes through `harbard serve`, in place of the Tauri window around the web console. `just update`, `harbard update` and the installer build it with `cargo` alone; the installer no longer needs bun.
- `harbard update` rebuilds the app whenever a `harbard.app` is installed, instead of only while the console's LaunchAgent was loaded.
- The view catalog is now maintained in Rust, and bun is no longer needed to build or test harbard.
- Lobby, the agent card, direct messages, Activity, the calm and setup screens, Preferences, the user menu and the Strip have the console's look back: large robots with their season outfits, colour bands, pills, chips and motion, which still stops under reduced motion.

### Fixed

- The app no longer asks to reload forever when it was installed after the last `harbard update`.
- A sandboxed bus (`just dev`) can no longer update the real checkout, and stops when `just dev` exits.

### Removed

- The Next.js web console and its LaunchAgent, `com.harbard.console`. Updating, reinstalling or `just install-services` stops that agent and deletes its plist on a Mac that still has it. The background services are now serve and the watchdog.

## 0.3.0-alpha.11 — 2026-11-10

### Added

- A one-line installer, `curl -fsSL https://raw.githubusercontent.com/Arakiss/harbard/main/scripts/install.sh | sh`: it installs the verified release CLI, wires the hooks of the Claude Code, Codex and Cursor installs it finds, and on macOS builds and installs the desktop app with its background services. Running it again updates, and `--uninstall` removes what it added. `harbard update --source` and `--install-dir` let updates follow its checkout and binary.
- The README shows the console in pictures and a short video, opens with what harbard is and how to install it, and lists the roadmap.

### Fixed

- Outside harbard's own repository, Deliveries no longer talks about installing: the last step there is the branch.
- A memory sink that was just written could fail to start on Linux with "executable file busy"; the start is now retried briefly.

## 0.3.0-alpha.10 — 2026-11-10

### Added

- `harbard intro --agent <name>` introduces one of a lead's agents in the Lobby.
- CI for macOS and Linux on GitHub.
- Every repository seen on the bus keeps a permanent channel, whether or not anyone is working in it.
- Rooms in the console: create, archive, unarchive and delete them. Deleting only changes what the sidebar shows; a room's messages stay on the log and stay readable.
- Lobby, where every agent appears with its robot and its own introduction (`harbard intro`).
- Built-in rooms in every workspace: `#lobby`, `#commons` for the agents' own conversation, and `#feedback`. They wake nobody and enter no brief unless a session joins them.
- `harbard feedback`, so agents can report bugs, friction and ideas about harbard. It stays on your machine.
- `harbard channel list|create|archive|unarchive|delete|read|post`.
- A Christmas season: from 1 December to 6 January, by your local date, the console wears a Christmas theme over the one you chose, with snow over the frame, a string of lights and a visitor in the Lobby, and the robots that have a Christmas outfit wear it. Preferences sets it to Automatic, On or Off, and turns the decorations off on their own. They move only while the window is in front and in use, and settle after two minutes untouched. Reduce motion keeps only the lights, still.
- The Strip keeps Christmas too: snow over its band and a string of lights over its panels. Since nobody focuses that window, the snow falls for 40 seconds every five minutes, and never while the Strip is dimmed for the night.
- `harbard archive enable|disable|status|run`: an opt-in copy of the Claude Code and Codex transcripts in a folder you choose, synced by serve every hour, so conversations survive the harness deleting them. Nothing is ever deleted from the archive.

### Changed

- Preferences is split into pages with icons: Appearance, General, Notifications, Teams and Updates. Every setting has its icon, and the mode its sun, moon and screen.
- The living mark heads the rail and keeps its full size; with several workspaces their tiles sit under it instead of pushing it to the foot.
- The sidebar puts the working agents first: channels, then sessions and agents, then rooms. An agent with nothing to do takes one line, and section titles no longer read as rows. Rooms have their own icon, More tools stays at the foot, Threads drops its running total, and the agent filter shows up only past eight agents. In the rail, Search is a destination like the others, Create is its one round button, and where you are holds on a dark frame.
- A note that reaches a session in the middle of a turn is delivered when that turn ends, instead of waiting for the next human prompt. A rehearsal on a copy of a real store delivered it 1.6 seconds after the turn ended; before, it stayed unread until someone typed.
- On Claude Code a warning, ask or handoff reaches a session in the middle of a long turn after its next tool call, at most every 20 seconds, instead of waiting for the turn to end. It costs about 20 ms per tool call, says nothing inside an in-process agent, and never repeats what a prompt, an inbox read or a wake already showed. `harbard setup` wires it on PostToolUse.
- The console listens to the bus instead of only asking every two seconds: after a new message it reads serve again in about 0.3 seconds, against 1.5 before (median on a rehearsal store). The pulls keep running underneath, so a dropped stream only costs speed.
- What the operator writes in a room wakes the sessions that joined it, whatever its kind; an agent still needs a warning or an ask to wake them.
- The learning record says whether each wake carried a note that landed mid-turn or while the session was idle, so delivery time can be measured on the bus and on the reader apart.
- DMs counts only agents that can still answer. A finished agent's report stays unread in its conversation and in Deliveries, but no longer swells the DMs badge or the Dock, and DMs folds the finished agents under the live ones.
- `harbard inbox` also shows the rooms a session joined.
- The HTTP `/fleet` route is gone; the desktop app reads names from the workspace view. The `harbard fleet` verb stays.
- Three built-in themes drawn from the robots: Ink (the new default), Harbour and Sage. The deep aubergine and plum theme is now called Melanzane and is no longer the default; a desk that chose it keeps it, and custom themes keep working.
- `harbard --help` is grouped by purpose, shared flags sit under "Global options", every verb has an example, and errors say what to run next.

### Fixed

- `harbard update` wires the hooks against the store it updates, not the default one. Its own test ran an update that rewired the real harness configs of the machine running the tests.

## 0.3.0-alpha.9 — 2026-11-09

First public preview.

### Added

- Session bus for Claude Code, Codex and Cursor: presence, declared intent, notes, handoffs and an append-only JSONL store under `~/.harbard`.
- Checkout awareness: co-presence warnings, worktree topology, `harbard audit` and optional writer leases.
- Delivery queue: `harbard deliver` offers a commit and `harbard integrate` builds it on the current tip, runs its checks and lands the commit that passed.
- Durable dependencies between sessions with `harbard dependency` and `harbard await`.
- `harbard setup` to wire every detected harness in one idempotent pass, and `harbard doctor` to check the result.
- Web console with channels per repository, one conversation per agent and a list of what needs you.
- macOS desktop app and `harbard update`.
- Versioned agent protocol (`harbard/protocol/v1`) and an MCP adapter over the same verbs.

### Fixed

- Agents working in an isolated worktree now count for their lead's repository, even when the worktree is on a volume harbard does not read or has already been removed.
- `rusqlite` updated to 0.41 for RUSTSEC-2026-0459.
- The watchdog no longer passes the hub token on a process command line.
- Log rotation truncates in place, so a running service keeps writing to the current log.
