//! Per-turn `Modified N files +A -D [Review]` collapsible footer card,
//! row bottom action bar (Copy / Edit / Resend / Restore / Rewind / Fork / `< 1/N >`),
//! and lightbox-enabled image thumbnails.

use std::collections::{BTreeMap, HashMap};

use gpui::{FontWeight, MouseButton, div, prelude::*, px};

use super::codemode::DiffStats;
use super::*;

struct UsageCardTooltip {
    metrics: AnswerMetrics,
}

impl UsageCardTooltip {
    fn new(metrics: AnswerMetrics) -> Self {
        Self { metrics }
    }
}

impl Render for UsageCardTooltip {
    fn render(&mut self, _window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let ui = cx.ui_theme();
        let control = ui.control();
        let m = self.metrics;

        let metric_row = |label: String, value: String| {
            h_flex()
                .w_full()
                .justify_between()
                .items_center()
                .gap(px(24.))
                .child(Label::new(label).size(LabelSize::Small).color(Color::Muted))
                .child(
                    Label::new(value)
                        .size(LabelSize::Small)
                        .monospace()
                        .color(Color::Default),
                )
        };

        let mut rows = vec![
            metric_row(
                t!("chat-usage-card-input"),
                format_number_grouped(m.input_tokens),
            ),
            metric_row(
                t!("chat-usage-card-output"),
                format_number_grouped(m.output_tokens),
            ),
            metric_row(
                t!("chat-usage-card-cache-read"),
                format_number_grouped(m.cache_read_tokens),
            ),
            metric_row(t!("chat-usage-card-cache-hit"), m.cache_hit_rate()),
            metric_row(
                t!("chat-usage-card-total"),
                format_number_grouped(m.total_tokens),
            ),
        ];
        if let Some(ttft_ms) = m.ttft_ms {
            rows.push(metric_row(
                t!("chat-usage-card-ttft"),
                format_metric_duration(ttft_ms),
            ));
        }
        if let Some(duration_ms) = m.duration_ms {
            rows.push(metric_row(
                t!("chat-usage-card-duration"),
                format_metric_duration(duration_ms),
            ));
        }
        if let Some(tps) = m.card_rate() {
            rows.push(metric_row(t!("chat-usage-card-tps"), tps));
        }

        div().pl(px(8.)).pt(px(10.)).child(
            v_flex()
                .min_w(ui_px(228., cx))
                .px(px(14.))
                .py(px(12.))
                .gap(px(6.))
                .rounded(ui.radius.lg)
                .border_1()
                .border_color(control.surface_border)
                .bg(ui.colors.popover)
                .text_color(ui.colors.popover_foreground)
                .shadow(ui.shadows.md.to_vec())
                .child(
                    div().pb(px(2.)).child(
                        Label::new(t!("chat-usage-card-title"))
                            .size(LabelSize::XSmall)
                            .weight(FontWeight::MEDIUM)
                            .color(Color::Muted),
                    ),
                )
                .children(rows),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TurnFileChange {
    pub path: String,
    pub stats: DiffStats,
}

fn is_file_write_tool(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "edit" | "write" | "patch" | "apply_patch" | "multi_edit" | "replace_file_content"
    ) || lower.ends_with("_edit")
        || lower.ends_with("_write")
}

/// Scans `rows` by user turn and aggregates files modified during each settled
/// turn, keyed by the row index of that turn's final visible assistant reply.
pub(super) fn compute_turn_modified_files(
    rows: &[Row],
    running: bool,
) -> HashMap<usize, Vec<TurnFileChange>> {
    let mut result = HashMap::new();
    let mut idx = 0;
    while idx < rows.len() {
        let turn_start = idx;
        let mut turn_end = idx + 1;
        while turn_end < rows.len() && !matches!(rows[turn_end], Row::User { .. }) {
            turn_end += 1;
        }
        let is_last_turn = turn_end == rows.len();
        if !(is_last_turn && running) {
            let mut files: BTreeMap<String, DiffStats> = BTreeMap::new();
            let mut last_reply: Option<usize> = None;
            for (r_idx, row) in rows[turn_start..turn_end].iter().enumerate() {
                let row_ix = turn_start + r_idx;
                match row {
                    Row::Assistant {
                        text,
                        streaming,
                        split_prelude,
                        ..
                    } => {
                        if !*streaming && !*split_prelude && !text.trim().is_empty() {
                            last_reply = Some(row_ix);
                        }
                    }
                    Row::Tool {
                        name,
                        detail,
                        status,
                        diff_stats,
                        codemode_details,
                        ..
                    } if *status == ToolStatus::Done => {
                        if is_file_write_tool(name) && !detail.trim().is_empty() {
                            let entry = files.entry(detail.trim().to_string()).or_default();
                            if let Some(stats) = diff_stats {
                                entry.merge(*stats);
                            }
                        }
                        if let Some(cm) = codemode_details {
                            for nested in &cm.nested_calls {
                                if is_file_write_tool(&nested.tool_name)
                                    && let Some(path) = nested
                                        .path
                                        .as_deref()
                                        .filter(|p| !p.trim().is_empty())
                                {
                                    let entry = files.entry(path.trim().to_string()).or_default();
                                    if let Some(stats) = nested.diff_stats {
                                        entry.merge(stats);
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if !files.is_empty()
                && let Some(anchor) = last_reply
            {
                let list = files
                    .into_iter()
                    .map(|(path, stats)| TurnFileChange { path, stats })
                    .collect();
                result.insert(anchor, list);
            }
        }
        idx = turn_end;
    }
    result
}

/// Scans `rows` by user turn and aggregates LLM token usage, end-to-end turn
/// duration (aligned with `folding.rs`'s `turn_summary` elapsed time), first
/// response TTFT, and pure LLM generation throughput (`tok/s`, excluding tool
/// execution wait time), keyed by each settled turn's final visible reply row.
pub(super) fn compute_turn_usage_summaries(
    rows: &[Row],
    running: bool,
) -> HashMap<usize, AnswerMetrics> {
    let mut result = HashMap::new();
    let mut idx = 0;
    while idx < rows.len() {
        let turn_start = idx;
        let mut turn_end = idx + 1;
        while turn_end < rows.len() && !matches!(rows[turn_end], Row::User { .. }) {
            turn_end += 1;
        }
        let is_last_turn = turn_end == rows.len();
        if !(is_last_turn && running) {
            let mut last_reply: Option<usize> = None;
            let mut started_at: Option<i64> = None;
            let mut input_tokens = 0u64;
            let mut output_tokens = 0u64;
            let mut timed_output_tokens = 0u64;
            let mut cache_read_tokens = 0u64;
            let mut total_tokens = 0u64;
            let mut first_ttft_ms: Option<u64> = None;
            let mut sum_gen_ms = 0u64;
            let mut any_gen_ms = false;
            let mut sum_assistant_dur_ms = 0u64;
            let mut sum_tool_dur_ms = 0u64;
            let mut has_any_metrics = false;

            let mut add_metrics = |m: AnswerMetrics| {
                has_any_metrics = true;
                input_tokens = input_tokens.saturating_add(m.input_tokens);
                output_tokens = output_tokens.saturating_add(m.output_tokens);
                cache_read_tokens = cache_read_tokens.saturating_add(m.cache_read_tokens);
                total_tokens = total_tokens.saturating_add(m.total_tokens);
                if first_ttft_ms.is_none() {
                    first_ttft_ms = m.ttft_ms;
                }
                if let Some(dur) = m.duration_ms {
                    sum_assistant_dur_ms = sum_assistant_dur_ms.saturating_add(dur);
                }
                if let Some(gen_ms) = m.gen_ms {
                    any_gen_ms = true;
                    sum_gen_ms = sum_gen_ms.saturating_add(gen_ms);
                    timed_output_tokens = timed_output_tokens.saturating_add(m.timed_output_tokens);
                }
            };

            for (r_idx, row) in rows[turn_start..turn_end].iter().enumerate() {
                let row_ix = turn_start + r_idx;
                match row {
                    Row::User { at, .. } => {
                        if let Some(ts) = *at {
                            started_at = Some(started_at.map_or(ts, |prev| prev.min(ts)));
                        }
                    }
                    Row::Assistant {
                        at,
                        text,
                        error,
                        streaming,
                        split_prelude,
                        speed,
                        ..
                    } => {
                        if let Some(ts) = *at {
                            started_at = Some(started_at.map_or(ts, |prev| prev.min(ts)));
                        }
                        if let Some(m) = *speed {
                            add_metrics(m);
                        }
                        if !*streaming && !*split_prelude && (!text.trim().is_empty() || error.is_some()) {
                            last_reply = Some(row_ix);
                        }
                    }
                    Row::Tool {
                        log,
                        assistant_speed,
                        ..
                    } => {
                        sum_tool_dur_ms =
                            sum_tool_dur_ms.saturating_add(log.duration_ms.unwrap_or(0));
                        if let Some(m) = *assistant_speed {
                            add_metrics(m);
                        }
                    }
                    _ => {}
                }
            }

            if has_any_metrics
                && let Some(anchor) = last_reply
            {
                let settled_at = match &rows[anchor] {
                    Row::Assistant {
                        at: Some(ts),
                        speed,
                        ..
                    } => {
                        let tail_ms =
                            i64::try_from(speed.and_then(|m| m.duration_ms).unwrap_or(0))
                                .unwrap_or(0);
                        Some(ts.saturating_add(tail_ms))
                    }
                    _ => None,
                };
                let wall_ms = match (started_at, settled_at) {
                    (Some(start), Some(end)) if end >= start => {
                        u64::try_from(end - start).unwrap_or(0)
                    }
                    _ => 0,
                };
                let sum_component_dur_ms = sum_assistant_dur_ms.saturating_add(sum_tool_dur_ms);
                let turn_dur = if wall_ms > 0 {
                    wall_ms
                } else {
                    sum_component_dur_ms
                };
                result.insert(
                    anchor,
                    AnswerMetrics {
                        input_tokens,
                        output_tokens,
                        timed_output_tokens,
                        cache_read_tokens,
                        total_tokens,
                        ttft_ms: first_ttft_ms,
                        duration_ms: (turn_dur > 0).then_some(turn_dur),
                        gen_ms: any_gen_ms.then_some(sum_gen_ms),
                    },
                );
            }
        }
        idx = turn_end;
    }
    result
}

impl ChatView {
    /// Image thumbnails that open the in-app fullscreen Lightbox on click.
    pub(super) fn render_thumbnails(
        &self,
        row: usize,
        images: &[Picture],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        h_flex()
            .flex_wrap()
            .gap(px(8.))
            .children(images.iter().enumerate().map(|(position, picture)| {
                let pic = picture.clone();
                div()
                    .id(ElementId::Name(format!("thumb-{row}-{position}").into()))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(colors.border_variant)
                    .overflow_hidden()
                    .cursor_pointer()
                    .tooltip(Tooltip::text(t!("lightbox-click-to-zoom")))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_lightbox(pic.clone(), window, cx);
                    }))
                    .child(
                        gpui::img(picture.source())
                            .max_w(px(320.))
                            .max_h(px(200.))
                            .object_fit(gpui::ObjectFit::Contain),
                    )
            }))
            .into_any_element()
    }

    /// Renders a collapsible `Modified N files +A -D [Review]` card at the bottom
    /// of any settled turn that edited files.
    pub(super) fn render_turn_files_footer(
        &self,
        row_index: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let files = self.turn_file_summaries.get(&row_index)?;
        if files.is_empty() {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let expanded = self.expanded_turn_file_footers.contains(&row_index);
        let mut total_stats = DiffStats::default();
        for f in files {
            total_stats.merge(f.stats);
        }

        let turn_paths: Vec<PathBuf> = files
            .iter()
            .map(|f| {
                let p = PathBuf::from(&f.path);
                if p.is_absolute() {
                    p
                } else {
                    self.workspace.join(p)
                }
            })
            .collect();
        let turn_prompt = self.rows[..=row_index]
            .iter()
            .rev()
            .find_map(|row| match row {
                Row::User { text, .. } => {
                    let parsed = context_chips::parse_contexts(text);
                    let snippet = crate::sessions::one_line(&parsed.user_text, 80);
                    (!snippet.is_empty()).then_some(snippet)
                }
                _ => None,
            });

        Some(
            v_flex()
                .w_full()
                .mt(px(8.))
                .rounded(cx.ui_theme().radius.lg)
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.elevated_surface_background)
                .overflow_hidden()
                .child(
                    h_flex()
                        .id(("turn-files-header", row_index))
                        .w_full()
                        .h(ui_px(28., cx))
                        .px(px(10.))
                        .gap(px(8.))
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.ghost_element_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.expanded_turn_file_footers.remove(&row_index) {
                                this.expanded_turn_file_footers.insert(row_index);
                            }
                            this.splice_row(row_index);
                            cx.notify();
                        }))
                        .child(
                            Icon::new(if expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(IconSize::XSmall)
                            .color(Color::Placeholder),
                        )
                        .child(
                            Icon::new(IconName::Diff)
                                .size(IconSize::XSmall)
                                .color(Color::Muted),
                        )
                        .child(
                            Label::new(t!("turn-modified-files", count = files.len()))
                                .size(LabelSize::XSmall)
                                .weight(FontWeight::MEDIUM)
                                .color(Color::Muted),
                        )
                        .when(!total_stats.is_empty(), |this| {
                            this.child(self.render_diff_stats_badge(
                                ("turn-files-stats", row_index).into(),
                                total_stats,
                                turn_paths.clone(),
                                turn_prompt.clone(),
                                cx,
                            ))
                        })
                        .child(div().flex_1())
                        .child(
                            Button::new(("turn-files-review", row_index), t!("turn-files-review"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.emit(ChatEvent::OpenTurnReview {
                                        paths: turn_paths.clone(),
                                        prompt: turn_prompt.clone(),
                                    });
                                })),
                        ),
                )
                .when(expanded, |this| {
                    this.child(
                        v_flex()
                            .w_full()
                            .py(px(4.))
                            .border_t_1()
                            .border_color(colors.border_variant)
                            .children(files.iter().enumerate().map(|(file_ix, item)| {
                                let target = FileTarget::from_mention(&item.path);
                                let file_diff_paths = target
                                    .as_ref()
                                    .map(|f| vec![f.resolved_path(&self.workspace)])
                                    .unwrap_or_default();
                                let stats = item.stats;
                                h_flex()
                                    .id(ElementId::Name(
                                        format!("turn-file:{row_index}:{file_ix}").into(),
                                    ))
                                    .w_full()
                                    .h(ui_px(24., cx))
                                    .px(px(12.))
                                    .gap(px(8.))
                                    .cursor_pointer()
                                    .hover(|style| style.bg(colors.ghost_element_hover))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(target) = target.clone() {
                                            this.open_file_target(target, cx);
                                        } else {
                                            cx.emit(ChatEvent::ReviewChanges);
                                        }
                                    }))
                                    .child(
                                        FileTypeIcon::from_path(&item.path)
                                            .size(IconSize::XSmall),
                                    )
                                    .child(
                                        div().flex_1().min_w(px(0.)).child(
                                            Label::new(item.path.clone())
                                                .size(LabelSize::XSmall)
                                                .monospace()
                                                .color(Color::Default)
                                                .truncate(),
                                        ),
                                    )
                                    .when(!stats.is_empty(), |this| {
                                        this.child(self.render_diff_stats_badge(
                                            ElementId::Name(
                                                format!("turn-file-diff:{row_index}:{file_ix}")
                                                    .into(),
                                            ),
                                            stats,
                                            file_diff_paths,
                                            None,
                                            cx,
                                        ))
                                    })
                            })),
                    )
                })
                .into_any_element(),
        )
    }

    /// Renders the bottom action bar for `Row::User` and `Row::Assistant`,
    /// including sibling branch `< 1/N >`, inline edit, resend, checkpoint restore,
    /// copy, rewind, fork, and timestamp / `tok/s`.
    pub(super) fn render_row_action_footer(
        &self,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let row = self.rows.get(index)?;
        let is_user = matches!(row, Row::User { .. });
        let is_assistant = matches!(row, Row::Assistant { .. });
        if !is_user && !is_assistant {
            return None;
        }
        // Hide action bar while editing this user message inline.
        if is_user && self.inline_edit.as_ref().is_some_and(|e| e.row == index) {
            return None;
        }

        let forkable = self.can_fork();
        let sent_at = match row {
            Row::User { at, .. } | Row::Assistant { at, .. } => *at,
            _ => None,
        };
        let show_meta = crate::settings::Settings::get(cx).show_turn_metadata;
        let speed = if show_meta {
            match row {
                Row::Assistant { speed, .. } => {
                    self.turn_usage_summaries.get(&index).copied().or(*speed)
                }
                _ => None,
            }
        } else {
            None
        };
        let fork_tooltip = if is_user {
            t!("chat-fork-from-this-message")
        } else {
            t!("chat-fork-after-this-turn")
        };
        let jump = self.jump_kind(index).filter(|_| forkable);
        let copyable = match row {
            Row::Assistant { text, .. } => !text.is_empty(),
            Row::User { text, .. } => !text.is_empty(),
            _ => false,
        };

        let copy_button = copyable.then(|| {
            IconButton::new(("copy-message", index), IconName::Copy)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .tooltip(Tooltip::text(t!("chat-copy-message")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let text = match this.rows.get(index) {
                        Some(Row::Assistant { text, .. }) => text.clone(),
                        Some(Row::User { text, .. }) => {
                            let parsed = context_chips::parse_contexts(text);
                            attachments::display_text(&sessions::typed_text(&parsed.user_text))
                        }
                        _ => return,
                    };
                    crate::platform::write_clipboard(cx, text);
                }))
        });

        let edit_button = (is_user && forkable).then(|| {
            IconButton::new(("edit-message", index), IconName::Pencil)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .tooltip(Tooltip::text(t!("user-edit-tooltip")))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.start_inline_edit(index, window, cx);
                }))
        });

        let resend_button = (is_user && forkable).then(|| {
            IconButton::new(("resend-message", index), IconName::Refresh)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .tooltip(Tooltip::text(t!("user-resend-tooltip")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.resend_user_row(index, cx);
                }))
        });

        let restore_button = (is_user && self.turn_checkpoints.contains_key(&index) && forkable)
            .then(|| {
                IconButton::new(("restore-checkpoint", index), IconName::Restore)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .tooltip(Tooltip::text(t!("checkpoint-restore-tooltip")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.open_checkpoint_restore(index, cx);
                    }))
            });

        let ask_sidecar_button = (is_assistant
            && self.role == ChatRole::Main
            && copyable)
            .then(|| {
                IconButton::new(("ask-sidecar", index), IconName::Sparkle)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .tooltip(Tooltip::text(t!("annot-action-sidecar")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(Row::Assistant { text, .. }) = this.rows.get(index) {
                            cx.emit(ChatEvent::AskSidecar {
                                source_label: Some(t!("annot-source-transcript")),
                                body: truncate_chars(text.trim(), 1200),
                            });
                        }
                    }))
            });

        let rewind_button = jump.map(|kind| {
            IconButton::new(("jump", index), IconName::Rewind)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .tooltip(Tooltip::text(if kind == tree::NodeKind::User {
                    t!("chat-go-back-to-message")
                } else {
                    t!("chat-go-back-to-this-answer")
                }))
                .on_click(cx.listener(move |this, _, _, cx| this.jump_to_row(index, cx)))
        });

        let fork_button = forkable.then(|| {
            IconButton::new(("fork", index), IconName::Fork)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .tooltip(Tooltip::text(fork_tooltip))
                .on_click(cx.listener(move |this, _, _, cx| this.fork_from_row(index, cx)))
        });

        let time_only_label = sent_at.map(|at| {
            div()
                .id(("time", index))
                .px(px(4.))
                .tooltip(Tooltip::text(format_time(at, true)))
                .child(
                    Label::new(format_time(at, false))
                        .size(LabelSize::XSmall)
                        .color(Color::Placeholder),
                )
        });
        let speed_badge = speed.and_then(|metrics| {
            let rate_label = metrics.label()?;
            let colors = cx.theme().colors.clone();
            Some(
                h_flex()
                    .items_center()
                    .gap(px(2.))
                    .when(sent_at.is_some(), |this| {
                        this.child(
                            Label::new("·")
                                .size(LabelSize::XSmall)
                                .color(Color::Placeholder),
                        )
                    })
                    .child(
                        div()
                            .id(("tps", index))
                            .px(px(4.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .cursor_default()
                            .hover(move |style| style.bg(colors.ghost_element_hover))
                            .tooltip(move |_, cx| {
                                cx.new(|_| UsageCardTooltip::new(metrics)).into()
                            })
                            .child(
                                Label::new(rate_label)
                                    .size(LabelSize::XSmall)
                                    .color(Color::Placeholder),
                            ),
                    ),
            )
        });
        let has_meta_labels = time_only_label.is_some() || speed_badge.is_some();

        // Sibling branch navigator `< 1/N >` is always visible when branches exist.
        let branch_nav = if is_user {
            self.user_branch_info_for_row(index)
                .filter(|info| info.sibling_leaf_ids.len() > 1)
                .map(|info| {
                    let current = info.current_index + 1;
                    let total = info.sibling_leaf_ids.len();
                    let colors = cx.theme().colors.clone();
                    h_flex()
                        .gap(px(2.))
                        .px(px(4.))
                        .rounded(px(4.))
                        .bg(colors.panel_background)
                        .border_1()
                        .border_color(colors.border_variant)
                        .child(
                            div()
                                .id(("branch-prev", index))
                                .px(px(3.))
                                .cursor_pointer()
                                .hover(|style| style.bg(colors.element_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.switch_user_branch(index, -1, cx);
                                }))
                                .child(
                                    Label::new("‹")
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted),
                                ),
                        )
                        .child(
                            Label::new(format!("{current}/{total}"))
                                .size(LabelSize::XSmall)
                                .color(Color::Muted),
                        )
                        .child(
                            div()
                                .id(("branch-next", index))
                                .px(px(3.))
                                .cursor_pointer()
                                .hover(|style| style.bg(colors.element_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.switch_user_branch(index, 1, cx);
                                }))
                                .child(
                                    Label::new("›")
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted),
                                ),
                        )
                })
        } else {
            None
        };

        let has_hover_controls = copy_button.is_some()
            || edit_button.is_some()
            || resend_button.is_some()
            || restore_button.is_some()
            || ask_sidecar_button.is_some()
            || rewind_button.is_some()
            || fork_button.is_some()
            || has_meta_labels;

        if !has_hover_controls && branch_nav.is_none() {
            return None;
        }

        let hover_controls = h_flex()
            .gap(px(2.))
            .opacity(0.)
            .group_hover(ROW_GROUP, |style| style.opacity(1.))
            .map(|this| {
                if is_user {
                    this.children(time_only_label)
                        .children(copy_button)
                        .children(edit_button)
                        .children(resend_button)
                        .children(restore_button)
                        .children(rewind_button)
                        .children(fork_button)
                } else {
                    this.children(copy_button)
                        .children(ask_sidecar_button)
                        .children(rewind_button)
                        .children(fork_button)
                        .children(time_only_label)
                        .children(speed_badge)
                }
            });

        Some(
            h_flex()
                .w_full()
                .h(ui_px(20., cx))
                .mt(px(2.))
                .gap(px(6.))
                .when(is_user, |this| this.justify_end())
                .when(!is_user, |this| this.justify_start())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(hover_controls)
                .children(branch_nav)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregates_modified_files_per_settled_turn() {
        let rows = vec![
            Row::User {
                at: None,
                text: "fix bug".into(),
                steering: false,
                images: Vec::new(),
            },
            Row::Tool {
                name: "edit".into(),
                detail: "src/main.rs".into(),
                call: ToolCall::default(),
                file: None,
                status: ToolStatus::Done,
                output: "-a\n+b\n+c".into(),
                images: Vec::new(),
                expanded: None,
                view: None,
                log: Box::new(ToolLog::default()),
                links: Vec::new(),
                diff_stats: Some(DiffStats {
                    added: 2,
                    removed: 1,
                }),
                codemode_details: None,
                assistant_speed: None,
            },
            Row::Assistant {
                at: None,
                text: "Fixed the bug.".into(),
                thinking: Vec::new(),
                streaming: false,
                error: None,
                thought_overrides: BTreeMap::new(),
                speed: None,
                phase: Some(AssistantPhase::FinalAnswer),
                has_sibling_tool_call: false,
                stop_reason: Some(StopReason::Stop),
                split_prelude: false,
            },
        ];

        let map = compute_turn_modified_files(&rows, false);
        let files = map.get(&2).expect("attached to final assistant row");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "src/main.rs");
        assert_eq!(
            files[0].stats,
            DiffStats {
                added: 2,
                removed: 1
            }
        );

        // While the last turn is still running, don't attach the settled footer yet.
        assert!(compute_turn_modified_files(&rows, true).is_empty());
    }

    #[test]
    fn aggregates_turn_usage_and_aligns_total_duration_with_turn_work_group() {
        let step1_msg = serde_json::json!({
            "durationMs": 1_220,
            "ttftMs": 420,
            "usage": {
                "input": 100,
                "output": 80,
                "cacheRead": 70_000,
                "cacheWrite": 0
            }
        });
        let step2_msg = serde_json::json!({
            "durationMs": 1_600,
            "usage": {
                "input": 100,
                "output": 220,
                "cacheRead": 141_568,
                "cacheWrite": 61
            }
        });
        let rows = vec![
            Row::User {
                at: Some(1_000_000),
                text: "你看看如何修复呢".into(),
                steering: false,
                images: Vec::new(),
            },
            // Step 1a: edit tool (untimed cached/forwarded step with 50 output tokens must NOT inflate tok/s)
            Row::Tool {
                name: "edit".into(),
                detail: "index.html".into(),
                call: ToolCall::default(),
                file: None,
                status: ToolStatus::Done,
                output: "-#f6f1e8\n+#edf2f7".into(),
                images: Vec::new(),
                expanded: None,
                view: None,
                log: Box::new(ToolLog {
                    duration_ms: Some(100),
                    ..ToolLog::default()
                }),
                links: Vec::new(),
                diff_stats: None,
                codemode_details: None,
                assistant_speed: AnswerMetrics::from_message(
                    &serde_json::json!({ "usage": { "input": 1_000, "output": 50 } }),
                    false,
                    None,
                ),
            },
            // Step 1b: tool-only intermediate LLM step (1.22s total, 0.8s gen) + 19.8s npm test
            Row::Tool {
                name: "bash".into(),
                detail: "npm test".into(),
                call: ToolCall::default(),
                file: None,
                status: ToolStatus::Done,
                output: "12/12 passed".into(),
                images: Vec::new(),
                expanded: None,
                view: None,
                log: Box::new(ToolLog {
                    duration_ms: Some(19_800),
                    ..ToolLog::default()
                }),
                links: Vec::new(),
                diff_stats: None,
                codemode_details: None,
                assistant_speed: AnswerMetrics::from_message(&step1_msg, false, None),
            },
            // Final reply starting at +21.0s and taking 1.6s -> finishes at +22.6s
            Row::Assistant {
                at: Some(1_021_000),
                text: "两处颜色不一致已经修好。".into(),
                thinking: Vec::new(),
                streaming: false,
                error: None,
                thought_overrides: BTreeMap::new(),
                speed: AnswerMetrics::from_message(&step2_msg, false, None),
                phase: Some(AssistantPhase::FinalAnswer),
                has_sibling_tool_call: false,
                stop_reason: Some(StopReason::Stop),
                split_prelude: false,
            },
        ];

        let summaries = compute_turn_usage_summaries(&rows, false);
        let turn_metrics = summaries.get(&3).expect("turn summary attached to final reply");
        assert_eq!(turn_metrics.input_tokens, 1_000 + 70_100 + 141_729);
        assert_eq!(turn_metrics.output_tokens, 50 + 300);
        assert_eq!(turn_metrics.timed_output_tokens, 300);
        assert_eq!(turn_metrics.cache_read_tokens, 70_000 + 141_568);
        assert_eq!(turn_metrics.total_tokens, 1_000 + 70_100 + 141_729 + 350);
        assert_eq!(turn_metrics.ttft_ms, Some(420));
        // End-to-end turn duration: 21.0s pre-final work + 1.6s final reply = 22.6s (22_600 ms)
        assert_eq!(turn_metrics.duration_ms, Some(22_600));
        assert_eq!(format_metric_duration(turn_metrics.duration_ms.unwrap()), "22.6 s");
        // Pure LLM generation throughput: 300 timed output tokens / (0.8s + 1.6s) = 125.0 tok/s
        assert_eq!(turn_metrics.card_rate().as_deref(), Some("125.0"));

        // And the folded turn_summary header above the reply reports the exact same 22_600 ms span!
        let projected = folding::project(&rows, false);
        match &projected[1] {
            folding::DisplayItem::Group(group) => {
                assert!(group.turn_summary);
                assert_eq!(group.started_at, Some(1_000_000));
                assert_eq!(group.settled_at, Some(1_022_600));
            }
            other => panic!("expected folded turn_summary group, got {other:?}"),
        }

        // Running tail turn does not emit settled turn summary yet.
        assert!(compute_turn_usage_summaries(&rows, true).is_empty());
    }
}
