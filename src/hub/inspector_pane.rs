//! Unified right-hand Inspector multi-tab workbench:
//! - Session-scoped `InspectorWorkspace` per opened chat
//! - Borderless capsule tab bar (`38px`) with elevated active card capsule,
//!   single-slot status dot / hover-close control, drag reorder, `+` quick-create
//!   menu, `…` batch-close menu, and type-aware right-click context menu
//! - Multi-instance `Terminal(id)` & `Sidecar(id)`, deduplicated `File(path)` &
//!   `TurnReview`, plus singleton `Files`, `Changes`, and `SessionInfo` tabs
//! - Focus-scoped `Inspector` shortcuts (`⌘W`, `⌘1–9`, `⇧⌘[`, `⇧⌘]`)
//! - Smart width negotiation when opening Diff / TurnReview / File tabs

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, AnyView, App, ClipboardItem, Context, ElementId, Entity, EntityId, Focusable,
    FontWeight, MouseButton, MouseDownEvent, Pixels, Point, SharedString, StyleRefinement,
    Subscription, Window, anchored, deferred, div, px,
};

use super::{
    CloseInspectorTab, HubView, InstallationState, MAIN_MIN_WIDTH, NextInspectorTab,
    PrevInspectorTab, SelectInspectorTab, file_tab_title,
};
use crate::chat::annotations::AnnotationSource;
use crate::chat::{ChatEvent, ChatStatus, ChatView};
use crate::diff::DiffPanel;
use crate::dock::DockSide;
use crate::file_view::{FileView, FileViewEvent};
use crate::inspector::{
    InspectorTab, InspectorWorkspace, SessionInfoSection, render_session_info,
};
use crate::platform;
use crate::sessions;
use crate::terminal::{TerminalEvent, TerminalPanel};
use crate::ui::prelude::*;

pub(super) const INSPECTOR_CONTEXT: &str = "Inspector";
pub(super) const INSPECTOR_TAB_BAR_HEIGHT: f32 = 38.;
pub(super) const INSPECTOR_IDEAL_WIDE_WIDTH: f32 = 560.;

pub(super) struct TerminalInstance {
    pub title: String,
    pub view: Entity<TerminalPanel>,
    pub _sub: Subscription,
}

pub(super) struct SidecarInstance {
    pub title: String,
    pub view: Entity<ChatView>,
    pub linked: bool,
    pub _sub: Subscription,
}

pub(super) struct TurnReviewInstance {
    pub view: Entity<DiffPanel>,
    pub _sub: Subscription,
}

/// Per-session Inspector tab state and owned multi-instance views.
#[derive(Default)]
pub(super) struct SessionInspectorPool {
    pub workspace: InspectorWorkspace,
    pub files: HashMap<PathBuf, Entity<FileView>>,
    pub terminals: HashMap<u64, TerminalInstance>,
    pub sidecars: HashMap<u64, SidecarInstance>,
    pub turn_reviews: HashMap<u64, TurnReviewInstance>,
    pub next_terminal_seq: u64,
    pub next_sidecar_seq: u64,
    pub next_turn_review_seq: u64,
    pub session_info_section: SessionInfoSection,
}

pub(super) struct InspectorTabContextMenu {
    pub tab: InspectorTab,
    pub position: Point<Pixels>,
}

/// Floating drag preview while reordering Inspector tabs.
#[derive(Clone)]
struct DraggedInspectorTab {
    tab: InspectorTab,
    title: SharedString,
}

impl Render for DraggedInspectorTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = cx.ui_theme();
        h_flex()
            .h(ui_px(26., cx))
            .max_w(px(200.))
            .px(px(10.))
            .rounded_full()
            .bg(ui.colors.card)
            .border_1()
            .border_color(ui.colors.border)
            .shadow(ui.shadows.md.as_ref().to_vec())
            .child(
                Label::new(self.title.clone())
                    .size(LabelSize::XSmall)
                    .weight(FontWeight::MEDIUM)
                    .truncate(),
            )
    }
}

enum TabIcon {
    Lucide(IconName),
    File(PathBuf),
}

struct TabChipMeta {
    icon: TabIcon,
    title: String,
    tooltip: String,
    badge: Option<String>,
    status_dot: Option<Color>,
}

impl HubView {
    pub(super) fn active_inspector_key(&self) -> Option<EntityId> {
        self.active_chat.as_ref().map(Entity::entity_id)
    }

    pub(super) fn current_inspector_pool(&self) -> &SessionInspectorPool {
        self.active_inspector_key()
            .and_then(|id| self.inspector_pools.get(&id))
            .unwrap_or(&self.fallback_inspector)
    }

    pub(super) fn current_inspector_pool_mut(&mut self) -> &mut SessionInspectorPool {
        if let Some(id) = self.active_inspector_key() {
            self.inspector_pools.entry(id).or_default()
        } else {
            &mut self.fallback_inspector
        }
    }

    pub(super) fn release_session_inspector(&mut self, id: EntityId) {
        self.inspector_pools.remove(&id);
    }

    pub(super) fn active_workspace_dir(&self, cx: &App) -> Option<PathBuf> {
        self.active_chat
            .as_ref()
            .map(|chat| chat.read(cx).workspace().to_path_buf())
            .or_else(|| self.last_project.clone())
    }

    pub(super) fn any_active_sidecar_busy(&self, cx: &App) -> bool {
        self.current_inspector_pool()
            .sidecars
            .values()
            .any(|inst| inst.view.read(cx).is_running())
    }

    pub(super) fn any_active_sidecar_attention(&self, cx: &App) -> bool {
        self.current_inspector_pool()
            .sidecars
            .values()
            .any(|inst| inst.view.read(cx).asks())
    }

    pub(super) fn request_inspector_wide_room(&mut self, tab: &InspectorTab) {
        if !tab.prefers_wide_pane() || self.inspector_manually_narrowed {
            return;
        }
        let current = self.docks.right.width;
        if current >= INSPECTOR_IDEAL_WIDE_WIDTH - 4. {
            return;
        }
        let left_w = self.shown_dock_width(DockSide::Left);
        let available = (self.last_viewport_width - left_w - MAIN_MIN_WIDTH - 2.)
            .max(DockSide::Right.min_width());
        let target = INSPECTOR_IDEAL_WIDE_WIDTH
            .min(available)
            .clamp(DockSide::Right.min_width(), DockSide::Right.max_width());
        if target > current + 8. {
            self.docks.right.width = target;
        }
    }

    pub(super) fn dismiss_inspector_menus(&mut self) {
        self.inspector_add_menu_open = false;
        self.inspector_overflow_menu_open = false;
        self.inspector_tab_menu = None;
    }

    pub(super) fn open_inspector_tab(&mut self, tab: InspectorTab, cx: &mut Context<Self>) {
        self.dismiss_inspector_menus();
        self.docks.right.open = true;
        self.request_inspector_wide_room(&tab);
        let (effective, _) = self.current_inspector_pool_mut().workspace.open(tab);
        self.sync_inspector_after_switch(&effective, cx);
        self.save(cx);
        cx.notify();
    }

    fn sync_inspector_after_switch(&mut self, active: &InspectorTab, cx: &mut Context<Self>) {
        match active {
            InspectorTab::Files => self.refresh_files(cx),
            InspectorTab::Changes => self.refresh_diff(cx),
            InspectorTab::File(path) => {
                if let Some(view) = self.current_inspector_pool().files.get(path).cloned() {
                    view.update(cx, |view, cx| view.refresh_changes(cx));
                }
            }
            InspectorTab::Sidecar(id) => self.sync_sidecar_linked_context_for(*id, cx),
            InspectorTab::Terminal(id) => {
                if let Some(inst) = self.current_inspector_pool().terminals.get(id) {
                    let view = inst.view.clone();
                    view.update(cx, |panel, cx| panel.ensure_started(cx));
                }
            }
            InspectorTab::TurnReview { id, .. } => {
                if let Some(inst) = self.current_inspector_pool().turn_reviews.get(id) {
                    let view = inst.view.clone();
                    view.update(cx, |panel, cx| panel.refresh(cx));
                }
            }
            InspectorTab::SessionInfo => {}
        }
        self.sync_visible_file_watchers(cx);
    }

    pub(super) fn open_inspector_file(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        cx: &mut Context<Self>,
    ) {
        let canonical = platform::canonical(&path).unwrap_or(path);
        let existing = self
            .current_inspector_pool()
            .files
            .get(&canonical)
            .cloned();
        let view = match existing {
            Some(view) => view,
            None => {
                let view = cx.new(|cx| FileView::new(canonical.clone(), cx));
                cx.subscribe(&view, |this: &mut Self, _, event: &FileViewEvent, cx| {
                    if let Some(chat) = this.active_chat.clone() {
                        match event {
                            FileViewEvent::Annotate { path, quote } => {
                                let path = path.clone();
                                let quote = quote.clone();
                                chat.update(cx, |chat, cx| {
                                    chat.queue_quick_annotation(
                                        AnnotationSource::File { path, line: None },
                                        quote,
                                        cx,
                                    );
                                });
                                this.activate(chat, cx);
                            }
                            FileViewEvent::Quote { path, quote } => {
                                let label = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| path.display().to_string());
                                let quote = quote.clone();
                                chat.update(cx, |chat, cx| {
                                    chat.quote_into_composer(Some(label), quote, cx);
                                });
                                this.activate(chat, cx);
                            }
                        }
                    }
                })
                .detach();
                self.current_inspector_pool_mut()
                    .files
                    .insert(canonical.clone(), view.clone());
                view
            }
        };
        self.open_inspector_tab(InspectorTab::File(canonical), cx);
        if let Some(line) = line {
            view.update(cx, |view, cx| view.go_to_line(line, cx));
        }
    }

    pub(super) fn open_inspector_turn_review(
        &mut self,
        paths: Vec<PathBuf>,
        prompt: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let mut normalized: Vec<PathBuf> = Vec::new();
        for p in paths {
            if !normalized.contains(&p) {
                normalized.push(p);
            }
        }
        normalized.sort();
        if normalized.is_empty() {
            self.open_inspector_tab(InspectorTab::Changes, cx);
            return;
        }
        let Some(workspace) = self.active_workspace_dir(cx) else {
            self.open_inspector_tab(InspectorTab::Changes, cx);
            return;
        };

        // Check if an identical path-set TurnReview tab is already open.
        let existing = self
            .current_inspector_pool()
            .workspace
            .tabs()
            .iter()
            .find(|t| {
                matches!(
                    t,
                    InspectorTab::TurnReview { paths, .. } if paths == &normalized
                )
            })
            .cloned();
        if let Some(tab) = existing {
            self.open_inspector_tab(tab, cx);
            return;
        }

        let diff_workspace = if normalized.iter().all(|p| p.starts_with(&workspace)) {
            workspace
        } else if let Some(parent) = normalized
            .first()
            .and_then(|p| p.parent())
            .filter(|p| p.is_dir())
        {
            parent.to_path_buf()
        } else {
            workspace
        };

        let seq = {
            let pool = self.current_inspector_pool_mut();
            pool.next_turn_review_seq += 1;
            pool.next_turn_review_seq
        };
        let view = cx.new(|cx| {
            DiffPanel::new_turn_review(diff_workspace, normalized.clone(), prompt.clone(), cx)
        });
        let sub = cx.subscribe(&view, Self::on_diff_event);
        self.current_inspector_pool_mut().turn_reviews.insert(
            seq,
            TurnReviewInstance {
                view,
                _sub: sub,
            },
        );
        self.open_inspector_tab(
            InspectorTab::TurnReview {
                id: seq,
                paths: normalized,
                prompt,
            },
            cx,
        );
    }

    pub(super) fn open_new_terminal_tab(&mut self, cx: &mut Context<Self>) -> InspectorTab {
        let workspace = self.active_workspace_dir(cx);
        let seq = {
            let pool = self.current_inspector_pool_mut();
            pool.next_terminal_seq += 1;
            pool.next_terminal_seq
        };
        let title = if seq == 1 {
            t!("panel-terminal")
        } else {
            format!("{} {seq}", t!("panel-terminal"))
        };
        let view = cx.new(|cx| {
            let mut panel = TerminalPanel::new(cx);
            panel.set_workspace(workspace, cx);
            panel.ensure_started(cx);
            panel
        });
        let sub = cx.subscribe(&view, |this: &mut Self, _, event: &TerminalEvent, cx| {
            match event {
                TerminalEvent::Annotate { snippet } => {
                    if let Some(chat) = this.active_chat.clone() {
                        let snippet = snippet.clone();
                        chat.update(cx, |chat, cx| {
                            chat.queue_quick_annotation(AnnotationSource::Terminal, snippet, cx);
                        });
                        this.activate(chat, cx);
                    }
                }
            }
        });
        self.current_inspector_pool_mut().terminals.insert(
            seq,
            TerminalInstance {
                title,
                view,
                _sub: sub,
            },
        );
        let tab = InspectorTab::Terminal(seq);
        self.open_inspector_tab(tab.clone(), cx);
        tab
    }

    pub(super) fn open_or_focus_terminal_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active_is_terminal = self.docks.right.open
            && matches!(
                self.current_inspector_pool().workspace.active(),
                Some(InspectorTab::Terminal(_))
            );
        if active_is_terminal {
            self.set_dock_open(DockSide::Right, false, cx);
            return;
        }
        let existing = self
            .current_inspector_pool()
            .workspace
            .tabs()
            .iter()
            .rev()
            .find(|t| matches!(t, InspectorTab::Terminal(_)))
            .cloned();
        let tab = match existing {
            Some(tab) => {
                self.open_inspector_tab(tab.clone(), cx);
                tab
            }
            None => self.open_new_terminal_tab(cx),
        };
        if let Some(id) = tab.terminal_id()
            && let Some(inst) = self.current_inspector_pool().terminals.get(&id)
        {
            let focus = inst.view.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        }
    }

    pub(super) fn open_new_sidecar_tab(&mut self, cx: &mut Context<Self>) -> Option<InspectorTab> {
        let workspace = self.active_workspace_dir(cx)?;
        let key = self.setup_key(&workspace, cx);
        let InstallationState::Ready(installation) = self.installation_of(&key) else {
            return None;
        };
        let installation = installation.clone();
        let plugins = self.plugins.clone();

        let seq = {
            let pool = self.current_inspector_pool_mut();
            pool.next_sidecar_seq += 1;
            pool.next_sidecar_seq
        };
        let title = if seq == 1 {
            t!("panel-sidecar")
        } else {
            format!("{} {seq}", t!("panel-sidecar"))
        };
        let linked = crate::settings::Settings::get(cx).sidecar_link_main_context;
        let sidecar =
            cx.new(|cx| ChatView::new_sidecar(workspace, installation, plugins, linked, cx));
        let sub = cx.subscribe(&sidecar, move |this: &mut Self, view, event: &ChatEvent, cx| {
            this.on_sidecar_tab_event(seq, view, event, cx);
        });
        self.current_inspector_pool_mut().sidecars.insert(
            seq,
            SidecarInstance {
                title,
                view: sidecar,
                linked,
                _sub: sub,
            },
        );
        self.sync_sidecar_linked_context_for(seq, cx);
        let tab = InspectorTab::Sidecar(seq);
        self.open_inspector_tab(tab.clone(), cx);
        Some(tab)
    }

    pub(super) fn open_or_focus_sidecar_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active_is_sidecar = self.docks.right.open
            && matches!(
                self.current_inspector_pool().workspace.active(),
                Some(InspectorTab::Sidecar(_))
            );
        if active_is_sidecar {
            self.set_dock_open(DockSide::Right, false, cx);
            return;
        }
        let existing = self
            .current_inspector_pool()
            .workspace
            .tabs()
            .iter()
            .rev()
            .find(|t| matches!(t, InspectorTab::Sidecar(_)))
            .cloned();
        let tab = match existing {
            Some(tab) => {
                self.open_inspector_tab(tab.clone(), cx);
                Some(tab)
            }
            None => self.open_new_sidecar_tab(cx),
        };
        if let Some(tab) = tab
            && let Some(id) = tab.sidecar_id()
            && let Some(inst) = self.current_inspector_pool().sidecars.get(&id)
        {
            let focus = inst.view.read(cx).composer_focus_handle(cx);
            window.focus(&focus, cx);
        }
    }

    pub(super) fn open_sidecar_with_context(
        &mut self,
        source_label: Option<String>,
        body: String,
        cx: &mut Context<Self>,
    ) {
        let existing = self
            .current_inspector_pool()
            .workspace
            .tabs()
            .iter()
            .rev()
            .find(|t| matches!(t, InspectorTab::Sidecar(_)))
            .cloned();
        let tab = match existing {
            Some(tab) => {
                self.open_inspector_tab(tab.clone(), cx);
                Some(tab)
            }
            None => self.open_new_sidecar_tab(cx),
        };
        if let Some(tab) = tab
            && let Some(id) = tab.sidecar_id()
        {
            self.sync_sidecar_linked_context_for(id, cx);
            if let Some(view) = self
                .current_inspector_pool()
                .sidecars
                .get(&id)
                .map(|inst| inst.view.clone())
            {
                view.update(cx, |chat, cx| {
                    chat.quote_into_composer(source_label, body, cx);
                });
            }
        }
        cx.notify();
    }

    pub(super) fn sync_sidecar_linked_context_for(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some((sidecar, linked)) = self
            .current_inspector_pool()
            .sidecars
            .get(&id)
            .map(|inst| (inst.view.clone(), inst.linked))
        else {
            return;
        };
        let summary = if linked {
            self.active_chat
                .as_ref()
                .and_then(|main| main.read(cx).main_summary_for_sidecar())
        } else {
            None
        };
        sidecar.update(cx, |chat, cx| {
            chat.set_sidecar_linked(linked, summary, cx);
        });
    }

    fn on_sidecar_tab_event(
        &mut self,
        sidecar_id: u64,
        _sidecar: Entity<ChatView>,
        event: &ChatEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            ChatEvent::Changed | ChatEvent::Settled => {
                cx.notify();
            }
            ChatEvent::ToggleSidecarLink(linked) => {
                if let Some(inst) = self
                    .current_inspector_pool_mut()
                    .sidecars
                    .get_mut(&sidecar_id)
                {
                    inst.linked = *linked;
                }
                self.sync_sidecar_linked_context_for(sidecar_id, cx);
                cx.notify();
            }
            ChatEvent::SendConclusionToMain(conclusion) => {
                if let Some(main) = self.active_chat.clone() {
                    let conclusion = conclusion.clone();
                    main.update(cx, |chat, cx| {
                        chat.attach_sidecar_conclusion(conclusion, cx);
                    });
                    self.activate(main, cx);
                }
            }
            ChatEvent::NewSession => {
                let _ = self.open_new_sidecar_tab(cx);
            }
            ChatEvent::OpenFile { path, line } => {
                self.open_inspector_file(path.clone(), *line, cx);
            }
            ChatEvent::ReviewChanges => {
                self.open_inspector_tab(InspectorTab::Changes, cx);
            }
            ChatEvent::OpenTurnReview { paths, prompt } => {
                self.open_inspector_turn_review(paths.clone(), prompt.clone(), cx);
            }
            ChatEvent::OpenSessionInfo => {
                self.open_inspector_tab(InspectorTab::SessionInfo, cx);
            }
            ChatEvent::OpenTerminal => {
                let existing = self
                    .current_inspector_pool()
                    .workspace
                    .tabs()
                    .iter()
                    .rev()
                    .find(|t| matches!(t, InspectorTab::Terminal(_)))
                    .cloned();
                match existing {
                    Some(tab) => self.open_inspector_tab(tab, cx),
                    None => {
                        let _ = self.open_new_terminal_tab(cx);
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn close_inspector_tab(&mut self, tab: &InspectorTab, cx: &mut Context<Self>) {
        self.dismiss_inspector_menus();
        let removed = self.current_inspector_pool_mut().workspace.close(tab);
        if let Some(removed) = removed {
            self.cleanup_removed_inspector_tabs(vec![removed]);
            self.sync_visible_file_watchers(cx);
            cx.notify();
        }
    }

    pub(super) fn close_other_inspector_tabs(
        &mut self,
        keep: &InspectorTab,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_inspector_menus();
        let removed = self
            .current_inspector_pool_mut()
            .workspace
            .close_others(keep);
        if !removed.is_empty() {
            self.cleanup_removed_inspector_tabs(removed);
            self.sync_visible_file_watchers(cx);
            cx.notify();
        }
    }

    pub(super) fn close_inspector_tabs_to_right(
        &mut self,
        anchor: &InspectorTab,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_inspector_menus();
        let removed = self
            .current_inspector_pool_mut()
            .workspace
            .close_to_right(anchor);
        if !removed.is_empty() {
            self.cleanup_removed_inspector_tabs(removed);
            self.sync_visible_file_watchers(cx);
            cx.notify();
        }
    }

    pub(super) fn close_all_inspector_tabs(&mut self, cx: &mut Context<Self>) {
        self.dismiss_inspector_menus();
        let removed = self.current_inspector_pool_mut().workspace.close_all();
        if !removed.is_empty() {
            self.cleanup_removed_inspector_tabs(removed);
            self.sync_visible_file_watchers(cx);
            cx.notify();
        }
    }

    fn cleanup_removed_inspector_tabs(&mut self, removed: Vec<InspectorTab>) {
        let pool = self.current_inspector_pool_mut();
        for tab in removed {
            match tab {
                InspectorTab::File(path) => {
                    pool.files.remove(&path);
                }
                InspectorTab::Terminal(id) => {
                    pool.terminals.remove(&id);
                }
                InspectorTab::Sidecar(id) => {
                    pool.sidecars.remove(&id);
                }
                InspectorTab::TurnReview { id, .. } => {
                    pool.turn_reviews.remove(&id);
                }
                InspectorTab::Files | InspectorTab::Changes | InspectorTab::SessionInfo => {}
            }
        }
    }

    pub(super) fn move_inspector_tab(
        &mut self,
        source: &InspectorTab,
        target: Option<&InspectorTab>,
        cx: &mut Context<Self>,
    ) {
        if self
            .current_inspector_pool_mut()
            .workspace
            .move_tab(source, target)
        {
            cx.notify();
        }
    }

    /// Ensures only the currently visible `FileView` watches disk for changes.
    pub(super) fn sync_visible_file_watchers(&self, cx: &mut Context<Self>) {
        let visible_path = if self.docks.right.open {
            self.current_inspector_pool()
                .workspace
                .active()
                .and_then(InspectorTab::file_path)
                .map(Path::to_path_buf)
        } else {
            None
        };
        let active_key = self.active_inspector_key();
        for (session_id, pool) in &self.inspector_pools {
            let is_active_session = active_key == Some(*session_id);
            for (path, view) in &pool.files {
                let shown = is_active_session && visible_path.as_deref() == Some(path.as_path());
                view.update(cx, |v, cx| v.set_shown(shown, cx));
            }
        }
        for (path, view) in &self.fallback_inspector.files {
            let shown = active_key.is_none() && visible_path.as_deref() == Some(path.as_path());
            view.update(cx, |v, cx| v.set_shown(shown, cx));
        }
    }

    pub(super) fn refresh_visible_inspector(&mut self, cx: &mut Context<Self>) {
        self.refresh_files(cx);
        self.refresh_diff(cx);
        if self.docks.right.open
            && let Some(active) = self.current_inspector_pool().workspace.active().cloned()
        {
            self.sync_inspector_after_switch(&active, cx);
        } else {
            self.sync_visible_file_watchers(cx);
        }
    }

    // MARK: - Focus-scoped Inspector keyboard shortcuts

    pub(super) fn close_active_inspector_tab_action(
        &mut self,
        _: &CloseInspectorTab,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(active) = self.current_inspector_pool().workspace.active().cloned() {
            self.close_inspector_tab(&active, cx);
        } else {
            self.set_dock_open(DockSide::Right, false, cx);
        }
    }

    pub(super) fn select_inspector_tab_action(
        &mut self,
        action: &SelectInspectorTab,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = action.index.saturating_sub(1);
        if let Some(target) = self
            .current_inspector_pool_mut()
            .workspace
            .select_index(index)
        {
            self.sync_inspector_after_switch(&target, cx);
            cx.notify();
        }
    }

    pub(super) fn prev_inspector_tab_action(
        &mut self,
        _: &PrevInspectorTab,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(target) = self.current_inspector_pool_mut().workspace.cycle(-1) {
            self.sync_inspector_after_switch(&target, cx);
            cx.notify();
        }
    }

    pub(super) fn next_inspector_tab_action(
        &mut self,
        _: &NextInspectorTab,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(target) = self.current_inspector_pool_mut().workspace.cycle(1) {
            self.sync_inspector_after_switch(&target, cx);
            cx.notify();
        }
    }

    // MARK: - Tab metadata & rendering

    fn inspector_tab_meta(&self, tab: &InspectorTab, cx: &App) -> TabChipMeta {
        let pool = self.current_inspector_pool();
        let workspace_dir = self.active_workspace_dir(cx);
        match tab {
            InspectorTab::Files => TabChipMeta {
                icon: TabIcon::Lucide(IconName::Folder),
                title: t!("panel-files"),
                tooltip: t!("panel-files"),
                badge: None,
                status_dot: None,
            },
            InspectorTab::Changes => {
                let comments = self.diff_panel.read(cx).review_comment_count();
                TabChipMeta {
                    icon: TabIcon::Lucide(IconName::Diff),
                    title: t!("panel-changes"),
                    tooltip: self
                        .diff_panel
                        .read(cx)
                        .summary()
                        .unwrap_or_else(|| t!("panel-changes")),
                    badge: (comments > 0).then(|| comments.to_string()),
                    status_dot: None,
                }
            }
            InspectorTab::File(path) => {
                let open_files: Vec<PathBuf> = pool
                    .workspace
                    .tabs()
                    .iter()
                    .filter_map(InspectorTab::file_path)
                    .map(Path::to_path_buf)
                    .collect();
                let title = file_tab_title(path, &open_files);
                let tooltip = relative_or_display(path, workspace_dir.as_deref());
                TabChipMeta {
                    icon: TabIcon::File(path.clone()),
                    title,
                    tooltip,
                    badge: None,
                    status_dot: None,
                }
            }
            InspectorTab::TurnReview { paths, prompt, .. } => {
                if paths.len() == 1 && prompt.is_none() {
                    let path = &paths[0];
                    let open_single_diffs: Vec<PathBuf> = pool
                        .workspace
                        .tabs()
                        .iter()
                        .filter_map(|t| match t {
                            InspectorTab::TurnReview {
                                paths: p,
                                prompt: None,
                                ..
                            } if p.len() == 1 => Some(p[0].clone()),
                            _ => None,
                        })
                        .collect();
                    let title = file_tab_title(path, &open_single_diffs);
                    let tooltip = relative_or_display(path, workspace_dir.as_deref());
                    TabChipMeta {
                        icon: TabIcon::File(path.clone()),
                        title,
                        tooltip,
                        badge: None,
                        status_dot: None,
                    }
                } else {
                    let names = paths
                        .iter()
                        .take(4)
                        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let tooltip = match prompt {
                        Some(p) if !p.is_empty() => format!("{p} · {names}"),
                        _ => names,
                    };
                    TabChipMeta {
                        icon: TabIcon::Lucide(IconName::Diff),
                        title: t!("inspector-tab-review"),
                        tooltip,
                        badge: Some(paths.len().to_string()),
                        status_dot: None,
                    }
                }
            }
            InspectorTab::Terminal(id) => {
                let inst = pool.terminals.get(id);
                let title = inst
                    .map(|i| i.title.clone())
                    .unwrap_or_else(|| t!("panel-terminal"));
                let dot = inst.and_then(|i| match i.view.read(cx).exit_status() {
                    Some(Some(code)) if code != 0 => Some(Color::Error),
                    Some(_) => Some(Color::Muted),
                    None => None,
                });
                TabChipMeta {
                    icon: TabIcon::Lucide(IconName::Terminal),
                    title: title.clone(),
                    tooltip: title,
                    badge: None,
                    status_dot: dot,
                }
            }
            InspectorTab::Sidecar(id) => {
                let inst = pool.sidecars.get(id);
                let (title, dot) = match inst {
                    Some(i) => {
                        let chat = i.view.read(cx);
                        let raw_title = chat.title();
                        let title = if raw_title.trim().is_empty()
                            || raw_title == t!("chat-new-session")
                        {
                            i.title.clone()
                        } else {
                            raw_title
                        };
                        let dot = if chat.asks() {
                            Some(Color::Warning)
                        } else {
                            match chat.status() {
                                ChatStatus::Busy => Some(Color::Accent),
                                ChatStatus::Stopped => Some(Color::Error),
                                ChatStatus::Ready => chat
                                    .latest_assistant_reply_text()
                                    .map(|_| Color::Success),
                            }
                        };
                        (title, dot)
                    }
                    None => (t!("panel-sidecar"), None),
                };
                TabChipMeta {
                    icon: TabIcon::Lucide(IconName::Sparkle),
                    title: title.clone(),
                    tooltip: title,
                    badge: None,
                    status_dot: dot,
                }
            }
            InspectorTab::SessionInfo => TabChipMeta {
                icon: TabIcon::Lucide(IconName::Info),
                title: t!("inspector-tab-session-info"),
                tooltip: t!("inspector-tab-session-info"),
                badge: None,
                status_dot: None,
            },
        }
    }

    pub(super) fn render_inspector(
        &self,
        corners: gpui::Corners<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.docks.right.open {
            return None;
        }
        let bg = cx.ui_theme().colors.background;
        let body = self.render_inspector_body(cx);
        let tab_bar = self.render_inspector_tab_bar(cx);

        Some(
            v_flex()
                .id("right-inspector")
                .key_context(INSPECTOR_CONTEXT)
                .track_focus(&self.inspector_focus)
                .on_action(cx.listener(Self::close_active_inspector_tab_action))
                .on_action(cx.listener(Self::select_inspector_tab_action))
                .on_action(cx.listener(Self::prev_inspector_tab_action))
                .on_action(cx.listener(Self::next_inspector_tab_action))
                .size_full()
                .bg(bg)
                .rounded_br(corners.bottom_right)
                .child(tab_bar)
                .child(v_flex().flex_1().min_h(px(0.)).w_full().child(body))
                .into_any_element(),
        )
    }

    fn render_inspector_tab_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let ui = cx.ui_theme().clone();
        let control = ui.control();
        let pool = self.current_inspector_pool();
        let tabs = pool.workspace.tabs();
        let active = pool.workspace.active();
        let has_tabs = !pool.workspace.is_empty();

        let chips: Vec<AnyElement> = tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                self.render_inspector_tab_chip(
                    tab,
                    active == Some(tab),
                    index + 1,
                    cx,
                )
            })
            .collect();

        let drop_end = div()
            .id("inspector-tabs-drop-end")
            .flex_1()
            .min_w(px(12.))
            .h_full()
            .can_drop(|dragged, _, _| dragged.downcast_ref::<DraggedInspectorTab>().is_some())
            .drag_over::<DraggedInspectorTab>({
                let accent = ui.colors.accent;
                move |style, _, _, _| style.bg(accent.opacity(0.25))
            })
            .on_drop(cx.listener(|this, dragged: &DraggedInspectorTab, _, cx| {
                this.move_inspector_tab(&dragged.tab, None, cx);
            }));

        let add_button = div()
            .relative()
            .flex_none()
            .child(
                IconButton::new("inspector-add-tab", IconName::Plus)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .toggle_state(self.inspector_add_menu_open)
                    .tooltip(Tooltip::text(t!("inspector-new-tab")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let next = !this.inspector_add_menu_open;
                        this.dismiss_inspector_menus();
                        this.inspector_add_menu_open = next;
                        cx.notify();
                    })),
            )
            .when(self.inspector_add_menu_open, |this| {
                this.child(self.render_inspector_add_menu(cx))
            });

        let overflow_button = has_tabs.then(|| {
            div()
                .relative()
                .flex_none()
                .child(
                    IconButton::new("inspector-overflow-menu", IconName::Ellipsis)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .toggle_state(self.inspector_overflow_menu_open)
                        .tooltip(Tooltip::text(t!("inspector-tab-actions")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let next = !this.inspector_overflow_menu_open;
                            this.dismiss_inspector_menus();
                            this.inspector_overflow_menu_open = next;
                            cx.notify();
                        })),
                )
                .when(self.inspector_overflow_menu_open, |this| {
                    this.child(self.render_inspector_overflow_menu(cx))
                })
        });

        let _ = control;
        h_flex()
            .id("inspector-tab-bar")
            .flex_none()
            .w_full()
            .h(ui_px(INSPECTOR_TAB_BAR_HEIGHT, cx))
            .px(px(8.))
            .gap(px(4.))
            .bg(ui.colors.background)
            .border_b_1()
            .border_color(ui.colors.border)
            .child(
                h_flex()
                    .id("inspector-tab-strip")
                    .track_scroll(&self.inspector_tab_scroll)
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .overflow_x_scroll()
                    .gap(px(3.))
                    .children(chips)
                    .child(drop_end),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(2.))
                    .child(add_button)
                    .children(overflow_button),
            )
            .into_any_element()
    }

    fn render_inspector_tab_chip(
        &self,
        tab: &InspectorTab,
        is_active: bool,
        number: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ui = cx.ui_theme().clone();
        let control = ui.control();
        let meta = self.inspector_tab_meta(tab, cx);
        let group = tab.element_id("insp-chip");
        let dragged = DraggedInspectorTab {
            tab: tab.clone(),
            title: meta.title.clone().into(),
        };
        let drop_target = ui.colors.accent.opacity(0.35);

        let right_slot: AnyElement = if self.command_held && number <= 9 {
            h_flex()
                .flex_none()
                .size(ui_px(16., cx))
                .justify_center()
                .child(KeyHint::new(format!("⌘{number}")))
                .into_any_element()
        } else {
            let close_tab = tab.clone();
            let close_btn = h_flex()
                .id(ElementId::Name(tab.element_id("insp-close")))
                .size(ui_px(16., cx))
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .hover(|s| s.bg(control.ghost_hover))
                .when(!is_active, |this| {
                    this.opacity(0.)
                        .group_hover(group.clone(), |s| s.opacity(1.))
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.close_inspector_tab(&close_tab, cx);
                }))
                .child(
                    Icon::new(IconName::Close)
                        .size(IconSize::XSmall)
                        .color(Color::Muted),
                );

            div()
                .relative()
                .flex_none()
                .size(ui_px(16., cx))
                .when(!is_active && meta.status_dot.is_some(), |this| {
                    let dot_color = meta.status_dot.unwrap();
                    this.child(
                        h_flex()
                            .absolute()
                            .inset_0()
                            .justify_center()
                            .group_hover(group.clone(), |s| s.invisible())
                            .child(Indicator::dot(dot_color)),
                    )
                })
                .child(close_btn)
                .into_any_element()
        };

        let select_tab = tab.clone();
        let middle_tab = tab.clone();
        let context_tab = tab.clone();
        let drop_tab = tab.clone();

        h_flex()
            .id(ElementId::Name(group.clone()))
            .group(group)
            .flex_none()
            .h(ui_px(26., cx))
            .max_w(px(190.))
            .pl(px(9.))
            .pr(px(5.))
            .gap(px(5.))
            .rounded_full()
            .cursor_pointer()
            .map(|this| {
                if is_active {
                    this.bg(ui.colors.card)
                        .border_1()
                        .border_color(ui.colors.border)
                        .shadow(ui.shadows.sm.as_ref().to_vec())
                } else {
                    this.hover(|s| s.bg(control.ghost_hover))
                }
            })
            .tooltip(Tooltip::text(meta.tooltip))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .can_drop({
                let drop_tab = drop_tab.clone();
                move |dragged, _, _| {
                    dragged
                        .downcast_ref::<DraggedInspectorTab>()
                        .is_some_and(|d| d.tab != drop_tab)
                }
            })
            .drag_over::<DraggedInspectorTab>(move |style, _, _, _| style.bg(drop_target))
            .on_drop(cx.listener(move |this, dragged: &DraggedInspectorTab, _, cx| {
                this.move_inspector_tab(&dragged.tab, Some(&drop_tab), cx);
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_inspector_tab(select_tab.clone(), cx);
                window.focus(&this.inspector_focus, cx);
            }))
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, _, cx| {
                    this.close_inspector_tab(&middle_tab, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.dismiss_inspector_menus();
                    this.inspector_tab_menu = Some(InspectorTabContextMenu {
                        tab: context_tab.clone(),
                        position: event.position,
                    });
                    cx.notify();
                }),
            )
            .child(match meta.icon {
                TabIcon::File(path) => FileTypeIcon::from_path_buf(&path)
                    .size(IconSize::XSmall)
                    .into_any_element(),
                TabIcon::Lucide(icon) => Icon::new(icon)
                    .size(IconSize::XSmall)
                    .color(if is_active {
                        Color::Default
                    } else {
                        Color::Muted
                    })
                    .into_any_element(),
            })
            .child(
                div().min_w(px(0.)).child(
                    Label::new(meta.title)
                        .size(LabelSize::XSmall)
                        .weight(if is_active {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .color(if is_active {
                            Color::Default
                        } else {
                            Color::Muted
                        })
                        .truncate(),
                ),
            )
            .when_some(meta.badge, |this, badge| {
                this.child(
                    gpuicn::badge::Badge::new(badge)
                        .variant(gpuicn::badge::BadgeVariant::Secondary),
                )
            })
            .child(right_slot)
            .into_any_element()
    }

    fn render_inspector_add_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let item = |id: &'static str, icon: IconName, label: String| {
            h_flex()
                .id(id)
                .h(ui_px(28., cx))
                .px(px(8.))
                .gap(px(8.))
                .rounded(px(5.))
                .cursor_pointer()
                .hover(|s| s.bg(colors.element_hover))
                .child(Icon::new(icon).size(IconSize::XSmall).color(Color::Muted))
                .child(Label::new(label).size(LabelSize::Small))
        };

        div()
            .absolute()
            .top_full()
            .right_0()
            .child(
                deferred(
                    anchored()
                        .anchor(gpui::Anchor::TopRight)
                        .snap_to_window_with_margin(px(8.))
                        .child(
                            div().pt(px(4.)).child(
                                gpuicn::theme::primitives::surface::menu(
                                    v_flex().id("inspector-add-popover").w(px(196.)).occlude(),
                                    cx.ui_theme(),
                                )
                                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                    this.inspector_add_menu_open = false;
                                    cx.notify();
                                }))
                                .child(
                                    item("add-tab-sidecar", IconName::Sparkle, t!("panel-sidecar"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.inspector_add_menu_open = false;
                                            let _ = this.open_new_sidecar_tab(cx);
                                        })),
                                )
                                .child(
                                    item(
                                        "add-tab-terminal",
                                        IconName::Terminal,
                                        t!("panel-terminal"),
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.inspector_add_menu_open = false;
                                            let _ = this.open_new_terminal_tab(cx);
                                        },
                                    )),
                                )
                                .child(
                                    item("add-tab-changes", IconName::Diff, t!("panel-changes"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_inspector_tab(InspectorTab::Changes, cx);
                                        })),
                                )
                                .child(
                                    item("add-tab-files", IconName::Folder, t!("panel-files"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_inspector_tab(InspectorTab::Files, cx);
                                        })),
                                )
                                .child(div().my(px(4.)).h(px(1.)).bg(colors.border_variant))
                                .child(
                                    item(
                                        "add-tab-session-info",
                                        IconName::Info,
                                        t!("inspector-tab-session-info"),
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.open_inspector_tab(InspectorTab::SessionInfo, cx);
                                        },
                                    )),
                                ),
                            ),
                        ),
                )
                .with_priority(1),
            )
            .into_any_element()
    }

    fn render_inspector_overflow_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let pool = self.current_inspector_pool();
        let active = pool.workspace.active().cloned();
        let tab_count = pool.workspace.tabs().len();
        let has_others = tab_count > 1;
        let has_right = active
            .as_ref()
            .is_some_and(|tab| pool.workspace.tabs_to_right_count(tab) > 0);

        let item = |id: &'static str, label: String, disabled: bool| {
            h_flex()
                .id(id)
                .h(ui_px(28., cx))
                .px(px(8.))
                .rounded(px(5.))
                .when(!disabled, |this| {
                    this.cursor_pointer().hover(|s| s.bg(colors.element_hover))
                })
                .when(disabled, |this| this.opacity(0.45))
                .child(Label::new(label).size(LabelSize::Small))
        };

        let mut menu = gpuicn::theme::primitives::surface::menu(
            v_flex().id("inspector-overflow-popover").w(px(210.)).occlude(),
            cx.ui_theme(),
        )
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.inspector_overflow_menu_open = false;
            cx.notify();
        }));

        if let Some(active_tab) = active {
            let t1 = active_tab.clone();
            let t2 = active_tab.clone();
            let t3 = active_tab;
            menu = menu
                .child(
                    item("ovf-close", t!("inspector-close-tab"), false).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.close_inspector_tab(&t1, cx);
                        },
                    )),
                )
                .child(
                    item("ovf-close-others", t!("inspector-close-others"), !has_others).when(
                        has_others,
                        |this| {
                            this.on_click(cx.listener(move |this, _, _, cx| {
                                this.close_other_inspector_tabs(&t2, cx);
                            }))
                        },
                    ),
                )
                .child(
                    item("ovf-close-right", t!("inspector-close-right"), !has_right).when(
                        has_right,
                        |this| {
                            this.on_click(cx.listener(move |this, _, _, cx| {
                                this.close_inspector_tabs_to_right(&t3, cx);
                            }))
                        },
                    ),
                )
                .child(div().my(px(4.)).h(px(1.)).bg(colors.border_variant));
        }

        menu = menu.child(
            item("ovf-close-all", t!("inspector-close-all"), tab_count == 0).when(
                tab_count > 0,
                |this| {
                    this.on_click(cx.listener(|this, _, _, cx| {
                        this.close_all_inspector_tabs(cx);
                    }))
                },
            ),
        );

        div()
            .absolute()
            .top_full()
            .right_0()
            .child(
                deferred(
                    anchored()
                        .anchor(gpui::Anchor::TopRight)
                        .snap_to_window_with_margin(px(8.))
                        .child(div().pt(px(4.)).child(menu)),
                )
                .with_priority(1),
            )
            .into_any_element()
    }

    pub(super) fn render_inspector_tab_context_menu(
        &self,
        ctx_menu: &InspectorTabContextMenu,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let pool = self.current_inspector_pool();
        let tab = ctx_menu.tab.clone();
        let has_others = pool.workspace.tabs().len() > 1;
        let has_right = pool.workspace.tabs_to_right_count(&tab) > 0;
        let workspace_dir = self.active_workspace_dir(cx);

        let item = |id: &'static str, label: String, disabled: bool| {
            h_flex()
                .id(id)
                .h(ui_px(28., cx))
                .px(px(8.))
                .rounded(px(5.))
                .when(!disabled, |this| {
                    this.cursor_pointer().hover(|s| s.bg(colors.element_hover))
                })
                .when(disabled, |this| this.opacity(0.45))
                .child(Label::new(label).size(LabelSize::Small))
        };

        let t_close = tab.clone();
        let t_others = tab.clone();
        let t_right = tab.clone();
        let mut menu = gpuicn::theme::primitives::surface::menu(
            v_flex().id("inspector-tab-ctx-menu").w(px(210.)).occlude(),
            cx.ui_theme(),
        )
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.inspector_tab_menu = None;
            cx.notify();
        }))
        .child(
            item("ctx-close", t!("inspector-close-tab"), false).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.close_inspector_tab(&t_close, cx);
                },
            )),
        )
        .child(
            item("ctx-close-others", t!("inspector-close-others"), !has_others).when(
                has_others,
                |this| {
                    this.on_click(cx.listener(move |this, _, _, cx| {
                        this.close_other_inspector_tabs(&t_others, cx);
                    }))
                },
            ),
        )
        .child(
            item("ctx-close-right", t!("inspector-close-right"), !has_right).when(
                has_right,
                |this| {
                    this.on_click(cx.listener(move |this, _, _, cx| {
                        this.close_inspector_tabs_to_right(&t_right, cx);
                    }))
                },
            ),
        )
        .child(
            item("ctx-close-all", t!("inspector-close-all"), false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.close_all_inspector_tabs(cx);
                },
            )),
        );

        match &tab {
            InspectorTab::File(path) => {
                let reveal_path = path.clone();
                let rel_text = relative_or_display(path, workspace_dir.as_deref());
                menu = menu
                    .child(div().my(px(4.)).h(px(1.)).bg(colors.border_variant))
                    .child(
                        item("ctx-reveal-file", t!("inspector-open-in-finder"), false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.inspector_tab_menu = None;
                                platform::reveal_in_file_manager(&reveal_path);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        item(
                            "ctx-copy-rel-path",
                            t!("inspector-copy-relative-path"),
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.inspector_tab_menu = None;
                            cx.write_to_clipboard(ClipboardItem::new_string(rel_text.clone()));
                            cx.notify();
                        })),
                    );
            }
            InspectorTab::Terminal(id) => {
                let term_id = *id;
                menu = menu
                    .child(div().my(px(4.)).h(px(1.)).bg(colors.border_variant))
                    .child(
                        item("ctx-term-restart", t!("terminal-restart"), false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.inspector_tab_menu = None;
                                if let Some(view) = this
                                    .current_inspector_pool()
                                    .terminals
                                    .get(&term_id)
                                    .map(|i| i.view.clone())
                                {
                                    view.update(cx, |panel, cx| panel.restart_shell(cx));
                                }
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        item("ctx-term-clear", t!("terminal-clear"), false).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.inspector_tab_menu = None;
                                if let Some(view) = this
                                    .current_inspector_pool()
                                    .terminals
                                    .get(&term_id)
                                    .map(|i| i.view.clone())
                                {
                                    view.update(cx, |panel, cx| panel.clear(cx));
                                }
                                cx.notify();
                            },
                        )),
                    );
            }
            InspectorTab::Sidecar(id) => {
                let sidecar_id = *id;
                let has_reply = pool
                    .sidecars
                    .get(&sidecar_id)
                    .and_then(|inst| inst.view.read(cx).latest_assistant_reply_text())
                    .is_some();
                menu = menu
                    .child(div().my(px(4.)).h(px(1.)).bg(colors.border_variant))
                    .child(
                        item(
                            "ctx-sidecar-send",
                            t!("sidecar-send-conclusion"),
                            !has_reply,
                        )
                        .when(has_reply, |this| {
                            this.on_click(cx.listener(move |this, _, _, cx| {
                                this.inspector_tab_menu = None;
                                let conclusion = this
                                    .current_inspector_pool()
                                    .sidecars
                                    .get(&sidecar_id)
                                    .and_then(|inst| {
                                        inst.view.read(cx).latest_assistant_reply_text()
                                    });
                                if let (Some(text), Some(main)) =
                                    (conclusion, this.active_chat.clone())
                                {
                                    main.update(cx, |chat, cx| {
                                        chat.attach_sidecar_conclusion(text, cx);
                                    });
                                    this.activate(main, cx);
                                }
                                cx.notify();
                            }))
                        }),
                    );
            }
            InspectorTab::Changes => {
                menu = menu
                    .child(div().my(px(4.)).h(px(1.)).bg(colors.border_variant))
                    .child(
                        item("ctx-refresh-diff", t!("changes-refresh"), false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.inspector_tab_menu = None;
                                this.refresh_diff(cx);
                                cx.notify();
                            }),
                        ),
                    );
            }
            InspectorTab::TurnReview { paths, .. } => {
                let joined = paths
                    .iter()
                    .map(|p| relative_or_display(p, workspace_dir.as_deref()))
                    .collect::<Vec<_>>()
                    .join("\n");
                menu = menu
                    .child(div().my(px(4.)).h(px(1.)).bg(colors.border_variant))
                    .child(
                        item("ctx-copy-turn-files", t!("inspector-copy-file-list"), false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.inspector_tab_menu = None;
                                cx.write_to_clipboard(ClipboardItem::new_string(joined.clone()));
                                cx.notify();
                            })),
                    )
                    .child(
                        item(
                            "ctx-turn-show-all",
                            t!("inspector-turn-review-show-all"),
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_inspector_tab(InspectorTab::Changes, cx);
                        })),
                    );
            }
            InspectorTab::Files | InspectorTab::SessionInfo => {}
        }

        deferred(
            anchored()
                .position(ctx_menu.position)
                .anchor(gpui::Anchor::TopLeft)
                .snap_to_window_with_margin(px(8.))
                .child(menu),
        )
        .with_priority(1)
        .into_any_element()
    }

    fn render_inspector_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let pool = self.current_inspector_pool();
        let Some(active) = pool.workspace.active() else {
            return self.render_inspector_empty(cx);
        };
        match active {
            InspectorTab::Files => AnyView::from(self.files_panel.clone())
                .cached(StyleRefinement::default().size_full())
                .into_any_element(),
            InspectorTab::Changes => AnyView::from(self.diff_panel.clone())
                .cached(StyleRefinement::default().size_full())
                .into_any_element(),
            InspectorTab::File(path) => match pool.files.get(path) {
                Some(view) => AnyView::from(view.clone())
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element(),
                None => self.render_inspector_empty(cx),
            },
            InspectorTab::TurnReview { id, .. } => match pool.turn_reviews.get(id) {
                Some(inst) => AnyView::from(inst.view.clone())
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element(),
                None => self.render_inspector_empty(cx),
            },
            InspectorTab::Terminal(id) => match pool.terminals.get(id) {
                Some(inst) => AnyView::from(inst.view.clone())
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element(),
                None => self.render_inspector_empty(cx),
            },
            InspectorTab::Sidecar(id) => match pool.sidecars.get(id) {
                Some(inst) => AnyView::from(inst.view.clone())
                    .cached(StyleRefinement::default().size_full())
                    .into_any_element(),
                None => self.render_inspector_empty(cx),
            },
            InspectorTab::SessionInfo => match &self.active_chat {
                Some(chat) => {
                    let snapshot = chat.read(cx).session_info_snapshot();
                    let section = pool.session_info_section;
                    let hub = cx.entity().downgrade();
                    render_session_info(
                        &snapshot,
                        section,
                        move |next, _, cx| {
                            let _ = hub.update(cx, |this, cx| {
                                this.current_inspector_pool_mut().session_info_section = next;
                                cx.notify();
                            });
                        },
                        cx,
                    )
                }
                None => {
                    use gpuicn::empty::{
                        Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant,
                    };
                    Empty::new()
                        .header(
                            EmptyHeader::new()
                                .media(
                                    EmptyMedia::new()
                                        .with_variant(EmptyMediaVariant::Icon)
                                        .child(
                                            Icon::new(IconName::Info)
                                                .size(IconSize::Medium)
                                                .color(Color::Muted),
                                        ),
                                )
                                .description(
                                    EmptyDescription::new().child(t!("session-info-no-session")),
                                ),
                        )
                        .into_any_element()
                }
            },
        }
    }

    fn render_inspector_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        use gpuicn::button::{Button as UiButton, ButtonSize as UiButtonSize, ButtonVariant};
        use gpuicn::empty::{
            Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant,
            EmptyTitle,
        };

        type QuickAction = Box<dyn Fn(&mut HubView, &mut Context<HubView>) + 'static>;
        let hub = cx.entity().downgrade();
        let pill = |id: &'static str, icon: IconName, label: String, on_click: QuickAction| {
            let hub = hub.clone();
            UiButton::new(id)
                .variant(ButtonVariant::Outline)
                .size(UiButtonSize::Sm)
                .child(
                    h_flex()
                        .gap(px(5.))
                        .child(Icon::new(icon).size(IconSize::XSmall).color(Color::Muted))
                        .child(Label::new(label).size(LabelSize::XSmall)),
                )
                .on_click(move |_, _, cx| {
                    let _ = hub.update(cx, |this, cx| on_click(this, cx));
                })
        };

        Empty::new()
            .header(
                EmptyHeader::new()
                    .media(
                        EmptyMedia::new()
                            .with_variant(EmptyMediaVariant::Icon)
                            .child(
                                Icon::new(IconName::PanelRight)
                                    .size(IconSize::Medium)
                                    .color(Color::Muted),
                            ),
                    )
                    .title(EmptyTitle::new().child(t!("inspector-empty-title")))
                    .description(EmptyDescription::new().child(t!("inspector-empty-about"))),
            )
            .content(
                EmptyContent::new().child(
                    h_flex()
                        .flex_wrap()
                        .justify_center()
                        .gap(px(6.))
                        .child(pill(
                            "empty-open-sidecar",
                            IconName::Sparkle,
                            t!("panel-sidecar"),
                            Box::new(|this, cx| {
                                let _ = this.open_new_sidecar_tab(cx);
                            }),
                        ))
                        .child(pill(
                            "empty-open-terminal",
                            IconName::Terminal,
                            t!("panel-terminal"),
                            Box::new(|this, cx| {
                                let _ = this.open_new_terminal_tab(cx);
                            }),
                        ))
                        .child(pill(
                            "empty-open-changes",
                            IconName::Diff,
                            t!("panel-changes"),
                            Box::new(|this, cx| {
                                this.open_inspector_tab(InspectorTab::Changes, cx);
                            }),
                        ))
                        .child(pill(
                            "empty-open-files",
                            IconName::Folder,
                            t!("panel-files"),
                            Box::new(|this, cx| {
                                this.open_inspector_tab(InspectorTab::Files, cx);
                            }),
                        ))
                        .child(pill(
                            "empty-open-session-info",
                            IconName::Info,
                            t!("inspector-tab-session-info"),
                            Box::new(|this, cx| {
                                this.open_inspector_tab(InspectorTab::SessionInfo, cx);
                            }),
                        )),
                ),
            )
            .into_any_element()
    }
}

fn relative_or_display(path: &Path, workspace: Option<&Path>) -> String {
    if let Some(root) = workspace
        && let Ok(rel) = path.strip_prefix(root)
    {
        return rel.display().to_string();
    }
    sessions::display_path(path)
}
