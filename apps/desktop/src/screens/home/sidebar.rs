//! Home's sidebar (`Sidebar`, `home.tsx`): the workspace name, Lobby,
//! Threads, Deliveries, Projects (each repository's channel), Rooms (the
//! conversations that belong to no repository), main sessions, agents,
//! temporary sessions, and "More tools" at the foot. The lobby room has no
//! row of its own: the Lobby entry is its only door.
//!
//! ```text
//! ┌ 56  Personal ⌄ ─────────────────┐  head: opens the workspace menu
//! │ Lobby · Threads · Deliveries    │  ┐
//! │ Projects                        │  │ scrolls; keeps its offset
//! │   # repos, Archived (n)         │  │ 28 px rows
//! │ Rooms                        +  │  │
//! │   ○ commons, feedback, …        │  │
//! │ Main sessions / Agents ⌄        │  ┘ agents: 44 px, idle 28 px
//! ├─────────────────────────────────┤
//! │ ▦ More tools                  › │  pinned; its list opens upwards
//! └─────────────────────────────────┘
//! ```

use crate::chat::row_menu::{RowAction, RowRun, row_menu};
use crate::chat::tip;
use crate::derive::rooms::{is_room, sidebar_rooms};
use crate::derive::workspace::{self as ws, SidebarAgents};
use crate::desk::Desk;
use crate::i18n::{t, tv};
use crate::model::{ActivityView, Agent, Channel, WorkspaceView};
use crate::nav::{self, Nav, Route};
use crate::robot::{self, Ring};
use crate::theme::Theme;
use crate::ui::{
    self, avatar_size, control, icon_size, leading, radius, row as rows, size, space, weight,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext, BoxShadow, ClickEvent, Context,
    ElementId, Entity, Global, Hsla, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Subscription, Transformation,
    Window, div, ease_out_quint, point, px, radians,
};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use serde_json::json;
use std::rc::Rc;

pub struct Sidebar {
    scroll: ScrollHandle,
    /// "More channels (n)" open.
    more_channels: bool,
    /// "More rooms (n)" open: the built-in rooms nobody spoke in.
    more_rooms: bool,
    /// "See all (n)": every active agent, not only the first eight.
    see_all: bool,
    inactive: bool,
    temporary: bool,
    /// Archived rooms open.
    archived: bool,
    /// Archived project channels open.
    archived_projects: bool,
    hidden: bool,
    more_tools: bool,
    filter: Entity<InputState>,
    query: String,
    /// The Agents fold as drawn: flips at once on a click, serve's answer follows.
    agents_folded: bool,
    /// The desk's `agents_collapsed` last seen: a change re-syncs the fold.
    folded_seen: Option<bool>,
    _subs: Vec<Subscription>,
}

struct Shared(Entity<Sidebar>);

impl Global for Shared {}

/// The one sidebar every Home screen shows, so its folds and filter stay
/// as they were when moving between Home, Threads, Deliveries and Lobby.
pub fn shared(window: &mut Window, cx: &mut App) -> Entity<Sidebar> {
    if let Some(s) = cx.try_global::<Shared>() {
        return s.0.clone();
    }
    let sidebar = cx.new(|cx| Sidebar::new(window, cx));
    cx.set_global(Shared(sidebar.clone()));
    sidebar
}

/// The workspace menu (`openWorkspaceMenu`), anchored under the name.
pub fn open_workspace_menu(window: &mut Window, cx: &mut App) {
    crate::shell::open_workspace_menu(window, cx);
}

/// More tools → Strip (`DesktopViewLink target="strip"`).
pub fn open_strip(_window: &mut Window, cx: &mut App) {
    crate::native::open_strip(cx);
}

/// The agent hover card (`AgentHover block`) around a sidebar row.
pub fn agent_hover(agent: &Agent, row: AnyElement) -> AnyElement {
    crate::ui::agent_card::agent_hover(
        eid(format!("sb-hover-{}", agent.key)),
        &agent.key,
        true,
        row,
    )
}

impl Sidebar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = t(cx, "home.filterAgents");
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let desk = Desk::get(cx);
        let folded = desk.read(cx).view.as_ref().map(|v| v.agents_collapsed);
        let subs = vec![
            cx.observe(&desk, |this: &mut Sidebar, desk, cx| {
                let folded = desk.read(cx).view.as_ref().map(|v| v.agents_collapsed);
                if folded.is_some() && folded != this.folded_seen {
                    this.folded_seen = folded;
                    this.agents_folded = folded == Some(true);
                }
                cx.notify();
            }),
            cx.observe_global::<Nav>(|_, cx| cx.notify()),
            cx.observe_global::<Theme>(|_, cx| cx.notify()),
            // The field keeps the words it was made with: say them again
            // when the language changes.
            cx.observe_global_in::<crate::i18n::I18n>(window, |this, window, cx| {
                let placeholder = t(cx, "home.filterAgents");
                this.filter
                    .update(cx, |s, cx| s.set_placeholder(placeholder, window, cx));
                cx.notify();
            }),
            cx.subscribe(&filter, |this: &mut Sidebar, input, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    this.query = input.read(cx).value().to_string();
                    cx.notify();
                }
            }),
        ];
        Sidebar {
            scroll: ScrollHandle::new(),
            more_channels: false,
            more_rooms: false,
            see_all: false,
            inactive: false,
            temporary: false,
            archived: false,
            archived_projects: false,
            hidden: false,
            more_tools: false,
            filter,
            query: String::new(),
            agents_folded: folded == Some(true),
            folded_seen: folded,
            _subs: subs,
        }
    }

    /// Fold or unfold Agents on the desk: at once here, back if serve refuses.
    fn toggle_agents(&mut self, cx: &mut Context<Self>) {
        let next = !self.agents_folded;
        self.agents_folded = next;
        cx.notify();
        let task = Desk::get(cx).update(cx, |d, cx| {
            d.post("agents-collapsed", json!({ "collapsed": next }), cx)
        });
        cx.spawn(async move |this, cx| {
            if task.await.is_err() {
                let _ = this.update(cx, |this, cx| {
                    this.agents_folded = !next;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// A fold's click: flips one of the local folds.
    fn flip(
        &self,
        field: fn(&mut Sidebar) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &ClickEvent, _, cx| {
            let f = field(this);
            *f = !*f;
            cx.notify();
        })
    }
}

// ---------------------------------------------------------------------------
// What the sidebar decides
// ---------------------------------------------------------------------------

/// The row marked current (`aria-current="page"`).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Current {
    Everything,
    Lobby,
    Threads,
    Deliveries,
    Channel(String),
    Nothing,
}

/// Home marks the default channel; a channel route marks its own.
fn current_of(route: &Route, view: &WorkspaceView) -> Current {
    match route {
        Route::Lobby => Current::Lobby,
        Route::Everything => Current::Everything,
        Route::Threads { .. } => Current::Threads,
        Route::Deliveries => Current::Deliveries,
        Route::Home {
            channel: Some(id), ..
        } => Current::Channel(id.clone()),
        Route::Home { channel: None, .. } => ws::default_channel_id(view)
            .map_or(Current::Nothing, |id| Current::Channel(id.to_string())),
        _ => Current::Nothing,
    }
}

/// The agents listed under "Agents": with a filter every listed one that
/// matches, inactive ones too; else the first eight, or every active one
/// after "See all".
fn listed_agents<'a>(groups: &SidebarAgents<'a>, query: &str, all: bool) -> Vec<&'a Agent> {
    let mut pool: Vec<&Agent> = groups.shown.clone();
    if !query.trim().is_empty() {
        pool.extend(&groups.rest);
        pool.extend(&groups.inactive);
    } else if all {
        pool.extend(&groups.rest);
    }
    ws::filter_agents(&pool, query)
}

/// The face the row goes by: the faces slice is newer than the full read.
fn live_state<'a>(a: &'a Agent, live: Option<&'a ActivityView>) -> &'a str {
    live.and_then(|v| v.agents.iter().find(|x| x.key == a.key))
        .map(|x| x.activity.state.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(a.activity.state.as_str())
}

/// A main session's row shows its first channel where an agent's shows its role.
fn as_session(a: &Agent) -> Agent {
    let mut a = a.clone();
    a.role_line = a.channels.first().cloned();
    a.role_line_code = None;
    a
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// The sidebar's colours, read once per render.
#[derive(Clone, Copy)]
struct Ink {
    bg: Hsla,
    ink: Hsla,
    ink2: Hsla,
    hover: Hsla,
    line: Hsla,
    accent: Hsla,
    accent_ink: Hsla,
    accent_ink2: Hsla,
    amber_edge: Hsla,
    surface: Hsla,
    text: Hsla,
    link: Hsla,
    focus: Hsla,
}

impl Ink {
    fn of(theme: &Theme) -> Ink {
        Ink {
            bg: theme.c("sidebar"),
            ink: theme.c("sidebar-ink"),
            ink2: theme.c("sidebar-ink-2"),
            hover: theme.c("sidebar-hover"),
            line: theme.c("sidebar-line"),
            accent: theme.c("accent"),
            accent_ink: theme.c("accent-ink"),
            accent_ink2: theme.c("accent-ink-2"),
            amber_edge: theme.c("sidebar-amber-edge"),
            surface: theme.c("surface"),
            text: theme.c("ink"),
            link: theme.c("link"),
            focus: theme.c("focus"),
        }
    }
}

fn eid(s: String) -> ElementId {
    ElementId::Name(s.into())
}

/// The sidebar's width.
const WIDTH: f32 = 300.;

/// The focus ring on a sidebar row (F1): 2 px of `focus`, inset.
fn ring(ink: Ink) -> BoxShadow {
    BoxShadow {
        color: ink.focus,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(space::HAIR),
        inset: true,
    }
}

/// A sidebar row: 28 px, 14/400 in the sidebar's ink; the accent fill when
/// current (the one filled row, C2). Its text starts at the gutter.
fn nav_base(id: ElementId, current: bool, ink: Ink) -> gpui::Stateful<gpui::Div> {
    let focus = ring(ink);
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(space::MD))
        .w_full()
        .h(px(rows::NAV))
        .px(px(space::LG))
        .rounded(px(radius::BASE))
        .font_family(ui::SANS)
        .text_size(px(size::NAV))
        .line_height(px(leading::UI))
        .font_weight(weight::REGULAR)
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |s| s.shadow(vec![focus]))
        .when(current, |d| {
            d.bg(ink.accent)
                .text_color(ink.accent_ink)
                .font_weight(weight::STRONG)
        })
        .when(!current, |d| {
            d.text_color(ink.ink).hover(move |s| s.bg(ink.hover))
        })
}

/// A row's count at its end: plain `META` text, not a state (C3).
fn row_count(n: usize, current: bool, ink: Ink) -> AnyElement {
    ui::text(
        n.to_string(),
        size::META,
        weight::REGULAR,
        if current { ink.accent_ink2 } else { ink.ink2 },
    )
    .ml_auto()
    .flex_none()
    .into_any_element()
}

/// A destination row: Lobby, Threads, Deliveries.
fn nav_row(
    id: &str,
    icon: &str,
    label: SharedString,
    count: Option<usize>,
    current: bool,
    route: Route,
    ink: Ink,
) -> gpui::Stateful<gpui::Div> {
    let mark = if current { ink.accent_ink } else { ink.ink2 };
    nav_base(eid(format!("sb-{id}")), current, ink)
        .child(ui::icon(icon, icon_size::ROW, mark))
        .child(div().min_w_0().truncate().child(label))
        .children(count.map(|n| row_count(n, current, ink)))
        .on_click(move |_, _, cx| nav::navigate(route.clone(), cx))
}

/// A section label (T5): sentence case, `META` 12/700 in the second ink,
/// on a row of its own so a fold or "+" lines up with the rows below.
fn section(label: SharedString, ink: Ink) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(space::XS))
        .h(px(rows::NAV))
        .mt(px(space::LG))
        .px(px(space::LG))
        .font_family(ui::SANS)
        .text_size(px(size::META))
        .line_height(px(leading::META))
        .font_weight(weight::STRONG)
        .text_color(ink.ink2)
        .child(div().min_w_0().truncate().child(label))
}

/// A fold or "See all": a row in the second ink, with its chevron
/// (`Some(open)`) or without.
fn fold_row(
    id: &str,
    label: SharedString,
    chevron: Option<bool>,
    ink: Ink,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    nav_base(eid(format!("sb-fold-{id}")), false, ink)
        .text_color(ink.ink2)
        .children(chevron.map(|open| {
            ui::icon(
                if open {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                icon_size::ROW,
                ink.ink2,
            )
        }))
        .child(div().min_w_0().truncate().child(label))
        .on_click(on_click)
        .into_any_element()
}

/// A line of text in the list.
fn note(text: SharedString, ink: Ink) -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .flex_none()
        .px(px(space::LG))
        .py(px(space::XS))
        .font_family(ui::SANS)
        .text_size(px(size::UI))
        .line_height(px(leading::UI))
        .text_color(ink.ink2)
        .child(text)
}

/// `ChannelRow`: `#` or a room's bubble, the name, a warning, the unread
/// count; ⋯ offers "Mark as read" and the channel's actions. Unread is the
/// name at 700 and the count in a badge at the end (F2).
fn channel_row(c: &Channel, current: bool, ink: Ink, cx: &App) -> AnyElement {
    let id = c.id.clone();
    let mark = if current { ink.accent_ink } else { ink.ink2 };
    let glyph = if is_room(c) { "message-circle" } else { "hash" };
    let title = ws::channel_title(c);
    let route = ws::channel_route(&id);
    let unread = c.unread > 0;
    let warned = !c.warnings.is_empty();
    let mut el = nav_base(eid(format!("sb-ch-{id}")), current, ink)
        .when(unread, |d| d.font_weight(weight::STRONG))
        .child(ui::icon(glyph, icon_size::ROW, mark))
        .child(div().flex_1().min_w_0().truncate().child(id.clone()))
        .when(warned || unread, |d| {
            d.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(space::MD))
                    // On the accent fill every mark takes the fill's ink.
                    .when(warned, |d| {
                        d.child(ui::icon(
                            "triangle-alert",
                            icon_size::ROW,
                            if current {
                                ink.accent_ink
                            } else {
                                ink.amber_edge
                            },
                        ))
                    })
                    .when(unread, |d| {
                        d.child(ui::count_badge(c.unread, ink.accent, ink.accent_ink))
                    }),
            )
        })
        .on_click(move |_, _, cx| nav::navigate(route.clone(), cx));
    if !title.is_empty() {
        el = el.tooltip(tip(title.into()));
    }
    let read_id = id.clone();
    let on_read: RowRun = Rc::new(move |_, cx| {
        let channel = read_id.clone();
        Desk::get(cx)
            .update(cx, |d, cx| {
                d.post("read-channel", json!({ "channel": channel }), cx)
            })
            .detach();
    });
    let actions = crate::screens::rooms::channel_actions(c, cx);
    row_menu(
        eid(format!("sb-chm-{id}")),
        format!("#{id}").into(),
        Some(on_read),
        actions,
        el.into_any_element(),
        cx,
    )
}

/// The name with where it works on one line: the name keeps up to 60% of
/// the text column, the role line the rest. The 60% is in points: a
/// percentage width under truncation can be laid out against a zero-wide
/// column and stay "…".
fn inline_name(a: &Agent, idle: bool, ink: Ink, cx: &App) -> gpui::Div {
    // The text column: the sidebar less the list's and the row's insets,
    // the robot and its gap; an idle row also gives room to its timer.
    let inset = 2. * (space::MD + space::LG);
    let column = if idle {
        WIDTH - inset - avatar_size::STACK - space::MD - IDLE_TIMER
    } else {
        WIDTH - inset - avatar_size::SIDEBAR - space::MD
    };
    let role = a.role_line.as_ref().map(|_| ws::agent_role_line(a, cx));
    div()
        .flex()
        .items_baseline()
        .gap(px(space::SM))
        .min_w_0()
        .child(
            ui::text(
                crate::derive::agent_name(a, cx),
                size::NAV,
                weight::REGULAR,
                ink.ink,
            )
            .flex_none()
            .max_w(px(column * 0.6))
            .truncate(),
        )
        .children(role.map(|r| {
            ui::text(r, size::META, weight::REGULAR, ink.ink2)
                .flex_1()
                .min_w_0()
                .truncate()
        }))
}

/// The room an idle row keeps for its timer ("1 h 43 min").
const IDLE_TIMER: f32 = 56.;

/// `AgentRow`: the robot, the name with where it works, what it is doing
/// (44 px, a 28 px robot). One with nothing to do takes a single 28 px
/// line: a 20 px robot, the name and the time.
/// A session's state as the Lobby and the agent card say it (HRB-14): a dot
/// and one word, in place of how long it has run.
fn state_tag(state: crate::derive::state::State, ink: Ink, cx: &App) -> AnyElement {
    let dot = cx.global::<Theme>().c(state.tone());
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(space::XS))
        .child(div().size(px(7.)).rounded_full().bg(dot))
        .child(ui::text(
            state.word(cx),
            size::SMALL,
            weight::REGULAR,
            ink.ink2,
        ))
        .into_any_element()
}

fn agent_row(
    a: &Agent,
    idle: bool,
    state: Option<crate::derive::state::State>,
    ink: Ink,
    cx: &App,
) -> AnyElement {
    let key = a.key.clone();
    let avatar = if idle {
        avatar_size::STACK
    } else {
        avatar_size::SIDEBAR
    };
    let name = inline_name(a, idle, ink, cx);
    let status = robot::status_line(a)
        .color(ink.ink2)
        .long_color(ink.ink)
        .text_size(size::SMALL);
    let text = if idle {
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(space::MD))
            .child(div().flex().flex_1().min_w_0().child(name))
            .child(match state {
                Some(state) => state_tag(state, ink, cx),
                None => status.time_only().into_any_element(),
            })
    } else {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(name)
            .child(status)
    };
    let route = Route::direct(Some(key.clone()));
    let focus = ring(ink);
    let el = div()
        .id(eid(format!("sb-ag-{key}")))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(space::MD))
        .w_full()
        .h(px(if idle { rows::NAV } else { rows::AGENT }))
        .px(px(space::LG))
        .rounded(px(radius::BASE))
        .text_color(ink.ink)
        .cursor_pointer()
        .hover(move |s| s.bg(ink.hover))
        .tab_index(0)
        .focus_visible(move |s| s.shadow(vec![focus]))
        .child(
            robot::robot(crate::derive::robot_name(a).to_string(), avatar)
                .agent(a)
                .dot(true)
                .ring(Ring::Sidebar),
        )
        .child(text)
        .on_click(move |_, _, cx| nav::navigate(route.clone(), cx));
    let hide = ws::hide_action(a, cx);
    let action = hide.action;
    let menu = vec![RowAction::new(hide.label, move |_, cx| {
        let agent = key.clone();
        Desk::get(cx)
            .update(cx, |d, cx| d.post(action, json!({ "agent": agent }), cx))
            .detach();
    })];
    let row = row_menu(
        eid(format!("sb-agm-{}", a.key)),
        a.name.clone().into(),
        None,
        menu,
        el.into_any_element(),
        cx,
    );
    agent_hover(a, row)
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = window;
        let ink = Ink::of(cx.global::<Theme>());
        let desk = Desk::get(cx).read(cx);
        let now = desk.now_ms();
        let live = desk.activity.clone();
        let Some(view) = desk.view.clone() else {
            return div()
                .w(px(WIDTH))
                .h_full()
                .flex_none()
                .bg(ink.bg)
                .border_r_1()
                .border_color(ink.line)
                .into_any_element();
        };
        let current = current_of(Nav::route(cx), &view);
        let name: SharedString = ws::current_name(&view.workspaces).to_string().into();

        // The head: the workspace name opens the workspace menu.
        let head = div()
            .id("sb-ws-name")
            .group("sb-ws-name")
            .flex()
            .flex_none()
            .items_center()
            .h(px(rows::HEADER))
            .px(px(space::GUTTER))
            .cursor_pointer()
            .tooltip(tip(tv(cx, "home.menuOf", &[("name", &name)])))
            .on_click(|_, window, cx| open_workspace_menu(window, cx))
            .child(
                div()
                    .id("sb-ws-name-chip")
                    .flex()
                    .items_center()
                    .gap(px(space::SM))
                    .min_w_0()
                    .ml(px(-space::MD))
                    .px(px(space::MD))
                    .py(px(space::XS))
                    .rounded(px(radius::BASE))
                    .group_hover("sb-ws-name", move |s| s.bg(ink.hover))
                    .tab_index(0)
                    .focus_visible(move |s| s.shadow(vec![ring(ink)]))
                    // The head under it opens the menu too: a click on the
                    // name would open it and close it again.
                    .on_click(|_, window, cx| {
                        cx.stop_propagation();
                        open_workspace_menu(window, cx)
                    })
                    .child(ui::text(name.clone(), size::TITLE, weight::HEAVY, ink.ink).truncate())
                    .child(ui::icon("chevron-down", icon_size::ROW, ink.ink2)),
            );

        let mut list: Vec<AnyElement> = Vec::new();

        // Everything, Lobby, Threads, Deliveries.
        // Everything: what every session said in every workspace, the one
        // place to follow all of it.
        list.push(
            nav_row(
                "everything",
                "messages-square",
                t(cx, "home.everything"),
                None,
                current == Current::Everything,
                Route::Everything,
                ink,
            )
            .tooltip(tip(t(cx, "home.everythingHint")))
            .into_any_element(),
        );
        // Lobby: who is here, and the lobby room's unread posts, since this
        // row is the room's only door.
        let here = ws::lobby_here_count(&view);
        let lobby_unread = view
            .channel(crate::derive::rooms::LOBBY)
            .map_or(0, |c| c.unread);
        let on_lobby = current == Current::Lobby;
        list.push(
            nav_row(
                "lobby",
                "users",
                t(cx, "rooms.lobbyEntry"),
                (here > 0).then_some(here),
                on_lobby,
                Route::Lobby,
                ink,
            )
            .when(lobby_unread > 0, |d| {
                d.font_weight(weight::STRONG).child(
                    div().flex_none().ml(px(space::MD)).child(ui::count_badge(
                        lobby_unread,
                        ink.accent,
                        ink.accent_ink,
                    )),
                )
            })
            .into_any_element(),
        );
        list.push(
            nav_row(
                "threads",
                "message-square",
                t(cx, "home.threads"),
                None,
                current == Current::Threads,
                Route::Threads { thread: None },
                ink,
            )
            .into_any_element(),
        );
        list.push(
            nav_row(
                "deliveries",
                "package-check",
                t(cx, "home.deliveries"),
                Some(ws::pending_count(&view)),
                current == Current::Deliveries,
                Route::Deliveries,
                ink,
            )
            .tooltip(tip(t(cx, "deliveries.hint")))
            .into_any_element(),
        );

        // Projects: each repository's own channel (`#`, made by harbard,
        // archive only), the quiet ones folded, then the archived ones.
        // Rooms: the conversations that belong to no repository, the
        // built-in ones and the operator's, with their own "+". The lobby
        // room is not listed: the Lobby entry above is its only door.
        let is_current = |id: &str| matches!(&current, Current::Channel(c) if c == id);
        let channels = ws::sidebar_channels(&view);
        let rooms = sidebar_rooms(&view);
        let (archived_rooms, archived_projects): (Vec<&Channel>, Vec<&Channel>) =
            rooms.archived.iter().partition(|c| is_room(c));
        list.push(section(t(cx, "home.channels"), ink).into_any_element());
        if channels.shown.is_empty() && channels.more.is_empty() {
            // A sentence: it wraps inside the sidebar instead of running past it.
            list.push(
                note(SharedString::default(), ink)
                    .child(div().w_full().child(t(cx, "home.noProjectChannels")))
                    .into_any_element(),
            );
        }
        for c in &channels.shown {
            list.push(channel_row(c, is_current(&c.id), ink, cx));
        }
        if !channels.more.is_empty() {
            let label = tv(
                cx,
                "home.moreChannels",
                &[("count", &channels.more.len().to_string())],
            );
            list.push(fold_row(
                "more-channels",
                label,
                Some(self.more_channels),
                ink,
                self.flip(|s| &mut s.more_channels, cx),
            ));
            if self.more_channels {
                for c in &channels.more {
                    list.push(channel_row(c, is_current(&c.id), ink, cx));
                }
            }
        }
        if !archived_projects.is_empty() {
            let label = tv(
                cx,
                "rooms.archivedCount",
                &[("count", &archived_projects.len().to_string())],
            );
            list.push(fold_row(
                "archived-projects",
                label,
                Some(self.archived_projects),
                ink,
                self.flip(|s| &mut s.archived_projects, cx),
            ));
            if self.archived_projects {
                for c in &archived_projects {
                    list.push(channel_row(c, is_current(&c.id), ink, cx));
                }
            }
        }

        list.push(
            section(t(cx, "rooms.sectionRooms"), ink)
                .justify_between()
                .child(
                    div()
                        .id("sb-create-room")
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(control::SM))
                        .mr(px(-space::LG))
                        .rounded(px(radius::BASE))
                        .cursor_pointer()
                        .hover(move |s| s.bg(ink.hover))
                        .tab_index(0)
                        .focus_visible(move |s| s.shadow(vec![ring(ink)]))
                        .child(ui::icon("plus", icon_size::ROW, ink.ink2))
                        .tooltip(tip(t(cx, "home.addChannelTip")))
                        .on_click(|_, window, cx| {
                            crate::screens::rooms::open_create_room(window, cx)
                        }),
                )
                .into_any_element(),
        );
        let listed: Vec<_> = rooms
            .rooms
            .iter()
            .filter(|c| c.id != crate::derive::rooms::LOBBY)
            .collect();
        // A built-in room nobody has said anything in folds away (UI audit
        // F8): by its own notice it wakes nobody, so it only adds a name.
        let silent = |c: &Channel| {
            crate::derive::rooms::is_built_in(&c.id)
                && !is_current(&c.id)
                && !view.messages.iter().any(|m| m.channels.contains(&c.id))
        };
        let (quiet, spoken): (
            Vec<&&std::borrow::Cow<Channel>>,
            Vec<&&std::borrow::Cow<Channel>>,
        ) = listed.iter().partition(|c| silent(c));
        for c in &spoken {
            list.push(channel_row(c, is_current(&c.id), ink, cx));
        }
        if !quiet.is_empty() {
            let label = tv(cx, "home.moreRooms", &[("count", &quiet.len().to_string())]);
            list.push(fold_row(
                "more-rooms",
                label,
                Some(self.more_rooms),
                ink,
                self.flip(|s| &mut s.more_rooms, cx),
            ));
            if self.more_rooms {
                for c in &quiet {
                    list.push(channel_row(c, false, ink, cx));
                }
            }
        }
        if listed.is_empty() {
            list.push(
                nav_base(eid("sb-add-room".into()), false, ink)
                    .text_color(ink.ink2)
                    .child(ui::icon("plus", icon_size::ROW, ink.ink2))
                    .child(div().min_w_0().truncate().child(t(cx, "home.addChannel")))
                    .on_click(|_, window, cx| crate::screens::rooms::open_create_room(window, cx))
                    .into_any_element(),
            );
        }
        if !archived_rooms.is_empty() {
            let label = tv(
                cx,
                "rooms.archivedCount",
                &[("count", &archived_rooms.len().to_string())],
            );
            list.push(fold_row(
                "archived",
                label,
                Some(self.archived),
                ink,
                self.flip(|s| &mut s.archived, cx),
            ));
            if self.archived {
                for c in &archived_rooms {
                    list.push(channel_row(c, is_current(&c.id), ink, cx));
                }
            }
        }

        // Main sessions.
        let groups = ws::sidebar_agents(&view, now);
        let idle = |a: &Agent| live_state(a, live.as_deref()) == "normal";
        if !groups.sessions.is_empty() {
            list.push(
                section(t(cx, "home.mainSessions"), ink)
                    .id("sb-sessions")
                    .tooltip(tip(t(cx, "home.mainSessionsHint")))
                    .into_any_element(),
            );
            for a in &groups.sessions {
                let s = as_session(a);
                let state = view
                    .lobby
                    .iter()
                    .find(|l| l.key == a.key)
                    .map(|l| crate::derive::state::State::of(l.reach.as_deref(), &l.presence));
                list.push(agent_row(&s, idle(a), state, ink, cx));
            }
        }

        // Agents: folded on the desk.
        let folded = self.agents_folded;
        list.push(
            section(t(cx, "home.agents"), ink)
                .id("sb-agents-fold")
                .rounded(px(radius::BASE))
                .cursor_pointer()
                .hover(move |s| s.bg(ink.hover))
                .tab_index(0)
                .focus_visible(move |s| s.shadow(vec![ring(ink)]))
                .child(div().ml_auto().child(ui::icon(
                    if folded {
                        "chevron-right"
                    } else {
                        "chevron-down"
                    },
                    icon_size::ROW,
                    ink.ink2,
                )))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_agents(cx)))
                .into_any_element(),
        );
        if !folded {
            let query = self.query.trim().to_string();
            if groups.listed() > ws::FILTER_FROM || !self.query.is_empty() {
                list.push(
                    div()
                        .flex_none()
                        .pb(px(space::XS))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .h(px(control::SM))
                                .rounded(px(radius::BASE))
                                .border_1()
                                .border_color(ink.line)
                                .bg(ink.surface)
                                .text_color(ink.text)
                                .text_size(px(size::UI))
                                .child(
                                    Input::new(&self.filter)
                                        .appearance(false)
                                        .px(px(space::LG))
                                        .py_0()
                                        .h_full()
                                        .text_size(px(size::UI)),
                                ),
                        )
                        .into_any_element(),
                );
            }
            let agents = listed_agents(&groups, &self.query, self.see_all);
            if agents.is_empty() {
                let el = if query.is_empty() {
                    note(t(cx, groups.empty_note_key()), ink)
                        .children(super::header::work_elsewhere(&view.workspaces, " ", cx))
                } else {
                    note(tv(cx, "home.noAgentMatches", &[("query", &query)]), ink)
                };
                list.push(el.into_any_element());
            }
            for a in &agents {
                list.push(agent_row(a, idle(a), None, ink, cx));
            }
            if !groups.rest.is_empty() && query.is_empty() {
                let label = if self.see_all {
                    t(cx, "home.seeLess")
                } else {
                    tv(
                        cx,
                        "home.seeAll",
                        &[(
                            "count",
                            &(groups.shown.len() + groups.rest.len()).to_string(),
                        )],
                    )
                };
                list.push(fold_row(
                    "see-all",
                    label,
                    None,
                    ink,
                    self.flip(|s| &mut s.see_all, cx),
                ));
            }
            if !groups.inactive.is_empty() && query.is_empty() {
                let label = tv(
                    cx,
                    "home.inactiveCount",
                    &[("count", &groups.inactive.len().to_string())],
                );
                list.push(fold_row(
                    "inactive",
                    label,
                    Some(self.inactive),
                    ink,
                    self.flip(|s| &mut s.inactive, cx),
                ));
                if self.inactive {
                    for a in &groups.inactive {
                        list.push(agent_row(a, idle(a), None, ink, cx));
                    }
                }
            }
            list.extend(self.hidden_group(&view, ink, cx));
        }

        // Temporary sessions.
        let temporary = ws::temporary_agents(&view);
        if !temporary.is_empty() && !folded {
            let label = tv(
                cx,
                "home.temporarySessions",
                &[("count", &temporary.len().to_string())],
            );
            list.push(fold_row(
                "temporary",
                label,
                None,
                ink,
                self.flip(|s| &mut s.temporary, cx),
            ));
            if self.temporary {
                for a in &temporary {
                    list.push(agent_row(a, idle(a), None, ink, cx));
                }
            }
        }

        let scroll = div()
            .id("sb-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap(px(space::HAIR))
            .pt(px(space::XS))
            .px(px(space::MD))
            .pb(px(space::LG))
            .children(list);

        div()
            .w(px(WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(ink.bg)
            .border_r_1()
            .border_color(ink.line)
            .font_family(ui::SANS)
            .child(head)
            .child(scroll)
            .child(self.more_tools(ink, cx))
            .into_any_element()
    }
}

impl Sidebar {
    /// `HiddenGroup`: "Hidden (n)" folded; open, each with "Show", and "Show all".
    fn hidden_group(
        &self,
        view: &WorkspaceView,
        ink: Ink,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let hidden = ws::hidden_agents(view);
        if hidden.is_empty() {
            return Vec::new();
        }
        let label = tv(
            cx,
            "shell.hiddenCount",
            &[("count", &hidden.len().to_string())],
        );
        let mut out = vec![fold_row(
            "hidden",
            label,
            Some(self.hidden),
            ink,
            self.flip(|s| &mut s.hidden, cx),
        )];
        if !self.hidden {
            return out;
        }
        let show = t(cx, "shell.show");
        // A quiet text button the height of a chip.
        let button = move |id: ElementId, label: SharedString| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .h(px(leading::UI))
                .px(px(space::SM))
                .rounded(px(radius::SM))
                .font_family(ui::SANS)
                .text_size(px(size::META))
                .line_height(px(leading::META))
                .font_weight(weight::STRONG)
                .text_color(ink.ink)
                .cursor_pointer()
                .hover(move |s| s.bg(ink.hover))
                .tab_index(0)
                .focus_visible(move |s| s.shadow(vec![ring(ink)]))
                .child(label)
        };
        let mut rows = div().flex().flex_col().flex_none().gap(px(space::HAIR));
        for a in hidden {
            let key = a.key.clone();
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .h(px(rows::NAV))
                    .px(px(space::LG))
                    .child(
                        robot::robot(crate::derive::robot_name(a).to_string(), avatar_size::STACK)
                            .agent(a),
                    )
                    .child(
                        ui::text(a.name.clone(), size::NAV, weight::REGULAR, ink.ink2)
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                    )
                    .child(
                        button(eid(format!("sb-show-{key}")), show.clone())
                            .tooltip(tip(tv(cx, "shell.showAgent", &[("name", &a.name)])))
                            .on_click(move |_, _, cx| {
                                let agent = key.clone();
                                Desk::get(cx)
                                    .update(cx, |d, cx| {
                                        d.post("show-agent", json!({ "agent": agent }), cx)
                                    })
                                    .detach();
                            }),
                    ),
            );
        }
        rows = rows.child(
            div()
                .flex()
                .items_center()
                .h(px(rows::NAV))
                .px(px(space::SM))
                .child(
                    button("sb-show-all".into(), t(cx, "shell.showAll")).on_click(|_, _, cx| {
                        Desk::get(cx)
                            .update(cx, |d, cx| d.post("show-all-agents", json!({}), cx))
                            .detach();
                    }),
                ),
        );
        out.push(rows.into_any_element());
        out
    }

    /// `MoreTools`: pinned at the foot; its list opens upwards.
    fn more_tools(&self, ink: Ink, cx: &mut Context<Self>) -> AnyElement {
        let open = self.more_tools;
        let button = nav_base("sb-more".into(), false, ink)
            .child(ui::icon("layout-grid", icon_size::ROW, ink.ink2))
            .child(t(cx, "shell.moreTools"))
            .child(div().ml_auto().child(more_chevron(open, ink.ink2, cx)))
            .on_click(self.flip(|s| &mut s.more_tools, cx));

        let mut foot = div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .p(px(space::MD))
            .border_t_1()
            .border_color(ink.line);
        if open {
            type Go = fn(&mut Window, &mut App);
            let tools: [(&str, &str, SharedString, SharedString, Go); 4] = [
                (
                    "strip",
                    "monitor-play",
                    "Strip".into(),
                    t(cx, "workspace.toolStripDescription"),
                    |w, cx| open_strip(w, cx),
                ),
                (
                    "history",
                    "rotate-ccw-clock",
                    t(cx, "workspace.toolHistoryTitle"),
                    t(cx, "workspace.toolHistoryDescription"),
                    |_, cx| {
                        nav::navigate(
                            Route::History {
                                channel: None,
                                q: String::new(),
                            },
                            cx,
                        )
                    },
                ),
                // Retro lived as a band inside Activity (UI audit F11).
                (
                    "retro",
                    "lightbulb",
                    "Retro".into(),
                    t(cx, "workspace.toolRetroDescription"),
                    |_, cx| nav::navigate(Route::Retro, cx),
                ),
                (
                    "setup",
                    "plug",
                    t(cx, "workspace.toolSetupTitle"),
                    t(cx, "workspace.toolSetupDescription"),
                    |_, cx| nav::navigate(Route::Setup, cx),
                ),
            ];
            // A menu over its button (UI audit F13): it no longer pushes the
            // sidebar up nor sits on Main sessions as if it were a section.
            let theme = cx.global::<Theme>().clone();
            let mut items = div()
                .id("sb-more-menu")
                .absolute()
                .left(px(space::MD))
                .right(px(space::MD))
                .bottom_full()
                .mb(px(space::XS))
                .flex()
                .flex_col()
                .gap(px(space::HAIR))
                .p(px(space::XS))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(ink.line)
                .bg(theme.c("surface-2"))
                .shadow_lg()
                .occlude();
            for (id, icon, title, desc, go) in tools {
                let close = cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.more_tools = false;
                    cx.notify();
                });
                items = items.child(
                    div()
                        .id(eid(format!("sb-tool-{id}")))
                        .flex()
                        .items_start()
                        .gap(px(space::MD))
                        .px(px(space::LG))
                        .py(px(space::MD))
                        .rounded(px(radius::BASE))
                        .cursor_pointer()
                        .hover(move |s| s.bg(ink.hover))
                        .tab_index(0)
                        .focus_visible(move |s| s.shadow(vec![ring(ink)]))
                        // The icon sits on the title's line.
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .h(px(leading::UI))
                                .child(ui::icon(icon, icon_size::ROW, ink.ink2)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(ui::text(title, size::UI, weight::STRONG, ink.ink))
                                .child(ui::text(desc, size::SMALL, weight::REGULAR, ink.ink2)),
                        )
                        .on_click(move |ev, window, cx| {
                            close(ev, window, cx);
                            go(window, cx);
                        }),
                );
            }
            foot = foot.child(items);
        }
        foot.child(button).into_any_element()
    }
}

/// `.hb-more-chevron`: one chevron that turns a quarter to point down
/// while the list is open, in 120 ms (§3.1); reduced motion shows it turned.
fn more_chevron(open: bool, ink: Hsla, cx: &App) -> AnyElement {
    let turn = |t: f32| Transformation::rotate(radians(std::f32::consts::FRAC_PI_2 * t));
    let icon = ui::icon("chevron-right", icon_size::ROW, ink);
    if crate::robot::clock::reduced(cx) {
        return icon
            .with_transformation(turn(if open { 1. } else { 0. }))
            .into_any_element();
    }
    let id = if open { "sb-more-open" } else { "sb-more-shut" };
    icon.with_animation(
        id,
        Animation::new(CHEVRON_TURN).with_easing(ease_out_quint()),
        move |icon, t| icon.with_transformation(turn(if open { t } else { 1. - t })),
    )
    .into_any_element()
}

/// The console's `transition: transform 120ms`.
const CHEVRON_TURN: std::time::Duration = std::time::Duration::from_millis(120);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::derive::workspace::fixtures::{MIN, NOW, agent, channel, face, view};
    use crate::model::Channel;

    fn keys(list: &[&Agent]) -> Vec<String> {
        list.iter().map(|a| a.key.clone()).collect()
    }

    fn project(id: &str) -> Channel {
        Channel {
            repo: format!("/tmp/{id}"),
            ..channel(id)
        }
    }

    #[test]
    fn home_marks_the_default_channel_and_a_channel_route_its_own() {
        let mut v = view(vec![], vec![]);
        v.channels = vec![
            Channel {
                kind: Some("room".into()),
                ..channel("commons")
            },
            project("orchard"),
            project("harbor"),
        ];
        assert_eq!(
            current_of(&Route::home(), &v),
            Current::Channel("orchard".into())
        );
        assert_eq!(
            current_of(&Route::channel("harbor"), &v),
            Current::Channel("harbor".into())
        );
        assert_eq!(current_of(&Route::channel("lobby"), &v), Current::Lobby);
        assert_eq!(
            current_of(
                &Route::Threads {
                    thread: Some("m1".into())
                },
                &v
            ),
            Current::Threads
        );
        assert_eq!(current_of(&Route::Deliveries, &v), Current::Deliveries);
        assert_eq!(current_of(&Route::direct(None), &v), Current::Nothing);
    }

    #[test]
    fn home_without_a_project_channel_marks_nothing() {
        let v = view(vec![], vec![]);
        assert_eq!(current_of(&Route::home(), &v), Current::Nothing);
    }

    #[test]
    fn the_list_shows_eight_then_all_and_a_filter_searches_inactive_ones_too() {
        let mut agents: Vec<Agent> = (0..10)
            .map(|i| {
                let mut a = agent(&format!("a{i}"), &format!("Agent {i}"));
                a.last_action_ms = Some(NOW - i as u64 * 1000);
                a
            })
            .collect();
        let mut old = agent("old", "Dormant Dora");
        old.activity = face("normal", None);
        old.last_action_ms = Some(NOW - 60 * MIN);
        agents.push(old);
        let v = view(agents, vec![]);
        let groups = ws::sidebar_agents(&v, NOW);
        assert_eq!(groups.inactive.len(), 1);
        assert_eq!(listed_agents(&groups, "", false).len(), 8);
        assert_eq!(listed_agents(&groups, "", true).len(), 10);
        assert_eq!(keys(&listed_agents(&groups, "dora", false)), vec!["old"]);
        assert_eq!(
            keys(&listed_agents(&groups, "  agent 9 ", false)),
            vec!["a9"]
        );
    }

    #[test]
    fn a_session_row_shows_its_first_channel() {
        let mut a = agent("s1", "Adrian");
        a.channels = vec!["harbard".into(), "memories".into()];
        a.role_line = Some("lead".into());
        a.role_line_code = Some("role.lead".into());
        let s = as_session(&a);
        assert_eq!(s.role_line.as_deref(), Some("harbard"));
        assert_eq!(s.role_line_code, None);
    }

    #[test]
    fn the_faces_slice_decides_whether_a_row_is_idle() {
        let mut a = agent("a1", "Ann");
        a.activity = face("running", None);
        assert_eq!(live_state(&a, None), "running");
        let mut live = ActivityView::default();
        live.agents.push(crate::model::AgentActivity {
            key: "a1".into(),
            activity: face("normal", None),
            ..Default::default()
        });
        assert_eq!(live_state(&a, Some(&live)), "normal");
    }
}
