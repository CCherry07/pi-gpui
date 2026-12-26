//! Session-scoped multi-tab state machine for the right Inspector workbench,
//! main-session navigation history, and the `SessionInfo` runtime inspector view.
//!
//! All tabs are on-demand and closable; tabs deduplicate by semantic identity
//! and fall back cleanly to neighbors (right, then left, then `None`) when closed.

use std::path::{Path, PathBuf};

use gpui::{AnyElement, App, ElementId, EntityId, FontWeight, SharedString, div, prelude::*, px};

use crate::chat::ChatStatus;
use crate::sessions;
use crate::ui::prelude::*;

/// Every on-demand tab hosted inside the right-hand Inspector workbench.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum InspectorTab {
    Files,
    Changes,
    File(PathBuf),
    TurnReview {
        id: u64,
        paths: Vec<PathBuf>,
        prompt: Option<String>,
    },
    Terminal(u64),
    Sidecar(u64),
    SessionInfo,
}

impl InspectorTab {
    /// Stable GPUI element ID prefix for tab chips, drag previews, and drop slots.
    pub fn element_id(&self, part: &str) -> SharedString {
        match self {
            InspectorTab::Files => format!("{part}:files"),
            InspectorTab::Changes => format!("{part}:changes"),
            InspectorTab::File(path) => format!("{part}:file:{}", path.display()),
            InspectorTab::TurnReview { id, .. } => format!("{part}:turn-review:{id}"),
            InspectorTab::Terminal(id) => format!("{part}:terminal:{id}"),
            InspectorTab::Sidecar(id) => format!("{part}:sidecar:{id}"),
            InspectorTab::SessionInfo => format!("{part}:session-info"),
        }
        .into()
    }

    /// Tabs that benefit from extra horizontal reading room when opened.
    pub fn prefers_wide_pane(&self) -> bool {
        matches!(
            self,
            InspectorTab::Changes | InspectorTab::TurnReview { .. } | InspectorTab::File(_)
        )
    }

    pub fn terminal_id(&self) -> Option<u64> {
        match self {
            InspectorTab::Terminal(id) => Some(*id),
            _ => None,
        }
    }

    pub fn sidecar_id(&self) -> Option<u64> {
        match self {
            InspectorTab::Sidecar(id) => Some(*id),
            _ => None,
        }
    }

    pub fn file_path(&self) -> Option<&Path> {
        match self {
            InspectorTab::File(path) => Some(path.as_path()),
            _ => None,
        }
    }

    /// Semantic identity check used for deduplication when opening tabs.
    /// `TurnReview` deduplicates by its normalized set of paths rather than its
    /// instance `id` so clicking `[Review]` on the same turn re-focuses it.
    pub fn same_identity(&self, other: &Self) -> bool {
        match (self, other) {
            (
                InspectorTab::TurnReview { paths: a, .. },
                InspectorTab::TurnReview { paths: b, .. },
            ) => a == b,
            _ => self == other,
        }
    }
}

/// Session-scoped ordered list of open Inspector tabs and the active selection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InspectorWorkspace {
    open_tabs: Vec<InspectorTab>,
    active_tab: Option<InspectorTab>,
}

impl InspectorWorkspace {
    pub fn tabs(&self) -> &[InspectorTab] {
        &self.open_tabs
    }

    pub fn active(&self) -> Option<&InspectorTab> {
        self.active_tab.as_ref()
    }

    pub fn is_empty(&self) -> bool {
        self.open_tabs.is_empty()
    }

    pub fn tabs_to_right_count(&self, anchor: &InspectorTab) -> usize {
        self.open_tabs
            .iter()
            .position(|tab| tab == anchor)
            .map(|idx| self.open_tabs.len().saturating_sub(idx + 1))
            .unwrap_or(0)
    }

    /// Opens `tab` (reusing an existing tab with the same semantic identity)
    /// and makes it active. Returns `(effective_tab, was_inserted)`.
    pub fn open(&mut self, tab: InspectorTab) -> (InspectorTab, bool) {
        if let Some(existing) = self.open_tabs.iter().find(|t| t.same_identity(&tab)).cloned() {
            self.active_tab = Some(existing.clone());
            return (existing, false);
        }
        self.open_tabs.push(tab.clone());
        self.active_tab = Some(tab.clone());
        (tab, true)
    }

    /// Closes `tab` and falls back to its right neighbor, then left neighbor,
    /// then `None`. Returns the removed tab if it was open.
    pub fn close(&mut self, tab: &InspectorTab) -> Option<InspectorTab> {
        let index = self.open_tabs.iter().position(|t| t == tab)?;
        let was_active = self.active_tab.as_ref() == Some(tab);
        let removed = self.open_tabs.remove(index);
        if was_active {
            let next = self
                .open_tabs
                .get(index)
                .or_else(|| index.checked_sub(1).and_then(|i| self.open_tabs.get(i)))
                .cloned();
            self.active_tab = next;
        }
        Some(removed)
    }

    /// Closes every tab except `keep`, returning all removed tabs for cleanup.
    pub fn close_others(&mut self, keep: &InspectorTab) -> Vec<InspectorTab> {
        if !self.open_tabs.contains(keep) {
            return Vec::new();
        }
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(1);
        for tab in self.open_tabs.drain(..) {
            if &tab == keep {
                kept.push(tab);
            } else {
                removed.push(tab);
            }
        }
        self.open_tabs = kept;
        self.active_tab = self.open_tabs.first().cloned();
        removed
    }

    /// Closes every tab positioned after `anchor`, returning removed tabs.
    pub fn close_to_right(&mut self, anchor: &InspectorTab) -> Vec<InspectorTab> {
        let Some(index) = self.open_tabs.iter().position(|t| t == anchor) else {
            return Vec::new();
        };
        if index + 1 >= self.open_tabs.len() {
            return Vec::new();
        }
        let removed: Vec<InspectorTab> = self.open_tabs.drain((index + 1)..).collect();
        if self
            .active_tab
            .as_ref()
            .is_some_and(|active| !self.open_tabs.contains(active))
        {
            self.active_tab = Some(anchor.clone());
        }
        removed
    }

    /// Closes every open tab, returning all removed tabs for cleanup.
    pub fn close_all(&mut self) -> Vec<InspectorTab> {
        self.active_tab = None;
        std::mem::take(&mut self.open_tabs)
    }

    /// Moves `source` to `target`'s position (or to the end when `target` is `None`).
    pub fn move_tab(&mut self, source: &InspectorTab, target: Option<&InspectorTab>) -> bool {
        let Some(from) = self.open_tabs.iter().position(|t| t == source) else {
            return false;
        };
        let to = match target {
            Some(target) => {
                let Some(pos) = self.open_tabs.iter().position(|t| t == target) else {
                    return false;
                };
                pos
            }
            None => self.open_tabs.len().saturating_sub(1),
        };
        if from == to {
            return false;
        }
        let item = self.open_tabs.remove(from);
        self.open_tabs.insert(to, item);
        true
    }

    /// Selects the 0-based tab index (`⌘1`–`⌘9`).
    pub fn select_index(&mut self, index: usize) -> Option<InspectorTab> {
        let target = self.open_tabs.get(index)?.clone();
        self.active_tab = Some(target.clone());
        Some(target)
    }

    /// Cycles left (`delta < 0`) or right (`delta > 0`) with wrap-around (`⇧⌘[` / `⇧⌘]`).
    pub fn cycle(&mut self, delta: isize) -> Option<InspectorTab> {
        let len = self.open_tabs.len();
        if len <= 1 {
            return self.active_tab.clone();
        }
        let current = self
            .active_tab
            .as_ref()
            .and_then(|active| self.open_tabs.iter().position(|t| t == active))
            .unwrap_or(0);
        let step = if delta < 0 { len - 1 } else { 1 };
        let next = (current + step) % len;
        let target = self.open_tabs[next].clone();
        self.active_tab = Some(target.clone());
        Some(target)
    }
}

/// Linear back/forward navigation history over opened chat sessions (`⌘[` / `⌘]`).
#[derive(Clone, Debug, Default)]
pub struct SessionHistory {
    entries: Vec<EntityId>,
    cursor: Option<usize>,
}

impl SessionHistory {
    pub fn visit(&mut self, id: EntityId) {
        if let Some(cursor) = self.cursor {
            if self.entries.get(cursor) == Some(&id) {
                return;
            }
            self.entries.truncate(cursor + 1);
        }
        self.entries.push(id);
        self.cursor = Some(self.entries.len() - 1);
    }

    pub fn can_go_back(&self) -> bool {
        self.cursor.is_some_and(|c| c > 0)
    }

    pub fn can_go_forward(&self) -> bool {
        self.cursor
            .is_some_and(|c| c + 1 < self.entries.len())
    }

    pub fn back(&mut self) -> Option<EntityId> {
        let cursor = self.cursor?;
        if cursor == 0 {
            return None;
        }
        let next = cursor - 1;
        self.cursor = Some(next);
        self.entries.get(next).copied()
    }

    pub fn forward(&mut self) -> Option<EntityId> {
        let cursor = self.cursor?;
        if cursor + 1 >= self.entries.len() {
            return None;
        }
        let next = cursor + 1;
        self.cursor = Some(next);
        self.entries.get(next).copied()
    }

    /// Removes a closed session from history and collapses adjacent duplicates.
    pub fn remove(&mut self, id: EntityId) {
        let Some(old_cursor) = self.cursor else {
            self.entries.retain(|entry| *entry != id);
            return;
        };
        let mut new_entries: Vec<EntityId> = Vec::with_capacity(self.entries.len());
        let mut new_cursor: Option<usize> = None;
        for (idx, &entry) in self.entries.iter().enumerate() {
            if entry == id {
                continue;
            }
            if new_entries.last() == Some(&entry) {
                if idx == old_cursor {
                    new_cursor = Some(new_entries.len() - 1);
                }
                continue;
            }
            new_entries.push(entry);
            if idx <= old_cursor {
                new_cursor = Some(new_entries.len() - 1);
            }
        }
        self.entries = new_entries;
        self.cursor = if self.entries.is_empty() {
            None
        } else {
            Some(new_cursor.unwrap_or(0).min(self.entries.len() - 1))
        };
    }
}

/// Active sub-section inside the `SessionInfo` Inspector tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionInfoSection {
    #[default]
    Overview,
    Commands,
    Runtime,
}

impl SessionInfoSection {
    pub const ALL: [SessionInfoSection; 3] = [
        SessionInfoSection::Overview,
        SessionInfoSection::Commands,
        SessionInfoSection::Runtime,
    ];

    pub fn id(self) -> &'static str {
        match self {
            SessionInfoSection::Overview => "overview",
            SessionInfoSection::Commands => "commands",
            SessionInfoSection::Runtime => "runtime",
        }
    }

    pub fn title(self) -> String {
        match self {
            SessionInfoSection::Overview => t!("session-info-overview"),
            SessionInfoSection::Commands => t!("session-info-commands"),
            SessionInfoSection::Runtime => t!("session-info-runtime"),
        }
    }
}

/// Read-only snapshot of a session's runtime state rendered inside `InspectorTab::SessionInfo`.
#[derive(Clone, Debug)]
pub struct SessionInfoSnapshot {
    pub title: String,
    pub workspace: PathBuf,
    pub session_file: Option<PathBuf>,
    pub status: ChatStatus,
    pub model_label: String,
    pub thinking_level: Option<String>,
    pub permission_label: String,
    pub pending_permissions: usize,
    pub context_tokens: Option<u64>,
    pub context_window: Option<u64>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub cost: f64,
    pub budget_categories: Vec<(String, u64)>,
    pub turns: usize,
    pub messages: usize,
    pub tool_calls: usize,
    pub capabilities: Vec<(&'static str, bool)>,
    pub commands: Vec<SessionCommandInfo>,
}

#[derive(Clone, Debug)]
pub struct SessionCommandInfo {
    pub name: String,
    pub description: String,
    pub is_skill: bool,
}

fn format_compact_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn info_row(label: impl Into<SharedString>, value: impl Into<SharedString>) -> AnyElement {
    h_flex()
        .w_full()
        .justify_between()
        .gap(px(10.))
        .child(
            Label::new(label.into())
                .size(LabelSize::XSmall)
                .color(Color::Muted),
        )
        .child(
            div().min_w(px(0.)).child(
                Label::new(value.into())
                    .size(LabelSize::XSmall)
                    .weight(FontWeight::MEDIUM)
                    .truncate(),
            ),
        )
        .into_any_element()
}

/// Renders the `SessionInfo` Inspector tab body using `gpuicn` cards and badges.
pub fn render_session_info(
    snapshot: &SessionInfoSnapshot,
    section: SessionInfoSection,
    on_select: impl Fn(SessionInfoSection, &mut gpui::Window, &mut App) + Clone + 'static,
    cx: &App,
) -> AnyElement {
    use gpuicn::badge::{Badge, BadgeVariant};
    use gpuicn::theme::primitives::surface;
    use gpuicn::toggle_group::{ToggleGroup, ToggleGroupItem};

    let ui = cx.ui_theme();
    let colors = cx.theme().colors.clone();

    let mut group = ToggleGroup::new("session-info-sections")
        .segmented(true)
        .value([section.id().to_string()]);
    for item in SessionInfoSection::ALL {
        let title = item.title();
        group = group.item(
            ToggleGroupItem::new(
                ElementId::Name(format!("si-sec-{}", item.id()).into()),
                item.id(),
            )
            .aria_label(title.clone())
            .child(title),
        );
    }
    let group = group.on_change(move |picked, window, cx| {
        if let Some(first) = picked.first()
            && let Some(chosen) = SessionInfoSection::ALL
                .into_iter()
                .find(|sec| sec.id() == first.as_str())
        {
            on_select(chosen, window, cx);
        }
    });

    let status_badge = match snapshot.status {
        ChatStatus::Busy => Badge::new(t!("titlebar-working")).variant(BadgeVariant::Default),
        ChatStatus::Ready => Badge::new(t!("titlebar-ready")).variant(BadgeVariant::Secondary),
        ChatStatus::Stopped => {
            Badge::new(t!("titlebar-stopped")).variant(BadgeVariant::Destructive)
        }
    };

    let body: AnyElement = match section {
        SessionInfoSection::Overview => {
            let mut summary_card = surface::card(
                v_flex().w_full().p(px(12.)).gap(px(8.)),
                ui,
            )
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div().flex_1().min_w(px(0.)).child(
                            Label::new(snapshot.title.clone())
                                .size(LabelSize::Small)
                                .weight(FontWeight::SEMIBOLD)
                                .truncate(),
                        ),
                    )
                    .child(status_badge),
            )
            .child(info_row(t!("session-info-model"), snapshot.model_label.clone()));

            if let Some(thinking) = &snapshot.thinking_level {
                summary_card = summary_card.child(info_row(
                    t!("session-info-thinking"),
                    thinking.clone(),
                ));
            }
            summary_card = summary_card
                .child(info_row(
                    t!("session-info-permission"),
                    if snapshot.pending_permissions > 0 {
                        format!(
                            "{} ({})",
                            snapshot.permission_label,
                            t!(
                                "titlebar-approval-waiting",
                                count = snapshot.pending_permissions
                            )
                        )
                    } else {
                        snapshot.permission_label.clone()
                    },
                ))
                .child(info_row(
                    t!("session-info-workspace"),
                    sessions::display_path(&snapshot.workspace),
                ))
                .child(info_row(
                    t!("session-info-session-file"),
                    snapshot
                        .session_file
                        .as_deref()
                        .map(sessions::display_path)
                        .unwrap_or_else(|| t!("session-info-ephemeral")),
                ));

            let context_card = {
                let mut card = surface::card(
                    v_flex().w_full().p(px(12.)).gap(px(8.)),
                    ui,
                )
                .child(
                    Label::new(t!("session-info-context"))
                        .size(LabelSize::XSmall)
                        .weight(FontWeight::SEMIBOLD)
                        .color(Color::Muted),
                );

                if let (Some(used), Some(window)) =
                    (snapshot.context_tokens, snapshot.context_window)
                    && window > 0
                {
                    let pct = ((used as f32 / window as f32) * 100.).clamp(0., 100.);
                    let fill_color = if pct >= 85. {
                        colors.warning
                    } else {
                        colors.text_accent
                    };
                    card = card
                        .child(info_row(
                            format!("{:.0}%", pct),
                            format!(
                                "{} / {}",
                                format_compact_tokens(used),
                                format_compact_tokens(window)
                            ),
                        ))
                        .child(
                            div()
                                .w_full()
                                .h(ui_px(6., cx))
                                .rounded_full()
                                .bg(colors.border_variant)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(pct / 100.))
                                        .rounded_full()
                                        .bg(fill_color),
                                ),
                        );
                }

                if !snapshot.budget_categories.is_empty() {
                    card = card.child(
                        v_flex()
                            .w_full()
                            .pt(px(4.))
                            .gap(px(4.))
                            .child(
                                Label::new(t!("session-info-budget"))
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted),
                            )
                            .children(snapshot.budget_categories.iter().map(|(label, tokens)| {
                                info_row(label.clone(), format_compact_tokens(*tokens))
                            })),
                    );
                }
                card
            };

            let tokens_card = surface::card(v_flex().w_full().p(px(12.)).gap(px(6.)), ui)
                .child(
                    Label::new(t!("session-info-tokens"))
                        .size(LabelSize::XSmall)
                        .weight(FontWeight::SEMIBOLD)
                        .color(Color::Muted),
                )
                .child(info_row(
                    t!("session-info-tokens-in"),
                    format_compact_tokens(snapshot.input_tokens),
                ))
                .child(info_row(
                    t!("session-info-tokens-out"),
                    format_compact_tokens(snapshot.output_tokens),
                ))
                .child(info_row(
                    t!("session-info-tokens-cache-read"),
                    format_compact_tokens(snapshot.cache_read_tokens),
                ))
                .child(info_row(
                    t!("session-info-tokens-cache-write"),
                    format_compact_tokens(snapshot.cache_write_tokens),
                ))
                .when(snapshot.cost > 0.0, |this| {
                    this.child(info_row(
                        t!("session-info-cost"),
                        format!("${:.4}", snapshot.cost),
                    ))
                });

            let activity_card = surface::card(v_flex().w_full().p(px(12.)).gap(px(6.)), ui)
                .child(
                    Label::new(t!("session-info-activity"))
                        .size(LabelSize::XSmall)
                        .weight(FontWeight::SEMIBOLD)
                        .color(Color::Muted),
                )
                .child(info_row(
                    t!("session-info-turns"),
                    snapshot.turns.to_string(),
                ))
                .child(info_row(
                    t!("session-info-messages"),
                    snapshot.messages.to_string(),
                ))
                .child(info_row(
                    t!("session-info-tool-calls"),
                    snapshot.tool_calls.to_string(),
                ));

            v_flex()
                .w_full()
                .gap(px(10.))
                .child(summary_card)
                .child(context_card)
                .child(tokens_card)
                .child(activity_card)
                .into_any_element()
        }
        SessionInfoSection::Commands => {
            if snapshot.commands.is_empty() {
                surface::card(
                    v_flex().w_full().p(px(14.)).items_center().child(
                        Label::new(t!("session-info-commands-empty"))
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    ),
                    ui,
                )
                .into_any_element()
            } else {
                v_flex()
                    .w_full()
                    .gap(px(6.))
                    .children(snapshot.commands.iter().map(|cmd| {
                        surface::card(v_flex().w_full().p(px(10.)).gap(px(4.)), ui)
                            .child(
                                h_flex()
                                    .w_full()
                                    .justify_between()
                                    .gap(px(6.))
                                    .child(
                                        Label::new(format!("/{}", cmd.name))
                                            .size(LabelSize::XSmall)
                                            .weight(FontWeight::MEDIUM)
                                            .monospace(),
                                    )
                                    .child(
                                        Badge::new(if cmd.is_skill {
                                            t!("slash-group-skills")
                                        } else {
                                            t!("slash-group-commands")
                                        })
                                        .variant(if cmd.is_skill {
                                            BadgeVariant::Secondary
                                        } else {
                                            BadgeVariant::Outline
                                        }),
                                    ),
                            )
                            .when(!cmd.description.is_empty(), |this| {
                                this.child(
                                    Label::new(cmd.description.clone())
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted),
                                )
                            })
                    }))
                    .into_any_element()
            }
        }
        SessionInfoSection::Runtime => {
            let cap_card = surface::card(v_flex().w_full().p(px(12.)).gap(px(8.)), ui)
                .child(
                    Label::new(t!("session-info-capabilities"))
                        .size(LabelSize::XSmall)
                        .weight(FontWeight::SEMIBOLD)
                        .color(Color::Muted),
                )
                .children(snapshot.capabilities.iter().map(|(name, supported)| {
                    h_flex()
                        .w_full()
                        .justify_between()
                        .gap(px(8.))
                        .child(Label::new(*name).size(LabelSize::XSmall))
                        .child(
                            Badge::new(if *supported {
                                t!("session-info-cap-supported")
                            } else {
                                t!("session-info-cap-unavailable")
                            })
                            .variant(if *supported {
                                BadgeVariant::Secondary
                            } else {
                                BadgeVariant::Outline
                            }),
                        )
                }));
            cap_card.into_any_element()
        }
    };

    v_flex()
        .id("session-info-body")
        .size_full()
        .overflow_y_scroll()
        .p(px(12.))
        .gap(px(12.))
        .child(group)
        .child(body)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_deduplicates_and_activates() {
        let mut ws = InspectorWorkspace::default();
        assert!(ws.is_empty());

        let (t1, inserted) = ws.open(InspectorTab::Files);
        assert!(inserted);
        assert_eq!(t1, InspectorTab::Files);
        assert_eq!(ws.active(), Some(&InspectorTab::Files));

        let (_, inserted) = ws.open(InspectorTab::Changes);
        assert!(inserted);
        assert_eq!(ws.tabs().len(), 2);
        assert_eq!(ws.active(), Some(&InspectorTab::Changes));

        // Opening an already-open tab focuses it without duplicating.
        let (_, inserted) = ws.open(InspectorTab::Files);
        assert!(!inserted);
        assert_eq!(ws.tabs().len(), 2);
        assert_eq!(ws.active(), Some(&InspectorTab::Files));
    }

    #[test]
    fn turn_review_deduplicates_by_paths() {
        let mut ws = InspectorWorkspace::default();
        let a = InspectorTab::TurnReview {
            id: 1,
            paths: vec![PathBuf::from("src/a.rs"), PathBuf::from("src/b.rs")],
            prompt: Some("fix bug".into()),
        };
        let b = InspectorTab::TurnReview {
            id: 2,
            paths: vec![PathBuf::from("src/a.rs"), PathBuf::from("src/b.rs")],
            prompt: Some("fix bug".into()),
        };
        let (first, inserted1) = ws.open(a);
        let (second, inserted2) = ws.open(b);
        assert!(inserted1);
        assert!(!inserted2);
        assert_eq!(first, second);
        assert_eq!(ws.tabs().len(), 1);
    }

    #[test]
    fn close_falls_back_right_then_left_then_none() {
        let mut ws = InspectorWorkspace::default();
        ws.open(InspectorTab::Files);
        ws.open(InspectorTab::Changes);
        ws.open(InspectorTab::Terminal(1));
        ws.open(InspectorTab::Changes);

        // Middle active tab -> falls back to right neighbor.
        assert_eq!(ws.close(&InspectorTab::Changes), Some(InspectorTab::Changes));
        assert_eq!(ws.active(), Some(&InspectorTab::Terminal(1)));

        // Last active tab -> falls back to left neighbor.
        assert_eq!(
            ws.close(&InspectorTab::Terminal(1)),
            Some(InspectorTab::Terminal(1))
        );
        assert_eq!(ws.active(), Some(&InspectorTab::Files));

        // Only tab -> falls back to None.
        assert_eq!(ws.close(&InspectorTab::Files), Some(InspectorTab::Files));
        assert_eq!(ws.active(), None);
        assert!(ws.is_empty());
    }

    #[test]
    fn batch_close_others_right_and_all() {
        let mut ws = InspectorWorkspace::default();
        ws.open(InspectorTab::Files);
        ws.open(InspectorTab::Changes);
        ws.open(InspectorTab::Terminal(1));
        ws.open(InspectorTab::Sidecar(1));

        assert_eq!(ws.tabs_to_right_count(&InspectorTab::Changes), 2);
        let removed = ws.close_to_right(&InspectorTab::Changes);
        assert_eq!(
            removed,
            vec![InspectorTab::Terminal(1), InspectorTab::Sidecar(1)]
        );
        assert_eq!(ws.tabs(), &[InspectorTab::Files, InspectorTab::Changes]);
        assert_eq!(ws.active(), Some(&InspectorTab::Changes));

        let removed = ws.close_others(&InspectorTab::Changes);
        assert_eq!(removed, vec![InspectorTab::Files]);
        assert_eq!(ws.tabs(), &[InspectorTab::Changes]);

        let removed = ws.close_all();
        assert_eq!(removed, vec![InspectorTab::Changes]);
        assert!(ws.is_empty());
    }

    #[test]
    fn move_select_and_cycle_tabs() {
        let mut ws = InspectorWorkspace::default();
        ws.open(InspectorTab::Files);
        ws.open(InspectorTab::Changes);
        ws.open(InspectorTab::Terminal(1));

        assert!(ws.move_tab(&InspectorTab::Terminal(1), Some(&InspectorTab::Files)));
        assert_eq!(
            ws.tabs(),
            &[
                InspectorTab::Terminal(1),
                InspectorTab::Files,
                InspectorTab::Changes
            ]
        );
        assert!(ws.move_tab(&InspectorTab::Terminal(1), None));
        assert_eq!(
            ws.tabs(),
            &[
                InspectorTab::Files,
                InspectorTab::Changes,
                InspectorTab::Terminal(1)
            ]
        );

        assert_eq!(ws.select_index(0), Some(InspectorTab::Files));
        assert_eq!(ws.cycle(-1), Some(InspectorTab::Terminal(1)));
        assert_eq!(ws.cycle(1), Some(InspectorTab::Files));
    }

    #[test]
    fn session_history_navigates_and_prunes_closed_sessions() {
        let a = EntityId::from(1u64);
        let b = EntityId::from(2u64);
        let c = EntityId::from(3u64);

        let mut hist = SessionHistory::default();
        assert!(!hist.can_go_back());
        hist.visit(a);
        hist.visit(a); // consecutive duplicate ignored
        hist.visit(b);
        hist.visit(c);
        assert!(hist.can_go_back());
        assert!(!hist.can_go_forward());

        assert_eq!(hist.back(), Some(b));
        assert!(hist.can_go_forward());
        assert_eq!(hist.back(), Some(a));
        assert!(!hist.can_go_back());
        assert_eq!(hist.forward(), Some(b));

        // Visiting from the middle truncates forward entries.
        hist.visit(a);
        assert!(!hist.can_go_forward());
        assert_eq!(hist.back(), Some(b));

        // Removing a closed session collapses duplicates safely.
        hist.remove(b);
        assert!(!hist.can_go_back());
        assert!(!hist.can_go_forward());
    }
}
