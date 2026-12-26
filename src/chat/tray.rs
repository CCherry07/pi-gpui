//! Unified detached Composer tray, urgent-priority collapse policy,
//! precise queue operations, extension widgets (`setWidget`), interrupted-run
//! recovery (`pendingRecovery`), Plan Ready CTA, Post-Turn strip, and 4-state
//! primary action cluster.

use super::permissions::PermissionMode;
use super::*;
use crate::settings::{PostTurnActionBar, SendKey, Settings};
use crate::trust::TrustState;

/// Resolved button visibility for the post-turn action strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PostTurnBarVisibility {
    pub visible: bool,
    pub show_review: bool,
    pub show_terminal: bool,
}

pub(super) fn post_turn_bar_visibility(
    cfg: PostTurnActionBar,
    is_local: bool,
) -> PostTurnBarVisibility {
    if !cfg.enabled {
        return PostTurnBarVisibility {
            visible: false,
            show_review: false,
            show_terminal: false,
        };
    }
    let show_review = cfg.review_changes;
    let show_terminal = cfg.terminal && is_local;
    PostTurnBarVisibility {
        visible: show_review || show_terminal,
        show_review,
        show_terminal,
    }
}

/// Unresolved interrupted-run recovery state reported by `pi-rs` `get_state`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PendingRecovery {
    pub summary: String,
    pub unresolved_tools: usize,
}

impl PendingRecovery {
    pub fn from_value(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        let unresolved_tools = obj
            .get("unresolvedTools")
            .or_else(|| obj.get("unresolvedToolCount"))
            .and_then(|v| {
                v.as_u64()
                    .map(|n| n as usize)
                    .or_else(|| v.as_array().map(Vec::len))
            })
            .unwrap_or(0);
        let summary = obj
            .get("summary")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                if unresolved_tools > 0 {
                    t!("chat-recovery-unresolved-tools", count = unresolved_tools)
                } else {
                    t!("chat-recovery-default-summary")
                }
            });
        Some(Self {
            summary,
            unresolved_tools,
        })
    }
}

/// Pure urgent-priority collapse policy matching Pie's `ComposerTrayCollapsePolicy`.
/// When an urgent prompt (permission approval or project trust decision) is active,
/// secondary tray sections fold into a compact single-line summary strip so the
/// urgent prompt and transcript remain readable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TrayCollapsePolicy {
    pub has_urgent: bool,
    pub pending_annotations: usize,
    pub queued_messages: usize,
    pub shows_plan_ready: bool,
    pub shows_post_turn: bool,
    pub user_expanded_secondary: bool,
}

impl TrayCollapsePolicy {
    pub fn has_secondary(self) -> bool {
        self.pending_annotations > 0
            || self.queued_messages > 0
            || self.shows_plan_ready
            || self.shows_post_turn
    }

    pub fn should_collapse_secondary(self) -> bool {
        self.has_urgent && self.has_secondary() && !self.user_expanded_secondary
    }

    pub fn summary_parts(self) -> Vec<String> {
        let mut parts = Vec::new();
        if self.pending_annotations > 0 {
            parts.push(t!(
                "tray-collapsed-annotations",
                count = self.pending_annotations
            ));
        }
        if self.queued_messages > 0 {
            parts.push(t!("tray-collapsed-queued", count = self.queued_messages));
        }
        if self.shows_plan_ready {
            parts.push(t!("chat-plan-ready"));
        }
        if self.shows_post_turn && parts.is_empty() {
            parts.push(t!("tray-collapsed-post-turn"));
        }
        parts
    }
}

/// Strips ANSI CSI/OSC escape sequences so extension widgets render cleanly.
pub(super) fn strip_ansi_escapes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            }
        } else {
            out.push(ch);
        }
    }
    out
}

impl ChatView {
    /// Queues composer text as a follow-up message (`⌥⏎`) via `pi-rs` `follow_up` RPC.
    pub(super) fn submit_follow_up(
        &mut self,
        _: &FollowUp,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.connection, Connection::Ready(_))
            || self.compacting
            || self.navigating.is_some()
        {
            return;
        }
        let text = self.composer.read(cx).submit_text();
        let message = text.trim();
        if message.is_empty() && self.composer_contexts.is_empty() {
            return;
        }
        let (sent, _kept) = slash::with_skills(message, &self.slash_commands);
        let sent = context_chips::serialize_contexts(&self.composer_contexts, &sent);
        let images: Vec<Picture> = attachments::image_paths_in(message)
            .into_iter()
            .map(Picture::File)
            .collect();
        let rpc_images: Vec<Value> = images.iter().filter_map(Picture::to_rpc_image).collect();
        let mut command = json!({ "type": "follow_up", "message": sent });
        if !rpc_images.is_empty() {
            command["images"] = json!(rpc_images);
        }
        match self.send(command) {
            Ok(_) => {
                self.composer.update(cx, |composer, cx| composer.clear(cx));
                self.composer_contexts.clear();
                self.inspecting_context_id = None;
                self.history_index = None;
                self.history_recalled = None;
                cx.emit(ChatEvent::Changed);
            }
            Err(error) => {
                let previous_len = self.rows.len();
                self.push_notice(Tone::Error, error);
                self.sync_list(previous_len, Vec::new());
            }
        }
        cx.notify();
    }

    /// Gracefully pauses a running turn (`⌥⌘P` -> `suspend`) when supported by `pi-rs`.
    pub(super) fn pause_run(
        &mut self,
        _: &PauseRun,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request_suspend(cx);
    }

    pub(super) fn request_suspend(&mut self, cx: &mut Context<Self>) {
        if !self.running || self.is_suspending {
            return;
        }
        if !self.capabilities.suspend {
            self.request_abort(cx);
            return;
        }
        self.is_suspending = true;
        if let Err(error) = self.send(json!({ "type": "suspend" })) {
            self.is_suspending = false;
            let previous_len = self.rows.len();
            self.push_notice(Tone::Error, error);
            self.sync_list(previous_len, Vec::new());
        }
        cx.notify();
    }

    /// Immediate force-abort (`⌘.` -> `abort`).
    pub(super) fn force_abort(
        &mut self,
        _: &ForceAbort,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request_abort(cx);
    }

    /// Resumes a suspended, stopped, or interrupted run.
    pub(super) fn request_resume(&mut self, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        let command = if self.is_suspended || self.pending_recovery.is_some() {
            "continue_suspended"
        } else if self.can_continue_stopped {
            "continue_stopped"
        } else {
            return;
        };
        match self.send(json!({ "type": command })) {
            Ok(_) => {
                self.is_suspended = false;
                self.is_suspending = false;
                self.can_continue_stopped = false;
                self.suspend_summary = None;
                self.pending_recovery = None;
                self.pending_prompt = true;
                cx.emit(ChatEvent::Changed);
            }
            Err(error) => {
                let previous_len = self.rows.len();
                self.push_notice(Tone::Error, error);
                self.sync_list(previous_len, Vec::new());
            }
        }
        cx.notify();
    }

    /// Abandons unresolved interrupted-run recovery state (`abandon_interrupted`).
    pub(super) fn abandon_interrupted(&mut self, cx: &mut Context<Self>) {
        if self.pending_recovery.is_none() {
            return;
        }
        match self.send(json!({ "type": "abandon_interrupted" })) {
            Ok(_) => {
                self.pending_recovery = None;
                self.is_suspended = false;
                self.can_continue_stopped = false;
                self.suspend_summary = None;
            }
            Err(error) => {
                let previous_len = self.rows.len();
                self.push_notice(Tone::Error, error);
                self.sync_list(previous_len, Vec::new());
            }
        }
        cx.notify();
    }

    fn clear_queues(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.send(json!({ "type": "clear_queue" })) {
            let previous_len = self.rows.len();
            self.push_notice(Tone::Error, error);
            self.sync_list(previous_len, Vec::new());
        } else {
            self.steering_queue.clear();
            self.follow_up_queue.clear();
        }
        cx.notify();
    }

    /// Rebuilds the backend queue after a local mutation (remove / edit / promote)
    /// so sibling queued prompts are preserved rather than wiped.
    fn sync_mutated_queues(
        &mut self,
        remaining_steer: Vec<String>,
        remaining_follow_up: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if let Err(error) = self.send(json!({ "type": "clear_queue" })) {
            let previous_len = self.rows.len();
            self.push_notice(Tone::Error, error);
            self.sync_list(previous_len, Vec::new());
            cx.notify();
            return;
        }
        self.steering_queue = remaining_steer.clone();
        self.follow_up_queue = remaining_follow_up.clone();
        for msg in remaining_steer {
            let _ = self.send(json!({ "type": "steer", "message": msg }));
        }
        for msg in remaining_follow_up {
            let _ = self.send(json!({ "type": "follow_up", "message": msg }));
        }
        cx.notify();
    }

    fn remove_queued_message(&mut self, is_steer: bool, index: usize, cx: &mut Context<Self>) {
        let mut steer = self.steering_queue.clone();
        let mut follow_up = self.follow_up_queue.clone();
        if is_steer {
            if index < steer.len() {
                steer.remove(index);
            }
        } else if index < follow_up.len() {
            follow_up.remove(index);
        }
        self.sync_mutated_queues(steer, follow_up, cx);
    }

    fn edit_queued_message(
        &mut self,
        is_steer: bool,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut steer = self.steering_queue.clone();
        let mut follow_up = self.follow_up_queue.clone();
        let extracted = if is_steer {
            (index < steer.len()).then(|| steer.remove(index))
        } else {
            (index < follow_up.len()).then(|| follow_up.remove(index))
        };
        let Some(text) = extracted else {
            return;
        };
        self.sync_mutated_queues(steer, follow_up, cx);
        self.composer
            .update(cx, |composer, cx| composer.set_text(text, cx));
        let focus = self.composer.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    fn steer_queued_message(&mut self, follow_up_index: usize, cx: &mut Context<Self>) {
        let mut steer = self.steering_queue.clone();
        let mut follow_up = self.follow_up_queue.clone();
        if follow_up_index >= follow_up.len() {
            return;
        }
        let promoted = follow_up.remove(follow_up_index);
        steer.push(promoted);
        self.sync_mutated_queues(steer, follow_up, cx);
    }

    fn execute_plan(&mut self, target_mode: PermissionMode, cx: &mut Context<Self>) {
        self.plan_ready = false;
        self.select_permission_mode(target_mode, cx);
        let prompt = t!("chat-plan-execute-prompt");
        self.send_message(prompt.clone(), prompt, Vec::new(), Origin::Composer, cx);
    }

    pub(super) fn has_urgent_tray_prompt(&self) -> bool {
        !self.pending_permissions.is_empty()
            || (self.trust_state == TrustState::Asked && !self.trust_banner_dismissed)
    }

    fn shows_plan_ready_banner(&self) -> bool {
        self.plan_ready
            && !self.running
            && self.current_permission_mode() == PermissionMode::Plan
    }

    fn shows_post_turn_strip(&self, cx: &App) -> bool {
        let is_local = !remote_path::is_remote(&self.workspace);
        let vis = post_turn_bar_visibility(Settings::get(cx).post_turn_action_bar, is_local);
        vis.visible
            && !self.running
            && !self.post_turn_files.is_empty()
            && self.dismissed_post_turn_anchor != Some(self.post_turn_anchor)
            && !self.shows_plan_ready_banner()
    }

    pub(super) fn tray_collapse_policy(&self, cx: &App) -> TrayCollapsePolicy {
        TrayCollapsePolicy {
            has_urgent: self.has_urgent_tray_prompt(),
            pending_annotations: self.pending_annotations.len(),
            queued_messages: self.steering_queue.len() + self.follow_up_queue.len(),
            shows_plan_ready: self.shows_plan_ready_banner(),
            shows_post_turn: self.shows_post_turn_strip(cx),
            user_expanded_secondary: self.secondary_tray_expanded,
        }
    }

    /// Renders all visible contextual banners inside ONE unified detached tray
    /// container above the composer, separated by crisp inset 1px hairlines,
    /// obeying urgent-priority collapse so approvals never get pushed offscreen.
    pub(super) fn render_unified_tray(
        &self,
        context_strip: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let colors = cx.theme().colors.clone();
        let policy = self.tray_collapse_policy(cx);
        let mut sections: Vec<AnyElement> = Vec::new();

        if let Some(approval) = self.render_permission_banner(cx) {
            sections.push(approval);
        }
        if let Some(widgets) = self.render_extension_widgets(cx) {
            sections.push(widgets);
        }
        if let Some(trust) = self.render_trust_banner(cx) {
            sections.push(trust);
        }

        if policy.should_collapse_secondary() {
            sections.push(self.render_collapsed_secondary_strip(policy.summary_parts(), cx));
        } else {
            if policy.has_urgent && policy.has_secondary() {
                sections.push(
                    h_flex()
                        .w_full()
                        .px(px(12.))
                        .py(px(4.))
                        .justify_end()
                        .child(
                            Button::new("tray-collapse-secondary", t!("tray-collapse-queued"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.secondary_tray_expanded = false;
                                    cx.notify();
                                })),
                        )
                        .into_any_element(),
                );
            }
            if let Some(recovery) = self.render_recovery_banner(cx) {
                sections.push(recovery);
            } else if let Some(resume) = self.render_run_resume_banner(cx) {
                sections.push(resume);
            }
            if let Some(plan) = self.render_plan_ready_banner(cx) {
                sections.push(plan);
            }
            if let Some(post_turn) = self.render_post_turn_strip(cx) {
                sections.push(post_turn);
            }
            if let Some(annotations) = self.render_pending_annotations_tray(cx) {
                sections.push(annotations);
            }
            if let Some(queue) = self.render_queue_tray(cx) {
                sections.push(queue);
            }
        }

        if let Some(strip) = context_strip {
            sections.push(strip);
        }

        if sections.is_empty() {
            return None;
        }

        let mut stack = v_flex()
            .id("composer-unified-tray")
            .w_full()
            .rounded(px(12.))
            .border_1()
            .border_color(colors.border_variant)
            .bg(colors.panel_background);

        for (index, section) in sections.into_iter().enumerate() {
            if index > 0 {
                stack = stack.child(div().h(px(1.)).mx(px(10.)).bg(colors.border_variant));
            }
            stack = stack.child(section);
        }

        Some(div().w_full().px(px(6.)).child(stack).into_any_element())
    }

    fn render_collapsed_secondary_strip(
        &self,
        parts: Vec<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let summary = parts.join(" · ");
        h_flex()
            .id("tray-collapsed-secondary")
            .w_full()
            .px(px(12.))
            .py(px(6.))
            .gap(px(8.))
            .child(
                Icon::new(IconName::Info)
                    .size(IconSize::XSmall)
                    .color(Color::Muted),
            )
            .child(
                div().flex_1().min_w(px(0.)).child(
                    Label::new(summary)
                        .size(LabelSize::XSmall)
                        .color(Color::Muted)
                        .truncate(),
                ),
            )
            .child(
                Button::new("tray-expand-secondary", t!("tray-show-secondary"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.secondary_tray_expanded = true;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_extension_widgets(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.extension_widgets.is_empty() {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let font = crate::settings::Settings::get(cx).buffer_font_family.clone();
        let widgets = self.extension_widgets.iter().map(|(key, lines)| {
            v_flex()
                .w_full()
                .gap(px(2.))
                .child(
                    Label::new(key.clone())
                        .size(LabelSize::XSmall)
                        .weight(FontWeight::SEMIBOLD)
                        .color(Color::Placeholder),
                )
                .children(lines.iter().map(|line| {
                    div()
                        .w_full()
                        .font_family(font.clone())
                        .text_size(ui_px(11.5, cx))
                        .text_color(colors.text_muted)
                        .child(strip_ansi_escapes(line))
                }))
        });

        Some(
            v_flex()
                .id("composer-extension-widgets")
                .w_full()
                .px(px(12.))
                .py(px(8.))
                .gap(px(6.))
                .children(widgets)
                .into_any_element(),
        )
    }

    fn render_recovery_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.running || self.pending_prompt {
            return None;
        }
        let recovery = self.pending_recovery.as_ref()?;
        Some(
            h_flex()
                .id("run-recovery-banner")
                .w_full()
                .px(px(12.))
                .py(px(8.))
                .gap(px(8.))
                .child(
                    Icon::new(IconName::Warning)
                        .size(IconSize::Small)
                        .color(Color::Warning),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(1.))
                        .child(
                            Label::new(t!("chat-recovery-title"))
                                .size(LabelSize::Small)
                                .weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            Label::new(recovery.summary.clone())
                                .size(LabelSize::XSmall)
                                .color(Color::Muted)
                                .truncate(),
                        ),
                )
                .child(
                    Button::new("recovery-discard-btn", t!("chat-recovery-discard"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Subtle)
                        .on_click(cx.listener(|this, _, _, cx| this.abandon_interrupted(cx))),
                )
                .child(
                    Button::new("recovery-resume-btn", t!("chat-resume"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Tinted(TintColor::Accent))
                        .on_click(cx.listener(|this, _, _, cx| this.request_resume(cx))),
                )
                .into_any_element(),
        )
    }

    fn render_queue_tray(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let total = self.steering_queue.len() + self.follow_up_queue.len();
        if total == 0 {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let is_running = self.running;

        let items: Vec<AnyElement> = self
            .steering_queue
            .iter()
            .enumerate()
            .map(|(local_idx, text)| (true, local_idx, text.clone()))
            .chain(
                self.follow_up_queue
                    .iter()
                    .enumerate()
                    .map(|(local_idx, text)| (false, local_idx, text.clone())),
            )
            .enumerate()
            .map(|(display_idx, (is_steer, local_idx, text))| {
                let preview = text.lines().next().unwrap_or(&text).trim().to_string();
                let badge_bg = if is_steer {
                    colors.warning_background
                } else {
                    colors.info_background
                };
                let badge_fg = if is_steer {
                    colors.warning
                } else {
                    colors.info
                };
                h_flex()
                    .id(("queue-item", display_idx))
                    .w_full()
                    .gap(px(6.))
                    .py(px(2.))
                    .child(
                        Label::new(format!("{}.", display_idx + 1))
                            .size(LabelSize::XSmall)
                            .color(Color::Placeholder),
                    )
                    .child(
                        div()
                            .px(px(5.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(badge_bg)
                            .text_size(ui_px(10., cx))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(badge_fg)
                            .child(if is_steer {
                                t!("chat-queue-steer-badge")
                            } else {
                                t!("chat-queue-followup-badge")
                            }),
                    )
                    .child(
                        div().flex_1().min_w(px(0.)).child(
                            Label::new(preview)
                                .size(LabelSize::XSmall)
                                .color(Color::Default)
                                .truncate(),
                        ),
                    )
                    .when(!is_steer && is_running, |this| {
                        this.child(
                            IconButton::new(("queue-steer", display_idx), IconName::ArrowUp)
                                .size(ButtonSize::Compact)
                                .icon_size(IconSize::XSmall)
                                .tooltip(Tooltip::text(t!("chat-queue-steer-now")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.steer_queued_message(local_idx, cx);
                                })),
                        )
                    })
                    .child(
                        IconButton::new(("queue-edit", display_idx), IconName::Pencil)
                            .size(ButtonSize::Compact)
                            .icon_size(IconSize::XSmall)
                            .tooltip(Tooltip::text(t!("chat-queue-edit")))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.edit_queued_message(is_steer, local_idx, window, cx);
                            })),
                    )
                    .child(
                        IconButton::new(("queue-remove", display_idx), IconName::Trash)
                            .size(ButtonSize::Compact)
                            .icon_size(IconSize::XSmall)
                            .tooltip(Tooltip::text(t!("chat-queue-remove")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_queued_message(is_steer, local_idx, cx);
                            })),
                    )
                    .into_any_element()
            })
            .collect();

        let list_body: AnyElement = if total > 3 {
            div()
                .id("queue-items-scroll")
                .w_full()
                .max_h(ui_px(132., cx))
                .overflow_y_scroll()
                .track_scroll(&self.queue_scroll)
                .child(v_flex().w_full().gap(px(2.)).children(items))
                .into_any_element()
        } else {
            v_flex().w_full().gap(px(2.)).children(items).into_any_element()
        };

        Some(
            v_flex()
                .id("composer-queue-tray")
                .w_full()
                .px(px(12.))
                .py(px(7.))
                .gap(px(4.))
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(6.))
                        .child(
                            Label::new(t!("chat-queue-header", count = total))
                                .size(LabelSize::XSmall)
                                .weight(FontWeight::SEMIBOLD)
                                .color(Color::Muted),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("queue-clear", t!("chat-queue-clear"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(|this, _, _, cx| this.clear_queues(cx))),
                        ),
                )
                .child(list_body)
                .into_any_element(),
        )
    }

    fn render_run_resume_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.running || (!self.is_suspended && !self.can_continue_stopped) {
            return None;
        }
        let paused = self.is_suspended;
        let title = if paused {
            t!("chat-paused-title")
        } else {
            t!("chat-stopped-title")
        };
        let action_label = if paused {
            t!("chat-resume")
        } else {
            t!("chat-continue")
        };
        Some(
            h_flex()
                .id("run-resume-banner")
                .w_full()
                .px(px(12.))
                .py(px(7.))
                .gap(px(8.))
                .child(Indicator::dot(if paused {
                    Color::Warning
                } else {
                    Color::Accent
                }))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(1.))
                        .child(
                            Label::new(title)
                                .size(LabelSize::Small)
                                .weight(FontWeight::SEMIBOLD),
                        )
                        .when_some(self.suspend_summary.clone(), |this, summary| {
                            this.child(
                                Label::new(summary)
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted)
                                    .truncate(),
                            )
                        }),
                )
                .child(
                    Button::new("resume-run-banner-btn", action_label)
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Tinted(TintColor::Accent))
                        .on_click(cx.listener(|this, _, _, cx| this.request_resume(cx))),
                )
                .into_any_element(),
        )
    }

    fn render_plan_ready_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.shows_plan_ready_banner() {
            return None;
        }
        Some(
            h_flex()
                .id("plan-ready-banner")
                .w_full()
                .flex_wrap()
                .px(px(12.))
                .py(px(7.))
                .gap(px(6.))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w(px(120.))
                        .gap(px(6.))
                        .child(
                            Icon::new(IconName::Sparkle)
                                .size(IconSize::XSmall)
                                .color(Color::Accent),
                        )
                        .child(
                            Label::new(t!("chat-plan-ready"))
                                .size(LabelSize::Small)
                                .weight(FontWeight::SEMIBOLD),
                        ),
                )
                .child(
                    Button::new("plan-keep", t!("chat-plan-keep-planning"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Subtle)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.plan_ready = false;
                            let focus = this.composer.read(cx).focus_handle(cx);
                            window.focus(&focus, cx);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("plan-exec-auto", t!("chat-plan-execute-auto"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Filled)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.execute_plan(PermissionMode::Auto, cx);
                        })),
                )
                .child(
                    Button::new("plan-exec-accept", t!("chat-plan-execute-accept-edits"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Tinted(TintColor::Accent))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.execute_plan(PermissionMode::AcceptEdits, cx);
                        })),
                )
                .into_any_element(),
        )
    }

    fn render_post_turn_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.shows_post_turn_strip(cx) {
            return None;
        }
        let count = self.post_turn_files.len();
        let anchor = self.post_turn_anchor;
        let is_local = !remote_path::is_remote(&self.workspace);
        let vis = post_turn_bar_visibility(Settings::get(cx).post_turn_action_bar, is_local);
        Some(
            h_flex()
                .id("post-turn-strip")
                .w_full()
                .px(px(12.))
                .py(px(6.))
                .gap(px(6.))
                .child(
                    Icon::new(IconName::Check)
                        .size(IconSize::XSmall)
                        .color(Color::Success),
                )
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        Label::new(t!("chat-post-turn-files", count = count))
                            .size(LabelSize::XSmall)
                            .weight(FontWeight::MEDIUM),
                    ),
                )
                .when(vis.show_review, |this| {
                    this.child(
                        Button::new("post-turn-review", t!("chat-post-turn-review"))
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Filled)
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(ChatEvent::ReviewChanges);
                            })),
                    )
                })
                .when(vis.show_terminal, |this| {
                    this.child(
                        Button::new("post-turn-terminal", t!("panel-terminal"))
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(ChatEvent::OpenTerminal);
                            })),
                    )
                })
                .child(
                    IconButton::new("post-turn-dismiss", IconName::Close)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.dismissed_post_turn_anchor = Some(anchor);
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    /// Pie-style single circular primary action button:
    /// - Running (suspend-capable, not yet draining): `⏸` pauses cleanly at the
    ///   next safepoint (`suspend`).
    /// - Running & draining (`is_suspending`): morphs into a red-tinted `⏹` so a
    ///   second click force-stops immediately (`abort`).
    /// - Running (legacy runtime without suspend): `⏹` stops immediately.
    /// - Idle, empty & resumable: `▶` resumes paused/stopped/interrupted runs.
    /// - Idle (with text or empty resting): `↑` sends.
    ///
    /// While running with text in the box, `Queue (⌥⏎)` and `Steer (⏎)` appear
    /// beside the single Pause/Stop button.
    pub(super) fn render_composer_primary_actions(
        &self,
        plugin_buttons: Vec<AnyElement>,
        has_text: bool,
        ready: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let resumable = !self.running
            && (self.is_suspended
                || self.can_continue_stopped
                || self.pending_recovery.is_some());

        let primary: AnyElement = if self.running {
            let can_pause = self.capabilities.suspend && !self.is_suspending;
            if can_pause {
                h_flex()
                    .id("primary-pause")
                    .justify_center()
                    .size(ui_px(28., cx))
                    .rounded(px(999.))
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.element_background)
                    .hover(|style| style.bg(colors.element_hover))
                    .active(|style| style.bg(colors.element_active))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .tooltip(Tooltip::with_keys(t!("chat-pause-tooltip"), "⌥⌘P"))
                    .on_click(cx.listener(|this, _, _, cx| this.request_suspend(cx)))
                    .child(
                        Icon::new(IconName::Pause)
                            .size(IconSize::Small)
                            .color(Color::Default),
                    )
                    .into_any_element()
            } else {
                let draining = self.is_suspending;
                let tooltip = if draining {
                    Tooltip::with_keys(t!("chat-pausing-force-stop-tooltip"), "Esc")
                } else {
                    Tooltip::with_keys(t!("chat-stop"), "Esc")
                };
                h_flex()
                    .id("primary-stop")
                    .justify_center()
                    .size(ui_px(28., cx))
                    .rounded(px(999.))
                    .border_1()
                    .border_color(colors.error.opacity(if draining { 0.55 } else { 0.35 }))
                    .bg(colors.error_background)
                    .hover(|style| {
                        style.bg(colors.error_background.blend(colors.error.opacity(0.16)))
                    })
                    .active(|style| {
                        style.bg(colors.error_background.blend(colors.error.opacity(0.28)))
                    })
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .tooltip(tooltip)
                    .on_click(cx.listener(|this, _, _, cx| this.request_abort(cx)))
                    .child(
                        Icon::new(IconName::Stop)
                            .size(IconSize::XSmall)
                            .color(Color::Error),
                    )
                    .into_any_element()
            }
        } else if resumable && !has_text && ready {
            let label = if self.is_suspended || self.pending_recovery.is_some() {
                t!("chat-resume")
            } else {
                t!("chat-continue")
            };
            h_flex()
                .id("primary-resume")
                .justify_center()
                .size(ui_px(28., cx))
                .rounded(px(999.))
                .border_1()
                .border_color(colors.info.opacity(0.4))
                .bg(colors.info_background)
                .hover(|style| style.bg(colors.info_background.blend(colors.info.opacity(0.16))))
                .active(|style| style.bg(colors.info_background.blend(colors.info.opacity(0.28))))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .tooltip(Tooltip::text(label))
                .on_click(cx.listener(|this, _, _, cx| this.request_resume(cx)))
                .child(
                    Icon::new(IconName::Play)
                        .size(IconSize::XSmall)
                        .color(Color::Accent),
                )
                .into_any_element()
        } else {
            let enabled = has_text && ready;
            let loading = (self.pending_prompt || self.promoting_worktree) && !self.running;
            let send_key_hint = match Settings::get(cx).send_key {
                SendKey::Return => "Enter",
                SendKey::ModReturn => "⌘⏎",
            };
            h_flex()
                .id("primary-send")
                .justify_center()
                .size(ui_px(28., cx))
                .rounded(px(999.))
                .when(!enabled, |this| {
                    this.border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.element_background)
                        .opacity(0.6)
                })
                .when(enabled, |this| {
                    this.bg(colors.text)
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.text.opacity(0.84)))
                        .active(|style| style.bg(colors.text.opacity(0.72)))
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .on_click(
                            cx.listener(|this, _, window, cx| this.submit_composer(window, cx)),
                        )
                })
                .tooltip(Tooltip::with_keys(t!("chat-send"), send_key_hint))
                .child(if loading {
                    Spinner::new()
                        .size(IconSize::XSmall)
                        .color(Color::Accent)
                        .into_any_element()
                } else if enabled {
                    gpui::svg()
                        .path(IconName::ArrowUp.path())
                        .size(ui_px(14., cx))
                        .text_color(colors.editor_background)
                        .into_any_element()
                } else {
                    Icon::new(IconName::ArrowUp)
                        .size(IconSize::Small)
                        .color(Color::Muted)
                        .into_any_element()
                })
                .into_any_element()
        };

        h_flex()
            .gap(px(5.))
            .children(plugin_buttons)
            .when(self.running && has_text && ready, |this| {
                this.child(
                    Button::new("follow-up", t!("chat-follow-up"))
                        .size(ButtonSize::Medium)
                        .style(ButtonStyle::Outlined)
                        .tooltip(Tooltip::with_keys(t!("chat-follow-up"), "⌥⏎"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_follow_up(&FollowUp, window, cx)
                        })),
                )
                .child(
                    h_flex()
                        .id("steer-send")
                        .justify_center()
                        .size(ui_px(28., cx))
                        .rounded(px(999.))
                        .bg(colors.text)
                        .hover(|style| style.bg(colors.text.opacity(0.84)))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .tooltip(Tooltip::with_keys(t!("chat-steer-the-run"), "Enter"))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.submit_composer(window, cx)),
                        )
                        .child(
                            gpui::svg()
                                .path(IconName::ArrowUp.path())
                                .size(ui_px(14., cx))
                                .text_color(colors.editor_background),
                        ),
                )
            })
            .child(primary)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urgent_prompt_collapses_secondary_tray_sections() {
        let mut policy = TrayCollapsePolicy {
            has_urgent: true,
            pending_annotations: 2,
            queued_messages: 1,
            shows_plan_ready: true,
            shows_post_turn: false,
            user_expanded_secondary: false,
        };
        assert!(policy.has_secondary());
        assert!(policy.should_collapse_secondary());
        assert_eq!(policy.summary_parts().len(), 3);

        policy.user_expanded_secondary = true;
        assert!(!policy.should_collapse_secondary());

        policy.has_urgent = false;
        policy.user_expanded_secondary = false;
        assert!(!policy.should_collapse_secondary());
    }

    #[test]
    fn strips_ansi_csi_and_osc_escapes() {
        let raw = "\x1b[32mOK\x1b[0m \x1b]0;title\x07ready";
        assert_eq!(strip_ansi_escapes(raw), "OK ready");
    }

    #[test]
    fn parses_pending_recovery_payload() {
        let payload = json!({ "summary": "Tool bash interrupted", "unresolvedTools": 2 });
        let rec = PendingRecovery::from_value(&payload).expect("recovery");
        assert_eq!(rec.summary, "Tool bash interrupted");
        assert_eq!(rec.unresolved_tools, 2);
    }

    #[test]
    fn post_turn_bar_respects_enabled_and_per_button_flags() {
        use crate::settings::PostTurnActionBar;

        let disabled = PostTurnActionBar {
            enabled: false,
            review_changes: true,
            terminal: true,
        };
        assert_eq!(
            post_turn_bar_visibility(disabled, true),
            PostTurnBarVisibility {
                visible: false,
                show_review: false,
                show_terminal: false,
            }
        );

        let review_only = PostTurnActionBar {
            enabled: true,
            review_changes: true,
            terminal: false,
        };
        assert_eq!(
            post_turn_bar_visibility(review_only, true),
            PostTurnBarVisibility {
                visible: true,
                show_review: true,
                show_terminal: false,
            }
        );

        let none_enabled = PostTurnActionBar {
            enabled: true,
            review_changes: false,
            terminal: false,
        };
        assert!(!post_turn_bar_visibility(none_enabled, true).visible);

        // Remote sessions never show local Terminal button.
        let both = PostTurnActionBar::default();
        assert_eq!(
            post_turn_bar_visibility(both, false),
            PostTurnBarVisibility {
                visible: true,
                show_review: true,
                show_terminal: false,
            }
        );
    }
}
