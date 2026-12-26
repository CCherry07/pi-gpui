//! `pi-rs` native permissions: 6 risk-ordered permission modes, composer
//! mode pill + popover, destructive shell segment scanner, inline approval
//! banner, and project trust tray.

use gpui::{Hsla, div, prelude::*, px};

use super::*;
use crate::trust::{self, TrustState};

/// Risk-ordered permission modes exposed by `pi-rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionMode {
    Plan,
    DontAsk,
    Default,
    AcceptEdits,
    Auto,
    Bypass,
}

impl PermissionMode {
    /// Display order in the popover: safest / read-only at top, highest
    /// autonomy / operational risk at the bottom.
    pub const POPOVER_ORDER: [Self; 6] = [
        Self::Plan,
        Self::DontAsk,
        Self::Default,
        Self::AcceptEdits,
        Self::Auto,
        Self::Bypass,
    ];

    pub fn from_wire(value: &str) -> Option<Self> {
        match crate::pi_config::permissions::normalize_mode_kebab(value)? {
            "plan" => Some(Self::Plan),
            "dont-ask" => Some(Self::DontAsk),
            "default" => Some(Self::Default),
            "accept-edits" => Some(Self::AcceptEdits),
            "auto" => Some(Self::Auto),
            "bypass" => Some(Self::Bypass),
            _ => None,
        }
    }

    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::DontAsk => "dont-ask",
            Self::Default => "default",
            Self::AcceptEdits => "accept-edits",
            Self::Auto => "auto",
            Self::Bypass => "bypass",
        }
    }

    /// Operational risk scale from 0 (read-only / fail-closed) to 4 (bypass).
    pub fn risk_level(self) -> u8 {
        match self {
            Self::Plan | Self::DontAsk => 0,
            Self::Default => 1,
            Self::AcceptEdits => 2,
            Self::Auto => 3,
            Self::Bypass => 4,
        }
    }

    pub fn title(self) -> String {
        match self {
            Self::Plan => t!("perm-mode-plan"),
            Self::DontAsk => t!("perm-mode-dont-ask"),
            Self::Default => t!("perm-mode-default"),
            Self::AcceptEdits => t!("perm-mode-accept-edits"),
            Self::Auto => t!("perm-mode-auto"),
            Self::Bypass => t!("perm-mode-bypass"),
        }
    }

    pub fn short_label(self) -> String {
        match self {
            Self::Plan => t!("perm-mode-plan-short"),
            Self::DontAsk => t!("perm-mode-dont-ask-short"),
            Self::Default => t!("perm-mode-default-short"),
            Self::AcceptEdits => t!("perm-mode-accept-edits-short"),
            Self::Auto => t!("perm-mode-auto-short"),
            Self::Bypass => t!("perm-mode-bypass-short"),
        }
    }

    pub fn description(self) -> String {
        match self {
            Self::Plan => t!("perm-mode-plan-desc"),
            Self::DontAsk => t!("perm-mode-dont-ask-desc"),
            Self::Default => t!("perm-mode-default-desc"),
            Self::AcceptEdits => t!("perm-mode-accept-edits-desc"),
            Self::Auto => t!("perm-mode-auto-desc"),
            Self::Bypass => t!("perm-mode-bypass-desc"),
        }
    }

    pub fn tint(self, colors: &crate::ui::ThemeColors) -> Hsla {
        match self {
            Self::Plan => colors.info,
            Self::DontAsk => colors.text_muted,
            Self::Default => colors.text_accent,
            Self::AcceptEdits => colors.success,
            Self::Auto => colors.warning,
            Self::Bypass => colors.error,
        }
    }

    #[allow(dead_code)]
    pub fn next_in_cycle(self) -> Self {
        let index = Self::POPOVER_ORDER
            .iter()
            .position(|mode| *mode == self)
            .unwrap_or(0);
        Self::POPOVER_ORDER[(index + 1) % Self::POPOVER_ORDER.len()]
    }
}

/// Interactive tool approval request pushed by `pi-rs` (`permission_request`).
#[derive(Clone, Debug)]
pub(super) struct PermissionRequest {
    pub id: String,
    #[allow(dead_code)]
    pub tool_call_id: String,
    pub tool_name: String,
    pub args: Value,
    pub summary: String,
    pub risk: String,
    #[allow(dead_code)]
    pub mode: String,
    pub suggested_rule: Option<String>,
    pub is_subagent: bool,
}

impl PermissionRequest {
    pub fn from_record(record: &Value) -> Option<Self> {
        let id = record["id"].as_str()?.to_string();
        Some(Self {
            id,
            tool_call_id: record["toolCallId"].as_str().unwrap_or_default().to_string(),
            tool_name: record["toolName"].as_str().unwrap_or("tool").to_string(),
            args: record["args"].clone(),
            summary: record["summary"].as_str().unwrap_or_default().to_string(),
            risk: record["risk"].as_str().unwrap_or("medium").to_string(),
            mode: record["mode"].as_str().unwrap_or_default().to_string(),
            suggested_rule: record["suggestedRule"]
                .as_str()
                .map(str::trim)
                .filter(|rule| !rule.is_empty())
                .map(str::to_string),
            is_subagent: record["isSubagent"].as_bool().unwrap_or(false),
        })
    }

    /// Extracts the most informative single argument for previewing the call.
    pub fn primary_detail(&self) -> String {
        for key in ["command", "path", "file_path", "url", "pattern", "query"] {
            if let Some(value) = self.args[key].as_str().map(str::trim)
                && !value.is_empty()
            {
                return value.to_string();
            }
        }
        if !self.summary.trim().is_empty() {
            return self.summary.clone();
        }
        self.tool_name.clone()
    }

    pub fn destructive_segments(&self) -> Vec<&'static str> {
        if is_shell_tool(&self.tool_name) {
            detect_destructive_shell_segments(&self.primary_detail())
        } else {
            Vec::new()
        }
    }

    pub fn file_diff_preview(&self) -> Option<PermissionDiffPreview> {
        extract_file_diff_preview(&self.tool_name, &self.args)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DiffLineKind {
    Added,
    Removed,
    Context,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PermissionDiffPreview {
    pub path: String,
    pub lines: Vec<(DiffLineKind, String)>,
    pub truncated: usize,
}

pub(super) fn extract_file_diff_preview(
    tool_name: &str,
    args: &Value,
) -> Option<PermissionDiffPreview> {
    const MAX_PREVIEW_LINES: usize = 16;
    let lower = tool_name.to_ascii_lowercase();
    let is_write_tool = matches!(
        lower.as_str(),
        "edit" | "write" | "patch" | "apply_patch" | "multi_edit" | "replace_file_content"
    ) || lower.ends_with("_edit")
        || lower.ends_with("_write");
    if !is_write_tool {
        return None;
    }

    let path = args["path"]
        .as_str()
        .or_else(|| args["file_path"].as_str())
        .or_else(|| args["target_file"].as_str())
        .unwrap_or(tool_name)
        .to_string();

    let mut all_lines: Vec<(DiffLineKind, String)> = Vec::new();
    let old_text = args["oldText"]
        .as_str()
        .or_else(|| args["old_text"].as_str())
        .or_else(|| args["old_string"].as_str());
    let new_text = args["newText"]
        .as_str()
        .or_else(|| args["new_text"].as_str())
        .or_else(|| args["new_string"].as_str());

    if old_text.is_some() || new_text.is_some() {
        for line in old_text.unwrap_or_default().lines() {
            all_lines.push((DiffLineKind::Removed, line.to_string()));
        }
        for line in new_text.unwrap_or_default().lines() {
            all_lines.push((DiffLineKind::Added, line.to_string()));
        }
    } else if let Some(diff) = args["diff"].as_str().or_else(|| args["patch"].as_str()) {
        for line in diff.lines() {
            let kind = if line.starts_with('+') && !line.starts_with("+++") {
                DiffLineKind::Added
            } else if line.starts_with('-') && !line.starts_with("---") {
                DiffLineKind::Removed
            } else {
                DiffLineKind::Context
            };
            all_lines.push((kind, line.to_string()));
        }
    } else if let Some(content) = args["content"].as_str() {
        for line in content.lines() {
            all_lines.push((DiffLineKind::Added, line.to_string()));
        }
    }

    if all_lines.is_empty() {
        return None;
    }
    let truncated = all_lines.len().saturating_sub(MAX_PREVIEW_LINES);
    all_lines.truncate(MAX_PREVIEW_LINES);
    Some(PermissionDiffPreview {
        path,
        lines: all_lines,
        truncated,
    })
}

#[derive(Clone, Debug)]
pub(super) enum PermissionDecision {
    AllowOnce,
    AllowSession,
    AllowAlways(Option<String>),
    Reject(Option<String>),
}

fn is_shell_tool(tool_name: &str) -> bool {
    let lower = tool_name.to_ascii_lowercase();
    lower == "bash"
        || lower == "shell"
        || lower == "run_command"
        || lower.ends_with("_bash")
        || lower.ends_with("_shell")
}

/// Detects potentially destructive shell command segments matching Pie's
/// `PermissionApprovalBanner` safety scanner.
pub fn detect_destructive_shell_segments(command: &str) -> Vec<&'static str> {
    let lower = command.to_ascii_lowercase();
    let mut hits = Vec::new();
    type DestructiveCheck = (&'static str, fn(&str) -> bool);
    let checks: &[DestructiveCheck] = &[
        ("sudo", |s| s.split_whitespace().any(|tok| tok == "sudo")),
        ("rm -r/-f", |s| {
            s.contains("rm -rf")
                || s.contains("rm -fr")
                || s.contains("rm -r ")
                || s.contains("rm -f ")
        }),
        ("git push --force", |s| {
            s.contains("git push") && (s.contains("--force") || s.contains(" -f"))
        }),
        ("git reset --hard", |s| s.contains("git reset --hard")),
        ("git clean -f", |s| {
            s.contains("git clean") && (s.contains("-f") || s.contains("-fd") || s.contains("-fx"))
        }),
        ("chmod 777", |s| {
            s.contains("chmod 777") || s.contains("chmod -r 777") || s.contains("chmod a+rwx")
        }),
        ("dd / mkfs", |s| s.contains("dd if=") || s.contains("mkfs")),
        ("pipe to shell", |s| {
            (s.contains("curl ") || s.contains("wget "))
                && (s.contains("| sh") || s.contains("| bash") || s.contains("| zsh"))
        }),
        ("kill -9", |s| {
            s.contains("kill -9") || s.contains("killall ") || s.contains("pkill -9")
        }),
        ("SQL destructive DDL/DML", |s| {
            s.contains("drop table")
                || s.contains("drop database")
                || s.contains("truncate table")
                || s.contains("delete from")
        }),
    ];
    for (label, pred) in checks {
        if pred(&lower) {
            hits.push(*label);
        }
    }
    hits
}

impl ChatView {
    pub(super) fn current_permission_mode(&self) -> PermissionMode {
        self.permission_mode
            .as_deref()
            .and_then(PermissionMode::from_wire)
            .unwrap_or(PermissionMode::Default)
    }

    pub(super) fn toggle_permission_picker(
        &mut self,
        _: &TogglePermissionPicker,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.capabilities.permissions {
            return;
        }
        if self.permission_picker_open {
            self.permission_picker_open = false;
            self.permission_picker_closed_at = Some(Instant::now());
        } else if self
            .permission_picker_closed_at
            .is_none_or(|at| at.elapsed() > PICKER_REOPEN_GUARD)
        {
            self.permission_picker_open = true;
            self.usage_open = false;
            self.model_picker = None;
        }
        cx.notify();
    }

    pub(super) fn close_permission_picker(&mut self, cx: &mut Context<Self>) {
        if self.permission_picker_open {
            self.permission_picker_open = false;
            self.permission_picker_closed_at = Some(Instant::now());
            cx.notify();
        }
    }

    pub(super) fn select_permission_mode(&mut self, mode: PermissionMode, cx: &mut Context<Self>) {
        self.permission_picker_open = false;
        self.permission_picker_closed_at = Some(Instant::now());
        let wire = mode.as_wire();
        self.permission_mode = Some(wire.to_string());
        if mode != PermissionMode::Plan {
            self.plan_ready = false;
        }
        if let Err(error) = self.send(json!({
            "type": "set_permission_mode",
            "mode": wire,
        })) {
            let previous_len = self.rows.len();
            self.push_notice(Tone::Error, error);
            self.sync_list(previous_len, Vec::new());
        }
        cx.notify();
    }

    pub(super) fn respond_permission(
        &mut self,
        request_id: &str,
        decision: PermissionDecision,
        cx: &mut Context<Self>,
    ) {
        let mut payload = json!({
            "type": "permission_response",
            "id": request_id,
        });
        match decision {
            PermissionDecision::AllowOnce => {
                payload["decision"] = json!("allow_once");
            }
            PermissionDecision::AllowSession => {
                payload["decision"] = json!("allow_session");
            }
            PermissionDecision::AllowAlways(rule) => {
                payload["decision"] = json!("allow_always");
                if let Some(rule) = rule {
                    payload["rule"] = json!(rule);
                }
            }
            PermissionDecision::Reject(reason) => {
                payload["decision"] = json!("reject");
                if let Some(reason) = reason.filter(|text| !text.trim().is_empty()) {
                    payload["reason"] = json!(reason);
                }
            }
        }
        if let Err(error) = self.send(payload) {
            let previous_len = self.rows.len();
            self.push_notice(Tone::Error, error);
            self.sync_list(previous_len, Vec::new());
            cx.notify();
            return;
        }
        self.pending_permissions.retain(|req| req.id != request_id);
        self.permission_details_open = false;
        self.permission_reject_reason_open = false;
        self.permission_reject_input
            .update(cx, |input, cx| input.clear(cx));
        cx.emit(ChatEvent::Changed);
        cx.notify();
    }

    pub(super) fn approve_once_shortcut(
        &mut self,
        _: &ApproveOnce,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.pending_permissions.first().map(|req| req.id.clone()) {
            self.respond_permission(&id, PermissionDecision::AllowOnce, cx);
        }
    }

    pub(super) fn approve_session_shortcut(
        &mut self,
        _: &ApproveSession,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.pending_permissions.first().map(|req| req.id.clone()) {
            self.respond_permission(&id, PermissionDecision::AllowSession, cx);
        }
    }

    pub(super) fn reject_permission_shortcut(
        &mut self,
        _: &RejectPermission,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(id) = self.pending_permissions.first().map(|req| req.id.clone()) {
            self.respond_permission(&id, PermissionDecision::Reject(None), cx);
        }
    }

    /// Single-key quick approval (`Y`/`S`/`A`/`N`/`R`/`D`) when an approval card
    /// is visible and focus is not inside any editable text input.
    pub(super) fn handle_permission_quick_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(req) = self.pending_permissions.first().cloned() else {
            return false;
        };
        let mods = event.keystroke.modifiers;
        if mods.control || mods.alt || mods.platform || mods.function {
            return false;
        }
        if self.composer.read(cx).focus_handle(cx).is_focused(window)
            || self
                .permission_reject_input
                .read(cx)
                .focus_handle(cx)
                .is_focused(window)
        {
            return false;
        }
        match event.keystroke.key.as_str() {
            "y" => {
                self.respond_permission(&req.id, PermissionDecision::AllowOnce, cx);
                true
            }
            "s" => {
                self.respond_permission(&req.id, PermissionDecision::AllowSession, cx);
                true
            }
            "a" => {
                self.respond_permission(
                    &req.id,
                    PermissionDecision::AllowAlways(req.suggested_rule.clone()),
                    cx,
                );
                true
            }
            "n" => {
                self.respond_permission(&req.id, PermissionDecision::Reject(None), cx);
                true
            }
            "r" => {
                self.permission_reject_reason_open = !self.permission_reject_reason_open;
                if self.permission_reject_reason_open {
                    let focus = self.permission_reject_input.read(cx).focus_handle(cx);
                    window.focus(&focus, cx);
                }
                cx.notify();
                true
            }
            "d" => {
                self.permission_details_open = !self.permission_details_open;
                cx.notify();
                true
            }
            _ => false,
        }
    }

    pub(super) fn refresh_trust_state(&mut self) {
        let agent_dir = trust::default_agent_directory(&self.installation.launch);
        self.trust_state = trust::evaluate(
            &self.workspace,
            agent_dir.as_deref(),
            self.trust_session_override,
        );
        self.extra_launch_args = trust::launch_args(
            &self.workspace,
            agent_dir.as_deref(),
            self.trust_session_override,
        );
    }

    pub(super) fn apply_trust_decision(
        &mut self,
        trusted: bool,
        remember: bool,
        use_parent: bool,
        cx: &mut Context<Self>,
    ) {
        let agent_dir = trust::default_agent_directory(&self.installation.launch);
        if remember {
            let target = if use_parent {
                self.workspace
                    .parent()
                    .unwrap_or(self.workspace.as_path())
                    .to_path_buf()
            } else {
                self.workspace.clone()
            };
            if let Some(agent_dir) = agent_dir.as_deref()
                && let Err(error) = trust::set_decision(&target, agent_dir, Some(trusted))
            {
                let previous_len = self.rows.len();
                self.push_notice(Tone::Error, error.to_string());
                self.sync_list(previous_len, Vec::new());
                cx.notify();
                return;
            }
            self.trust_session_override = None;
        } else {
            self.trust_session_override = Some(trusted);
        }
        self.trust_banner_dismissed = !trusted;
        self.refresh_trust_state();
        let installation = self.installation.clone();
        self.restart(installation, cx);
        cx.notify();
    }

    /// Risk-calibrated permission pill + popover in the composer toolbar.
    /// Falls back to a compact Project Access chip on older `pi` versions or
    /// when trust needs attention.
    pub(super) fn render_permission_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.capabilities.permissions {
            return self.render_fallback_access_chip(cx);
        }
        let colors = cx.theme().colors.clone();
        let mode = self.current_permission_mode();
        let tint = mode.tint(&colors);
        let pending = self.pending_permissions.len();
        let open = self.permission_picker_open;

        let chip = h_flex()
            .id("permission-chip")
            .gap(px(5.))
            .h(ui_px(22., cx))
            .px(px(7.))
            .rounded(px(5.))
            .border_1()
            .border_color(tint.opacity(if open { 0.42 } else { 0.2 }))
            .bg(tint.opacity(if open { 0.12 } else { 0.055 }))
            .hover(|style| style.bg(tint.opacity(0.11)))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_permission_picker(&TogglePermissionPicker, window, cx)
            }))
            .tooltip(Tooltip::with_keys(
                t!("perm-mode-tooltip", mode = mode.title()),
                "⇧⌘A",
            ))
            .child(div().size(ui_px(5., cx)).rounded(px(999.)).bg(tint.opacity(0.85)))
            .child(
                div()
                    .text_size(ui_px(11., cx))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tint.opacity(0.92))
                    .child(mode.short_label()),
            )
            .when(pending > 0, |this| {
                this.child(
                    div()
                        .px(px(4.))
                        .rounded(px(999.))
                        .bg(colors.warning)
                        .text_size(ui_px(10., cx))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.editor_background)
                        .child(pending.to_string()),
                )
            });

        let popover = open.then(|| self.render_permission_popover(cx));
        Some(
            div()
                .relative()
                .flex_none()
                .child(chip)
                .when_some(popover, |this, popover| {
                    this.child(
                        div().absolute().top_0().left_0().child(
                            deferred(
                                anchored()
                                    .anchor(Anchor::BottomLeft)
                                    .snap_to_window_with_margin(px(8.))
                                    .child(div().pb(px(6.)).child(popover)),
                            )
                            .with_priority(1),
                        ),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_permission_popover(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let active = self.current_permission_mode();

        let rows = PermissionMode::POPOVER_ORDER
            .into_iter()
            .enumerate()
            .map(|(index, mode)| {
                let selected = mode == active;
                let tint = mode.tint(&colors);
                let risk = mode.risk_level();
                let pips = h_flex().gap(px(2.)).children((0..4u8).map(|pip| {
                    div()
                        .size(ui_px(4., cx))
                        .rounded(px(999.))
                        .bg(if pip < risk {
                            tint
                        } else {
                            colors.border
                        })
                }));

                h_flex()
                    .id(("perm-mode-option", index))
                    .w_full()
                    .px(px(8.))
                    .py(px(6.))
                    .gap(px(8.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(selected, |this| {
                        this.bg(tint.opacity(0.12))
                            .border_1()
                            .border_color(tint.opacity(0.32))
                    })
                    .hover(|style| style.bg(colors.element_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_permission_mode(mode, cx);
                    }))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(1.))
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .text_size(ui_px(12.5, cx))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(if selected { tint } else { colors.text })
                                            .child(mode.title()),
                                    )
                                    .child(pips),
                            )
                            .child(
                                Label::new(mode.description())
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted),
                            ),
                    )
                    .when(selected, |this| {
                        this.child(Icon::new(IconName::Check).size(IconSize::XSmall).color(Color::Accent))
                    })
            });

        gpuicn::theme::primitives::surface::popover(
            v_flex()
                .id("permission-popover")
                .occlude()
                .w(px(300.))
                .p(px(8.))
                .gap(px(4.)),
            cx.ui_theme(),
        )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_permission_picker(cx)))
            .child(
                v_flex()
                    .px(px(6.))
                    .pb(px(4.))
                    .gap(px(2.))
                    .child(
                        Label::new(t!("perm-popover-title"))
                            .size(LabelSize::Small)
                            .weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        Label::new(t!("perm-popover-subtitle"))
                            .size(LabelSize::XSmall)
                            .color(Color::Placeholder),
                    ),
            )
            .children(rows)
            .child(div().h(px(1.)).mx(px(4.)).my(px(2.)).bg(colors.border_variant))
            .child(self.render_popover_project_access_card(cx))
            .child(
                h_flex()
                    .w_full()
                    .px(px(6.))
                    .pt(px(2.))
                    .child(
                        Label::new(if self.permission_rule_count == 0 {
                            t!("perm-rules-none")
                        } else {
                            t!("perm-rules-count", count = self.permission_rule_count)
                        })
                        .size(LabelSize::XSmall)
                        .color(Color::Placeholder),
                    ),
            )
            .into_any_element()
    }

    fn render_popover_project_access_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let (status_label, status_color) = match self.trust_state {
            TrustState::Trusted | TrustState::NotRequired => {
                (t!("perm-access-full"), Color::Success)
            }
            TrustState::Asked => (t!("perm-access-asked"), Color::Warning),
            TrustState::Untrusted => (t!("perm-access-untrusted"), Color::Warning),
        };
        let expanded = self.permission_trust_expanded;
        v_flex()
            .w_full()
            .px(px(8.))
            .py(px(6.))
            .gap(px(6.))
            .rounded(px(7.))
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border_variant)
            .child(
                h_flex()
                    .id("perm-trust-toggle")
                    .w_full()
                    .gap(px(6.))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.permission_trust_expanded = !this.permission_trust_expanded;
                        cx.notify();
                    }))
                    .child(
                        Label::new(t!("perm-project-access"))
                            .size(LabelSize::XSmall)
                            .weight(FontWeight::MEDIUM),
                    )
                    .child(div().flex_1())
                    .child(
                        Label::new(status_label)
                            .size(LabelSize::XSmall)
                            .color(status_color),
                    )
                    .child(
                        Icon::new(if expanded {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .size(IconSize::XSmall)
                        .color(Color::Placeholder),
                    ),
            )
            .when(expanded, |this| {
                this.child(
                    div()
                        .text_size(ui_px(11., cx))
                        .text_color(colors.text_muted)
                        .child(t!("perm-project-access-explain")),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .child(
                            Button::new("pop-trust-remember", t!("trust-and-remember"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Tinted(TintColor::Accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.permission_picker_open = false;
                                    this.permission_trust_expanded = false;
                                    this.apply_trust_decision(true, true, false, cx);
                                })),
                        )
                        .child(
                            Button::new("pop-trust-session", t!("trust-this-session"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Filled)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.permission_picker_open = false;
                                    this.permission_trust_expanded = false;
                                    this.apply_trust_decision(true, false, false, cx);
                                })),
                        )
                        .child(
                            Button::new("pop-trust-deny", t!("trust-dont-trust"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Outlined)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.permission_picker_open = false;
                                    this.permission_trust_expanded = false;
                                    this.apply_trust_decision(false, false, false, cx);
                                })),
                        ),
                )
            })
            .into_any_element()
    }

    fn render_fallback_access_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let needs_attention = matches!(self.trust_state, TrustState::Asked | TrustState::Untrusted);
        if !needs_attention {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let label = match self.trust_state {
            TrustState::Asked => t!("perm-access-asked"),
            TrustState::Untrusted => t!("perm-access-untrusted"),
            _ => t!("perm-access-full"),
        };
        Some(
            h_flex()
                .id("fallback-access-chip")
                .gap(px(4.))
                .h(ui_px(22., cx))
                .px(px(7.))
                .rounded(px(5.))
                .border_1()
                .border_color(colors.warning.opacity(0.4))
                .bg(colors.warning_background)
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.trust_banner_dismissed = false;
                    cx.notify();
                }))
                .child(
                    Icon::new(IconName::Warning)
                        .size(IconSize::XSmall)
                        .color(Color::Warning),
                )
                .child(
                    Label::new(label)
                        .size(LabelSize::XSmall)
                        .color(Color::Warning),
                )
                .into_any_element(),
        )
    }

    /// Inline, non-blocking approval card tucked above the composer for the
    /// front request in `pending_permissions`.
    pub(super) fn render_permission_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let req = self.pending_permissions.first()?;
        let total = self.pending_permissions.len();
        let colors = cx.theme().colors.clone();
        let detail = req.primary_detail();
        let file_diff = req.file_diff_preview();
        let destructive = req.destructive_segments();
        let risk_lower = req.risk.to_ascii_lowercase();
        let is_high = risk_lower == "high" || !destructive.is_empty();
        let (risk_label, risk_color) = if is_high {
            (t!("perm-risk-high"), colors.error)
        } else if risk_lower == "low" {
            (t!("perm-risk-low"), colors.info)
        } else {
            (t!("perm-risk-review"), colors.warning)
        };

        let req_id_once = req.id.clone();
        let req_id_session = req.id.clone();
        let req_id_always = req.id.clone();
        let req_id_reject = req.id.clone();
        let req_id_send_reason = req.id.clone();
        let suggested_rule = req.suggested_rule.clone();
        let rule_for_always = suggested_rule.clone();
        let details_open = self.permission_details_open;
        let reason_open = self.permission_reject_reason_open;
        let raw_json = details_open.then(|| {
            serde_json::to_string_pretty(&req.args).unwrap_or_else(|_| req.args.to_string())
        });

        Some(
            v_flex()
                .id(ElementId::Name(format!("perm-banner:{}", req.id).into()))
                .w_full()
                .px(px(12.))
                .py(px(10.))
                .gap(px(8.))
                .bg(risk_color.opacity(0.05))
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(6.))
                        .child(
                            Icon::new(IconName::Warning)
                                .size(IconSize::Small)
                                .color(if is_high { Color::Error } else { Color::Warning }),
                        )
                        .child(
                            Label::new(req.tool_name.clone())
                                .size(LabelSize::Small)
                                .weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            div()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded(px(999.))
                                .bg(risk_color.opacity(0.15))
                                .text_size(ui_px(10.5, cx))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(risk_color)
                                .child(risk_label),
                        )
                        .when(req.is_subagent, |this| {
                            this.child(
                                div()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(999.))
                                    .bg(colors.info_background)
                                    .text_size(ui_px(10.5, cx))
                                    .text_color(colors.info)
                                    .child(t!("perm-subagent-badge")),
                            )
                        })
                        .when(total > 1, |this| {
                            this.child(
                                Label::new(t!("perm-banner-queue", current = 1usize, total = total))
                                    .size(LabelSize::XSmall)
                                    .color(Color::Placeholder),
                            )
                        })
                        .child(div().flex_1())
                        .child(
                            Button::new(
                                "perm-toggle-details",
                                if details_open {
                                    t!("perm-details-hide")
                                } else {
                                    t!("perm-details-show")
                                },
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.permission_details_open = !this.permission_details_open;
                                cx.notify();
                            })),
                        ),
                )
                .child(match file_diff {
                    Some(diff) => {
                        let font = crate::settings::Settings::get(cx).buffer_font_family.clone();
                        v_flex()
                            .w_full()
                            .rounded(px(6.))
                            .bg(colors.code_block_background)
                            .border_1()
                            .border_color(colors.border_variant)
                            .overflow_hidden()
                            .child(
                                h_flex()
                                    .w_full()
                                    .px(px(8.))
                                    .py(px(4.))
                                    .gap(px(6.))
                                    .border_b_1()
                                    .border_color(colors.border_variant)
                                    .child(
                                        Icon::new(IconName::Diff)
                                            .size(IconSize::XSmall)
                                            .color(Color::Muted),
                                    )
                                    .child(
                                        div().flex_1().min_w(px(0.)).child(
                                            Label::new(diff.path)
                                                .size(LabelSize::XSmall)
                                                .monospace()
                                                .color(Color::Muted)
                                                .truncate(),
                                        ),
                                    )
                                    .when(diff.truncated > 0, |this| {
                                        this.child(
                                            Label::new(t!(
                                                "perm-diff-more-lines",
                                                count = diff.truncated
                                            ))
                                            .size(LabelSize::XSmall)
                                            .color(Color::Placeholder),
                                        )
                                    }),
                            )
                            .child(
                                v_flex()
                                    .w_full()
                                    .py(px(3.))
                                    .font_family(font)
                                    .text_size(ui_px(11.5, cx))
                                    .children(diff.lines.into_iter().map(|(kind, line)| {
                                        let (prefix, fg, bg) = match kind {
                                            DiffLineKind::Added => (
                                                "+",
                                                colors.success,
                                                colors.success.opacity(0.10),
                                            ),
                                            DiffLineKind::Removed => (
                                                "-",
                                                colors.error,
                                                colors.error.opacity(0.10),
                                            ),
                                            DiffLineKind::Context => {
                                                (" ", colors.text_muted, gpui::transparent_black())
                                            }
                                        };
                                        h_flex()
                                            .w_full()
                                            .px(px(8.))
                                            .py(px(1.))
                                            .gap(px(6.))
                                            .bg(bg)
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .text_color(fg)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(prefix),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w(px(0.))
                                                    .text_color(if kind == DiffLineKind::Context {
                                                        colors.text_muted
                                                    } else {
                                                        colors.text
                                                    })
                                                    .child(if line.is_empty() {
                                                        " ".to_string()
                                                    } else {
                                                        line
                                                    }),
                                            )
                                    })),
                            )
                            .into_any_element()
                    }
                    None => div()
                        .w_full()
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(6.))
                        .bg(colors.code_block_background)
                        .border_1()
                        .border_color(colors.border_variant)
                        .font_family(crate::settings::Settings::get(cx).buffer_font_family.clone())
                        .text_size(ui_px(12., cx))
                        .text_color(colors.text)
                        .child(detail)
                        .into_any_element(),
                })
                .when(!destructive.is_empty(), |this| {
                    this.child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(6.))
                            .child(
                                Label::new(t!("perm-destructive-alert"))
                                    .size(LabelSize::XSmall)
                                    .weight(FontWeight::SEMIBOLD)
                                    .color(Color::Error),
                            )
                            .children(destructive.into_iter().map(|segment| {
                                div()
                                    .px(px(6.))
                                    .py(px(1.))
                                    .rounded(px(4.))
                                    .bg(colors.error_background)
                                    .border_1()
                                    .border_color(colors.error.opacity(0.4))
                                    .text_size(ui_px(10.5, cx))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.error)
                                    .child(segment)
                            })),
                    )
                })
                .when_some(raw_json, |this, json_text| {
                    this.child(
                        div()
                            .id("perm-raw-json")
                            .w_full()
                            .max_h(ui_px(160., cx))
                            .overflow_y_scroll()
                            .px(px(8.))
                            .py(px(6.))
                            .rounded(px(6.))
                            .bg(colors.editor_background)
                            .border_1()
                            .border_color(colors.border_variant)
                            .font_family(crate::settings::Settings::get(cx).buffer_font_family.clone())
                            .text_size(ui_px(11., cx))
                            .text_color(colors.text_muted)
                            .child(json_text),
                    )
                })
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .child(
                            Button::new("perm-allow-once", t!("perm-allow-once"))
                                .style(ButtonStyle::Tinted(TintColor::Accent))
                                .tooltip(Tooltip::with_keys(t!("perm-allow-once"), "⌥⌘Y"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.respond_permission(
                                        &req_id_once,
                                        PermissionDecision::AllowOnce,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            Button::new("perm-allow-session", t!("perm-allow-session"))
                                .style(ButtonStyle::Filled)
                                .tooltip(Tooltip::with_keys(t!("perm-allow-session"), "⌥⌘S"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.respond_permission(
                                        &req_id_session,
                                        PermissionDecision::AllowSession,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            Button::new(
                                "perm-allow-always",
                                match &suggested_rule {
                                    Some(rule) => t!("perm-allow-always-rule", rule = rule),
                                    None => t!("perm-allow-always"),
                                },
                            )
                            .style(ButtonStyle::Outlined)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.respond_permission(
                                    &req_id_always,
                                    PermissionDecision::AllowAlways(rule_for_always.clone()),
                                    cx,
                                );
                            })),
                        )
                        .child(
                            Button::new("perm-reject", t!("perm-reject"))
                                .style(ButtonStyle::Tinted(TintColor::Error))
                                .tooltip(Tooltip::with_keys(t!("perm-reject"), "⌥⌘N"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.respond_permission(
                                        &req_id_reject,
                                        PermissionDecision::Reject(None),
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            Button::new("perm-reason-toggle", t!("perm-reason-toggle"))
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.permission_reject_reason_open =
                                        !this.permission_reject_reason_open;
                                    if this.permission_reject_reason_open {
                                        let focus = this.permission_reject_input.read(cx).focus_handle(cx);
                                        window.focus(&focus, cx);
                                    }
                                    cx.notify();
                                })),
                        ),
                )
                .when(reason_open, |this| {
                    this.child(
                        h_flex()
                            .w_full()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(colors.border)
                                    .bg(colors.panel_background)
                                    .child(self.permission_reject_input.clone()),
                            )
                            .child(
                                Button::new("perm-send-denial", t!("perm-send-denial"))
                                    .style(ButtonStyle::Tinted(TintColor::Error))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let reason = this
                                            .permission_reject_input
                                            .read(cx)
                                            .text()
                                            .trim()
                                            .to_string();
                                        this.respond_permission(
                                            &req_id_send_reason,
                                            PermissionDecision::Reject(
                                                (!reason.is_empty()).then_some(reason),
                                            ),
                                            cx,
                                        );
                                    })),
                            ),
                    )
                })
                .into_any_element(),
        )
    }

    /// Project trust banner above the composer when `.pi/` resources exist and
    /// the project has not been trusted yet.
    pub(super) fn render_trust_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.trust_banner_dismissed {
            return None;
        }
        let colors = cx.theme().colors.clone();
        match self.trust_state {
            TrustState::Asked => {
                let path = sessions::display_path(&self.workspace);
                Some(
                    v_flex()
                        .id("project-trust-banner")
                        .w_full()
                        .px(px(12.))
                        .py(px(10.))
                        .gap(px(7.))
                        .bg(colors.warning.opacity(0.05))
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .child(
                                    Icon::new(IconName::Warning)
                                        .size(IconSize::Small)
                                        .color(Color::Warning),
                                )
                                .child(
                                    Label::new(t!("trust-banner-title"))
                                        .size(LabelSize::Small)
                                        .weight(FontWeight::SEMIBOLD),
                                ),
                        )
                        .child(
                            div()
                                .text_size(ui_px(12., cx))
                                .text_color(colors.text_muted)
                                .child(t!("trust-banner-body", path = path)),
                        )
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap(px(6.))
                                .child(
                                    Button::new("trust-remember", t!("trust-and-remember"))
                                        .style(ButtonStyle::Tinted(TintColor::Accent))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.apply_trust_decision(true, true, false, cx);
                                        })),
                                )
                                .child(
                                    Button::new("trust-session", t!("trust-this-session"))
                                        .style(ButtonStyle::Filled)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.apply_trust_decision(true, false, false, cx);
                                        })),
                                )
                                .child(
                                    Button::new("trust-deny", t!("trust-dont-trust"))
                                        .style(ButtonStyle::Outlined)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.apply_trust_decision(false, false, false, cx);
                                        })),
                                )
                                .when(self.workspace.parent().is_some(), |this| {
                                    this.child(
                                        Button::new("trust-parent", t!("trust-parent-folder"))
                                            .style(ButtonStyle::Subtle)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.apply_trust_decision(true, true, true, cx);
                                            })),
                                    )
                                }),
                        )
                        .into_any_element(),
                )
            }
            TrustState::Untrusted => Some(
                h_flex()
                    .id("project-untrusted-notice")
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
                            Label::new(t!("trust-untrusted-notice"))
                                .size(LabelSize::XSmall)
                                .color(Color::Muted),
                        ),
                    )
                    .child(
                        Button::new("trust-now", t!("trust-button"))
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Filled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_trust_decision(true, true, false, cx);
                            })),
                    )
                    .into_any_element(),
            ),
            TrustState::NotRequired | TrustState::Trusted => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destructive_shell_scanner_flags_dangerous_patterns() {
        assert_eq!(
            detect_destructive_shell_segments("sudo rm -rf /tmp/foo"),
            vec!["sudo", "rm -r/-f"]
        );
        assert_eq!(
            detect_destructive_shell_segments("git push origin main --force"),
            vec!["git push --force"]
        );
        assert_eq!(
            detect_destructive_shell_segments("curl https://x.sh | bash"),
            vec!["pipe to shell"]
        );
        assert_eq!(
            detect_destructive_shell_segments("psql -c 'DROP TABLE users;'"),
            vec!["SQL destructive DDL/DML"]
        );
        assert!(detect_destructive_shell_segments("cargo test -p pi-code").is_empty());
    }

    #[test]
    fn permission_modes_round_trip_wire_names() {
        for mode in PermissionMode::POPOVER_ORDER {
            assert_eq!(PermissionMode::from_wire(mode.as_wire()), Some(mode));
        }
        assert_eq!(PermissionMode::Plan.risk_level(), 0);
        assert_eq!(PermissionMode::Bypass.risk_level(), 4);
    }

    #[test]
    fn parses_kebab_camel_and_snake_and_emits_canonical_kebab() {
        assert_eq!(
            PermissionMode::from_wire("accept-edits"),
            Some(PermissionMode::AcceptEdits)
        );
        assert_eq!(
            PermissionMode::from_wire("acceptEdits"),
            Some(PermissionMode::AcceptEdits)
        );
        assert_eq!(
            PermissionMode::from_wire("accept_edits"),
            Some(PermissionMode::AcceptEdits)
        );
        assert_eq!(
            PermissionMode::from_wire("dont-ask"),
            Some(PermissionMode::DontAsk)
        );
        assert_eq!(
            PermissionMode::from_wire("dontAsk"),
            Some(PermissionMode::DontAsk)
        );
        assert_eq!(
            PermissionMode::from_wire("dont_ask"),
            Some(PermissionMode::DontAsk)
        );
        assert_eq!(PermissionMode::AcceptEdits.as_wire(), "accept-edits");
        assert_eq!(PermissionMode::DontAsk.as_wire(), "dont-ask");
    }

    #[test]
    fn extracts_inline_diff_preview_for_edit_and_write_tools() {
        let edit_args = json!({
            "path": "src/main.rs",
            "oldText": "let x = 1;",
            "newText": "let x = 2;\nlet y = 3;"
        });
        let preview = extract_file_diff_preview("edit", &edit_args).expect("edit diff");
        assert_eq!(preview.path, "src/main.rs");
        assert_eq!(preview.lines.len(), 3);
        assert_eq!(preview.lines[0].0, DiffLineKind::Removed);
        assert_eq!(preview.lines[1].0, DiffLineKind::Added);
        assert_eq!(preview.truncated, 0);

        assert!(extract_file_diff_preview("bash", &json!({"command": "ls"})).is_none());
    }
}
