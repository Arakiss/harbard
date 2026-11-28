//! Everything (`/everything`): what was said in every channel, room and
//! conversation of every workspace, newest first, each under a line that
//! names where it was said. One read of the whole hub (`ws=all`, as the
//! Strip's), redone when the shell's own read changes. It only reads: the
//! line above a message opens its channel, in its workspace, to answer there.
//!
//! It is where the app opens. Above the stream, three blocks say where to
//! look first: what needs the operator, who works now, and what was said
//! since they last looked here (the stream marks where that starts).

use super::empty_state;
use crate::chat::{self, MessageOpts};
use crate::desk::Desk;
use crate::i18n::{t, tv};
use crate::model::{Message, WorkspaceView};
use crate::nav::{self, Route};
use crate::theme::Theme;
use crate::ui::{self, SANS, radius, size, space, weight};
use gpui::{
    AnyElement, App, AppContext, Context, InteractiveElement, IntoElement, ListAlignment,
    ListState, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    div, list, prelude::FluentBuilder, px,
};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The whole hub is read at most this often, however fast the log moves.
const READ_EVERY: Duration = Duration::from_secs(2);
/// The newest messages shown; older ones are History's.
const SHOWN: usize = 400;
/// Project chips above the stream, the busiest first.
const CHIPS: usize = 12;

/// One row of the stream.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    Day(SharedString),
    /// A message, by its place in the read's `messages`; `place` when its
    /// channel differs from the message above (the channel line is drawn
    /// once per run), `continued` when it carries on the burst above.
    Message {
        at: usize,
        place: bool,
        continued: bool,
    },
    /// Above this line: said since the operator last looked here.
    New,
}

/// Where `desk.json` keeps when the operator last opened Everything.
const SEEN_KEY: &str = "everything_seen_ms";

pub struct EverythingScreen {
    list: ListState,
    rows: Vec<Row>,
    all: Option<Arc<WorkspaceView>>,
    failed: bool,
    reading: bool,
    again: bool,
    read_at: Option<Instant>,
    /// The channel the stream is narrowed to, if any.
    project: Option<String>,
    /// When the operator last looked here before this visit; 0 the first time.
    since: u64,
}

impl EverythingScreen {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        // The shell's read moves whenever the log does: read the whole hub again.
        cx.observe(&Desk::get(cx), |this, _, cx| this.refresh(cx))
            .detach();
        cx.observe_global::<Theme>(|_, cx| cx.notify()).detach();
        // This visit shows what is new since the last one; the next visit,
        // what is new since this one.
        let since = crate::desk::desk_prefs()
            .rest
            .get(SEEN_KEY)
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        crate::desk::save_desk_prefs(|p| {
            p.rest.insert(SEEN_KEY.into(), serde_json::json!(now));
        });
        let mut screen = EverythingScreen {
            list: ListState::new(0, ListAlignment::Top, px(800.)),
            rows: Vec::new(),
            all: None,
            failed: false,
            reading: false,
            again: false,
            read_at: None,
            project: None,
            since,
        };
        screen.refresh(cx);
        screen
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.reading {
            self.again = true;
            return;
        }
        if let Some(at) = self.read_at
            && at.elapsed() < READ_EVERY
        {
            if !self.again {
                self.again = true;
                let wait = READ_EVERY - at.elapsed();
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, |this, cx| {
                        this.again = false;
                        this.refresh(cx);
                    });
                })
                .detach();
            }
            return;
        }
        self.reading = true;
        self.read_at = Some(Instant::now());
        let desk = Desk::get(cx).read(cx);
        let store = desk.hub.store().clone();
        let events = desk.hub.events();
        let task = cx.background_spawn(async move {
            crate::hub::read(&store, &events, Some("all".into()), false)
                .and_then(|v| serde_json::from_value::<WorkspaceView>(v).map_err(|e| e.to_string()))
        });
        cx.spawn(async move |this, cx| {
            let read = task.await;
            let _ = this.update(cx, |this, cx| {
                match read {
                    Ok(v) => {
                        if this.all.as_deref() != Some(&v) {
                            this.all = Some(Arc::new(v));
                        }
                        this.failed = false;
                    }
                    Err(_) => this.failed = true,
                }
                this.reading = false;
                if std::mem::take(&mut this.again) {
                    this.refresh(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Bring the list in line with `rows`, splicing only what changed so the
    /// rows on screen keep their place.
    fn sync(&mut self, rows: Vec<Row>) {
        if rows == self.rows {
            return;
        }
        let old = &self.rows;
        let prefix = old.iter().zip(&rows).take_while(|(a, b)| a == b).count();
        let room = old.len().min(rows.len()) - prefix;
        let suffix = old
            .iter()
            .rev()
            .zip(rows.iter().rev())
            .take(room)
            .take_while(|(a, b)| a == b)
            .count();
        self.list
            .splice(prefix..old.len() - suffix, rows.len() - prefix - suffix);
        self.rows = rows;
    }
}

/// The messages Everything lists, newest first: what starts a conversation
/// (a reply shows as its parent's replies) and was said somewhere.
pub fn stream<'v>(view: &'v WorkspaceView, project: Option<&str>) -> Vec<(usize, &'v Message)> {
    view.messages
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, m)| m.reply_to.is_none())
        .filter(|(_, m)| match project {
            Some(p) => m.channels.first().is_some_and(|c| c == p),
            None => !m.channels.is_empty(),
        })
        .take(SHOWN)
        .collect()
}

/// The channels with something said in them, the busiest first.
pub fn busiest(view: &WorkspaceView) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, m) in stream(view, None) {
        if let Some(c) = m.channels.first() {
            *counts.entry(c.as_str()).or_default() += 1;
        }
    }
    let mut out: Vec<(String, usize)> = counts
        .into_iter()
        .map(|(c, n)| (c.to_string(), n))
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out.truncate(CHIPS);
    out
}

/// Open a channel in the workspace it lives in.
fn open_channel(channel: String, workspace: Option<String>, cx: &mut App) {
    let desk = Desk::get(cx);
    let current = desk.read(cx).workspace.clone();
    if let Some(ws) = workspace
        && current.as_deref() != Some(ws.as_str())
    {
        desk.update(cx, |d, cx| d.switch_workspace(Some(ws), cx));
    }
    nav::navigate(
        Route::Home {
            channel: Some(channel),
            thread: None,
            item: None,
        },
        cx,
    );
}

/// `# caprian · Work`: where a message was said, a button to go there.
fn where_line(m: &Message, view: &WorkspaceView, theme: &Theme, cx: &App) -> Option<AnyElement> {
    let channel = m.channels.first()?.clone();
    let workspace = view.channel_workspaces.get(&channel).cloned();
    let place = workspace
        .as_ref()
        .and_then(|w| view.workspace_names.get(w))
        .cloned();
    let label = match &place {
        Some(p) => format!("# {channel} · {p}"),
        None => format!("# {channel}"),
    };
    let ink = theme.c("ink-3");
    let hover = theme.c("ink");
    let go = channel.clone();
    Some(
        div()
            .id(SharedString::from(format!("hb-all-where-{}", m.id)))
            .px(px(space::GUTTER))
            .pt(px(space::SM))
            .flex()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::XS))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .text_color(ink)
                    .hover(move |s| s.text_color(hover).underline())
                    .child(ui::icon("hash", 12., ink))
                    .child(
                        div()
                            .text_size(px(size::META))
                            .font_weight(weight::STRONG)
                            .child(label.trim_start_matches("# ").to_string()),
                    ),
            )
            .tooltip(chat::tip(tv(
                cx,
                "home.everythingOpen",
                &[("channel", &channel)],
            )))
            .on_click(move |_, _, cx| open_channel(go.clone(), workspace.clone(), cx))
            .into_any_element(),
    )
}

/// A chip that narrows the stream to one channel, or widens it back.
fn chip(
    id: &str,
    label: SharedString,
    on: bool,
    theme: &Theme,
    cx: &mut Context<EverythingScreen>,
    pick: Option<String>,
) -> AnyElement {
    let (bg, ink) = if on {
        (theme.c("accent-soft"), theme.c("accent-ink"))
    } else {
        (theme.c("control"), theme.c("ink-2"))
    };
    let hover = theme.c("hover");
    div()
        .id(SharedString::from(format!("hb-all-chip-{id}")))
        .flex_none()
        .h(px(26.))
        .px(px(space::MD))
        .flex()
        .items_center()
        .rounded_full()
        .bg(bg)
        .text_color(ink)
        .text_size(px(size::META))
        .font_weight(if on { weight::STRONG } else { weight::REGULAR })
        .cursor_pointer()
        .when(!on, |d| d.hover(move |s| s.bg(hover)))
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.project = pick.clone();
            this.list.scroll_to(gpui::ListOffset::default());
            cx.notify();
        }))
        .into_any_element()
}

impl Render for EverythingScreen {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>().clone();
        let head = ui::pane_header(t(cx, "home.everything"), &theme).flex_none();
        let Some(view) = self.all.clone() else {
            let body = if self.failed {
                t(cx, "home.everythingFailed")
            } else {
                t(cx, "home.everythingReading")
            };
            return shell(
                head,
                empty_state(None, body, &theme).into_any_element(),
                None,
                &theme,
            );
        };

        // A channel picked a moment ago may have no message left in the window.
        let picked = self
            .project
            .clone()
            .filter(|p| view.messages.iter().any(|m| m.channels.first() == Some(p)));
        let shown = stream(&view, picked.as_deref());
        let mut rows = Vec::with_capacity(shown.len() + 8);
        let mut day: Option<SharedString> = None;
        let newest_is_new =
            self.since > 0 && shown.first().is_some_and(|(_, m)| m.ts_ms > self.since);
        let mut marked = false;
        let mut above: Option<&Message> = None;
        for (i, m) in &shown {
            if newest_is_new && !marked && m.ts_ms <= self.since {
                rows.push(Row::New);
                marked = true;
            }
            let label = ui::format::day_label(m.ts_ms, view.now_ms, cx);
            if day.as_ref() != Some(&label) {
                rows.push(Row::Day(label.clone()));
                day = Some(label);
                above = None;
            }
            if matches!(rows.last(), Some(Row::New)) {
                above = None;
            }
            // Newest first: the message above is the newer one.
            let place = above.is_none_or(|a| a.channels.first() != m.channels.first());
            let continued = !place && above.is_some_and(|a| crate::chat::stream::same_burst(m, a));
            rows.push(Row::Message {
                at: *i,
                place,
                continued,
            });
            above = Some(m);
        }
        self.sync(rows);

        let mut chips = vec![chip(
            "all",
            t(cx, "home.everythingAll"),
            picked.is_none(),
            &theme,
            cx,
            None,
        )];
        for (channel, n) in busiest(&view) {
            let on = picked.as_deref() == Some(channel.as_str());
            chips.push(chip(
                &channel,
                format!("# {channel} · {n}").into(),
                on,
                &theme,
                cx,
                Some(channel.clone()),
            ));
        }
        let filters = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .gap(px(space::SM))
            .px(px(space::GUTTER))
            .pt(px(space::MD))
            .pb(px(space::SM))
            .children(chips);

        let body = if self.rows.is_empty() {
            empty_state(None, t(cx, "home.everythingEmpty"), &theme).into_any_element()
        } else {
            let rows: Rc<Vec<Row>> = Rc::new(self.rows.clone());
            let opts = Rc::new(MessageOpts::default());
            let shared = view.clone();
            list(self.list.clone(), move |ix, _window, cx| {
                let theme = cx.global::<Theme>().clone();
                match rows.get(ix) {
                    Some(Row::New) => new_line(&theme, cx),
                    Some(Row::Day(label)) => div()
                        .w_full()
                        .px(px(space::GUTTER))
                        .child(ui::pill_chat::day_pill(label.clone(), &theme))
                        .into_any_element(),
                    Some(Row::Message {
                        at,
                        place,
                        continued,
                    }) => match shared.messages.get(*at) {
                        Some(m) => {
                            let burst;
                            let opts: &MessageOpts = if *continued {
                                burst = MessageOpts {
                                    continued: true,
                                    ..(*opts).clone()
                                };
                                &burst
                            } else {
                                &opts
                            };
                            div()
                                .w_full()
                                .when(*place, |d| d.children(where_line(m, &shared, &theme, cx)))
                                .child(chat::message_item(m, &shared, opts, cx))
                                .into_any_element()
                        }
                        None => div().into_any_element(),
                    },
                    None => div().into_any_element(),
                }
            })
            .size_full()
            .pb(px(space::LG))
            .into_any_element()
        };
        let sub = div()
            .flex_none()
            .px(px(space::GUTTER))
            .pt(px(space::SM))
            .text_size(px(size::BODY))
            .text_color(theme.c("ink-2"))
            .child(t(cx, "home.everythingSub"));
        let glance = glance(&view, self.since, &theme, cx);
        shell(
            head,
            body,
            Some(
                div()
                    .flex_none()
                    .child(sub)
                    .child(glance)
                    .child(filters)
                    .into_any_element(),
            ),
            &theme,
        )
    }
}

fn shell(
    head: gpui::Div,
    body: AnyElement,
    top: Option<AnyElement>,
    theme: &Theme,
) -> gpui::AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.c("surface"))
        .font_family(SANS)
        .text_color(theme.c("ink"))
        .child(head)
        .children(top)
        .child(div().flex_1().min_h_0().child(body))
        .into_any_element()
}

/// "New since you last looked": the line between what is new and the rest.
fn new_line(theme: &Theme, cx: &App) -> AnyElement {
    let accent = theme.c("accent");
    div()
        .w_full()
        .px(px(space::GUTTER))
        .py(px(space::SM))
        .flex()
        .items_center()
        .gap(px(space::SM))
        .child(div().flex_1().h(px(1.)).bg(accent))
        .child(
            div()
                .flex_none()
                .text_size(px(size::META))
                .font_weight(weight::STRONG)
                .text_color(accent)
                .child(t(cx, "home.everythingNewLine")),
        )
        .into_any_element()
}

/// Where a block goes when clicked.
type OnClick = Box<dyn Fn(&mut App)>;

/// One of the three blocks above the stream: a title, what it counts, a
/// line or two of what it is, and where a click goes.
fn block(
    id: &str,
    title: SharedString,
    lines: Vec<SharedString>,
    empty: SharedString,
    theme: &Theme,
    on_click: Option<OnClick>,
) -> AnyElement {
    let hover = theme.c("hover");
    let ink2 = theme.c("ink-2");
    let none = lines.is_empty();
    div()
        .id(SharedString::from(format!("hb-all-block-{id}")))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(space::XS))
        .p(px(space::MD))
        .rounded(px(radius::BASE))
        .border_1()
        .border_color(theme.c("line"))
        .bg(theme.c("surface-raised"))
        .when(on_click.is_some(), |d| {
            d.cursor_pointer().hover(move |s| s.bg(hover))
        })
        .child(
            div()
                .text_size(px(size::BODY))
                .font_weight(weight::HEAVY)
                .text_color(theme.c("ink"))
                .child(title),
        )
        .when(none, |d| {
            d.child(
                div()
                    .text_size(px(size::META))
                    .text_color(ink2)
                    .child(empty),
            )
        })
        .children(lines.into_iter().take(3).map(move |l| {
            div()
                .text_size(px(size::META))
                .text_color(ink2)
                .truncate()
                .child(l)
        }))
        .when_some(on_click, |d, go| d.on_click(move |_, _, cx| go(cx)))
        .into_any_element()
}

/// What needs the operator, who works now, what was said since they last
/// looked: in every workspace, each a door to where it is handled.
fn glance(view: &Arc<WorkspaceView>, since: u64, theme: &Theme, cx: &App) -> AnyElement {
    // Needs you: the open cards, each told by the message it is about.
    let needs: Vec<&crate::model::Card> = view.cards.iter().filter(|c| c.needs).collect();
    let need_lines: Vec<SharedString> = needs
        .iter()
        .map(|c| {
            let said = c
                .message
                .as_deref()
                .and_then(|id| view.messages.iter().find(|m| m.id == id))
                .map(|m| format!("{}: {}", m.author, m.text.lines().next().unwrap_or("")));
            said.unwrap_or_else(|| match &c.channel {
                Some(ch) => format!("{} · #{ch}", c.kind),
                None => c.kind.clone(),
            })
            .into()
        })
        .collect();
    let needs_ws = needs.first().and_then(|c| c.workspace.clone());

    // Working now: the sessions in a turn, with what they said they work on.
    let working: Vec<SharedString> = view
        .lobby
        .iter()
        .filter(|l| l.reach.as_deref() == Some("working"))
        .map(|l| {
            let project = l
                .project
                .as_deref()
                .map(|p| format!(" · {p}"))
                .unwrap_or_default();
            match l.intent.as_deref().filter(|i| !i.is_empty()) {
                Some(i) => format!("{}{project}: {i}", l.name),
                None => format!("{}{project}", l.name),
            }
            .into()
        })
        .collect();

    // New since you last looked: how much, and where.
    let fresh: Vec<&Message> = if since == 0 {
        Vec::new()
    } else {
        stream(view, None)
            .into_iter()
            .map(|(_, m)| m)
            .filter(|m| m.ts_ms > since)
            .collect()
    };
    let mut by_channel: BTreeMap<&str, usize> = BTreeMap::new();
    for m in &fresh {
        if let Some(c) = m.channels.first() {
            *by_channel.entry(c.as_str()).or_default() += 1;
        }
    }
    let mut where_new: Vec<(&str, usize)> = by_channel.into_iter().collect();
    where_new.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let new_lines: Vec<SharedString> = where_new
        .iter()
        .map(|(c, n)| {
            tv(
                cx,
                "home.everythingNewIn",
                &[("count", &n.to_string()), ("channel", c)],
            )
        })
        .collect();

    let n_needs = needs.len().to_string();
    let n_working = working.len().to_string();
    let n_new = fresh.len().to_string();
    div()
        .flex()
        .gap(px(space::MD))
        .px(px(space::GUTTER))
        .pt(px(space::MD))
        .child(block(
            "needs",
            tv(cx, "home.everythingNeeds", &[("count", &n_needs)]),
            need_lines,
            t(cx, "home.everythingNeedsNone"),
            theme,
            Some(Box::new(move |cx| {
                if let Some(ws) = needs_ws.clone() {
                    let desk = Desk::get(cx);
                    if desk.read(cx).workspace.as_deref() != Some(ws.as_str()) {
                        desk.update(cx, |d, cx| d.switch_workspace(Some(ws), cx));
                    }
                }
                nav::navigate(
                    Route::Activity {
                        tab: "needs".into(),
                        sel: None,
                    },
                    cx,
                );
            })),
        ))
        .child(block(
            "working",
            tv(cx, "home.everythingWorking", &[("count", &n_working)]),
            working,
            t(cx, "home.everythingWorkingNone"),
            theme,
            Some(Box::new(|cx| nav::navigate(Route::Lobby, cx))),
        ))
        .child(block(
            "new",
            tv(cx, "home.everythingNew", &[("count", &n_new)]),
            new_lines,
            if since == 0 {
                t(cx, "home.everythingFirstVisit")
            } else {
                t(cx, "home.everythingNothingNew")
            },
            theme,
            None,
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(id: &str, ts: u64, channel: &str, reply_to: Option<&str>) -> Message {
        Message {
            id: id.into(),
            ts_ms: ts,
            channels: vec![channel.into()],
            reply_to: reply_to.map(str::to_string),
            ..Default::default()
        }
    }

    fn view() -> WorkspaceView {
        WorkspaceView {
            messages: vec![
                msg("a", 1, "atlas", None),
                msg("b", 2, "caprian", None),
                msg("b-reply", 3, "caprian", Some("b")),
                msg("c", 4, "atlas", None),
                Message {
                    id: "nowhere".into(),
                    ts_ms: 5,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn everything_lists_every_channel_newest_first_without_replies() {
        let v = view();
        let ids: Vec<&str> = stream(&v, None)
            .iter()
            .map(|(_, m)| m.id.as_str())
            .collect();
        assert_eq!(ids, vec!["c", "b", "a"]);
        let atlas: Vec<&str> = stream(&v, Some("atlas"))
            .iter()
            .map(|(_, m)| m.id.as_str())
            .collect();
        assert_eq!(atlas, vec!["c", "a"]);
    }

    #[test]
    fn everything_offers_the_busiest_channels_first() {
        assert_eq!(
            busiest(&view()),
            vec![("atlas".to_string(), 2), ("caprian".to_string(), 1)]
        );
    }

    #[test]
    fn the_app_opens_on_everything() {
        assert_eq!(crate::nav::start_route(), Route::Everything);
    }
}
