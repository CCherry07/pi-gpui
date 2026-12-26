//! Tool call row rendering: standard tool rows with clickable `+A -D` diff
//! badges, plus structured Codemode cards (Nested Calls list, collapsible
//! Script source drawer with line numbers + copy, and Output/Console/Error drawer).

use gpui::{FontWeight, MouseButton, div, prelude::*, px};

use super::codemode::{CodemodeDetails, DiffStats, NestedCallStatus};
use super::*;

const CODEMODE_PREVIEW_CALLS: usize = 6;

impl ChatView {
    pub(super) fn render_diff_stats_badge(
        &self,
        id: ElementId,
        stats: DiffStats,
        paths: Vec<PathBuf>,
        prompt: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        h_flex()
            .id(id)
            .flex_none()
            .gap(px(4.))
            .h(ui_px(18., cx))
            .px(px(5.))
            .rounded(px(4.))
            .bg(colors.element_background)
            .border_1()
            .border_color(colors.border_variant)
            .cursor_pointer()
            .hover(|style| style.bg(colors.element_hover))
            .tooltip(Tooltip::text(t!("tool-diff-badge-tooltip")))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                if paths.is_empty() {
                    cx.emit(ChatEvent::ReviewChanges);
                } else {
                    cx.emit(ChatEvent::OpenTurnReview {
                        paths: paths.clone(),
                        prompt: prompt.clone(),
                    });
                }
            }))
            .when(stats.added > 0, |this| {
                this.child(
                    div()
                        .text_size(ui_px(10.5, cx))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.success)
                        .child(format!("+{}", stats.added)),
                )
            })
            .when(stats.removed > 0, |this| {
                this.child(
                    div()
                        .text_size(ui_px(10.5, cx))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.error)
                        .child(format!("-{}", stats.removed)),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_tool_row(
        &self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Some(Row::Tool {
            name,
            detail,
            call,
            file,
            status,
            output,
            images,
            expanded,
            view,
            log,
            links,
            diff_stats,
            codemode_details,
            ..
        }) = self.rows.get(index)
        else {
            return None;
        };

        let colors = cx.theme().colors.clone();
        let default_open = details_expanded(cx);
        let key = |part: &str| SharedString::from(format!("{index}:{part}"));

        let session_links = self.render_session_links(index, links, cx);
        let plugin_view = view
            .as_ref()
            .map(|call_id| self.render_plugin_view(call_id, name, cx));
        let plugin_prompt = self.render_plugin_prompt(index, window, cx);
        let is_codemode = codemode::is_codemode(name);
        let has_structured_codemode =
            is_codemode && codemode_details.as_ref().is_some_and(|d| !d.is_empty());

        // The diff of a finished edit says the same, only better.
        let has_call = !call.text.is_empty() && (name != "edit" || *status != ToolStatus::Done);
        let has_output = !output.is_empty() || !images.is_empty();
        let has_details = has_call || has_output || has_structured_codemode;
        let running = *status == ToolStatus::Running;
        // Output streams in open, unless the user closed this row.
        let open = expanded.unwrap_or(default_open || (running && (!output.is_empty() || has_structured_codemode)))
            && has_details;

        let timing = match (running, log.started, log.duration_ms) {
            (true, Some(started), _) => Some(format!("{} s", started.elapsed().as_secs())),
            (false, _, Some(ms)) => Some(format_duration(ms)),
            _ => None,
        };
        let log_button = (!log.text.is_empty() || log.file.is_some()).then(|| {
            IconButton::new(("tool-log", index), IconName::Terminal)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .tooltip(Tooltip::text(if running {
                    t!("chat-live-log")
                } else {
                    t!("chat-full-log")
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_log(index, log_viewer::LogPart::Output, window, cx)
                }))
        });
        let status_icon = match status {
            ToolStatus::Running => Spinner::new()
                .size(IconSize::XSmall)
                .color(Color::Accent)
                .into_any_element(),
            ToolStatus::Done if is_codemode => Label::new("#")
                .size(LabelSize::Small)
                .color(Color::Muted)
                .monospace()
                .into_any_element(),
            ToolStatus::Done => Icon::new(IconName::Check)
                .size(IconSize::XSmall)
                .color(Color::Success)
                .into_any_element(),
            ToolStatus::Failed => Icon::new(IconName::Close)
                .size(IconSize::XSmall)
                .color(Color::Error)
                .into_any_element(),
        };
        let show_card_frame = open
            || session_links.is_some()
            || plugin_view.is_some()
            || plugin_prompt.is_some();

        let nested_count_badge = codemode_details
            .as_ref()
            .filter(|d| !d.nested_calls.is_empty())
            .map(|d| {
                gpuicn::badge::Badge::new(t!(
                    "codemode-calls-badge",
                    count = d.nested_calls.len()
                ))
                .variant(gpuicn::badge::BadgeVariant::Secondary)
            });

        let diff_paths = file
            .as_ref()
            .map(|target| vec![target.resolved_path(&self.workspace)])
            .unwrap_or_default();
        let diff_badge = diff_stats.filter(|s| !s.is_empty()).map(|stats| {
            self.render_diff_stats_badge(
                ("tool-diff-badge", index).into(),
                stats,
                diff_paths,
                None,
                cx,
            )
        });

        let body: Option<AnyElement> = if open && has_structured_codemode {
            codemode_details
                .as_deref()
                .map(|details| self.render_structured_codemode(index, call, output, details, cx))
        } else {
            None
        };

        let ui_radius = cx.ui_theme().radius.lg;
        Some(
            v_flex()
                .rounded(ui_radius)
                .when(show_card_frame, |this| {
                    this.border_1().border_color(colors.border_variant)
                })
                .overflow_hidden()
                .child(
                    h_flex()
                        .gap(px(6.))
                        .h(ui_px(26., cx))
                        .pl(px(if show_card_frame { 8. } else { 4. }))
                        .pr(px(4.))
                        .rounded(ui_radius)
                        .when(show_card_frame, |this| this.bg(colors.elevated_surface_background))
                        .when(!show_card_frame, |this| {
                            this.hover(|style| style.bg(colors.ghost_element_hover))
                        })
                        .child(status_icon)
                        .when(
                            !is_codemode
                                && !(file.is_some() && tool_icon(name) == IconName::File),
                            |this| {
                                this.child(
                                    Icon::new(tool_icon(name))
                                        .size(IconSize::XSmall)
                                        .color(Color::Muted),
                                )
                            },
                        )
                        .child(
                            Label::new(if is_codemode {
                                t!("chat-codemode-label")
                            } else {
                                name.clone()
                            })
                            .size(LabelSize::Small)
                            .weight(FontWeight::MEDIUM),
                        )
                        .children(nested_count_badge)
                        .child({
                            let display_detail = attachments::display_text(detail);
                            let label = Label::new(display_detail.clone())
                                .size(LabelSize::Small)
                                .color(Color::Muted)
                                .monospace()
                                .truncate();
                            let header = h_flex().flex_1().min_w(px(0.)).h_full();
                            match file.clone() {
                                Some(file) => {
                                    let icon_stem =
                                        crate::ui::file_icon::icon_name_for_path(file.raw_path());
                                    header
                                        .child(
                                            h_flex()
                                                .id(("tool-path", index))
                                                .gap(px(5.))
                                                .min_w(px(0.))
                                                .mx(px(-3.))
                                                .px(px(3.))
                                                .rounded(px(3.))
                                                .cursor_pointer()
                                                .hover(|style| style.bg(colors.ghost_element_hover))
                                                .tooltip(Tooltip::text(t!("chat-open-file")))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.open_file_target(file.clone(), cx)
                                                }))
                                                .child(
                                                    FileTypeIcon::from_stem(icon_stem)
                                                        .size(IconSize::XSmall),
                                                )
                                                .child(div().min_w(px(0.)).child(label)),
                                        )
                                        .into_any_element()
                                }
                                None => {
                                    let detail_el = render_non_file_tool_detail(&display_detail);
                                    if has_details {
                                        header
                                            .id(("tool-header", index))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle_tool(index, open, cx)
                                            }))
                                            .child(detail_el)
                                            .into_any_element()
                                    } else {
                                        header.child(detail_el).into_any_element()
                                    }
                                }
                            }
                        })
                        .children(diff_badge)
                        .when_some(timing, |this, timing| {
                            this.child(
                                Label::new(timing)
                                    .size(LabelSize::XSmall)
                                    .color(Color::Placeholder),
                            )
                        })
                        .when(self.can_fork(), |this| {
                            this.child(
                                div()
                                    .opacity(0.)
                                    .group_hover(ROW_GROUP, |style| style.opacity(1.))
                                    .child(
                                        IconButton::new(("fork", index), IconName::Fork)
                                            .size(ButtonSize::Compact)
                                            .icon_size(IconSize::XSmall)
                                            .tooltip(Tooltip::text(t!("chat-fork-after-this-turn")))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.fork_from_row(index, cx)
                                            })),
                                    ),
                            )
                        })
                        .children(log_button)
                        .when(has_details, |this| {
                            this.child(disclosure_button(
                                ("tool-disclosure", index),
                                open,
                                if has_call {
                                    Disclosed::Details
                                } else {
                                    Disclosed::Output
                                },
                                cx.listener(move |this, _, _, cx| {
                                    this.toggle_tool(index, open, cx)
                                }),
                            ))
                        }),
                )
                .when_some(body, |this, structured| this.child(structured))
                .when(open && !has_structured_codemode && has_call, |this| {
                    this.child(self.render_tool_call(index, call, &colors, cx))
                })
                .when(open && !has_structured_codemode && has_output, |this| {
                    let spans = tool_output_spans(name, detail, output, &colors);
                    let base_color = if spans.is_empty() {
                        Color::Muted
                    } else {
                        Color::Default
                    };
                    this.child(
                        div()
                            .px(px(8.))
                            .py(px(6.))
                            .border_t_1()
                            .border_color(colors.border_variant)
                            .child(
                                SelectableText::new(
                                    key("output"),
                                    SharedString::from(output.clone()),
                                    &self.selection,
                                )
                                .spans(spans)
                                .size(LabelSize::XSmall)
                                .color(base_color)
                                .monospace(),
                            )
                            .when(!images.is_empty(), |this| {
                                this.child(
                                    div()
                                        .pt(px(6.))
                                        .child(self.render_thumbnails(index, images, cx)),
                                )
                            }),
                    )
                })
                .children(session_links)
                .children(plugin_prompt)
                .children(plugin_view)
                .into_any_element(),
        )
    }

    fn render_structured_codemode(
        &self,
        row_index: usize,
        call: &ToolCall,
        output: &str,
        details: &CodemodeDetails,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let font = crate::settings::Settings::get(cx).buffer_font_family.clone();

        // 1. Nested Calls section (first 6 + always running/failed, toggleable to show all).
        let show_all = self.expanded_codemode_lists.contains(&row_index);
        let total_calls = details.nested_calls.len();
        let visible_calls: Vec<&codemode::CodemodeNestedCall> = if show_all {
            details.nested_calls.iter().collect()
        } else {
            details
                .nested_calls
                .iter()
                .enumerate()
                .filter(|(i, c)| {
                    *i < CODEMODE_PREVIEW_CALLS
                        || matches!(
                            c.status,
                            NestedCallStatus::Running | NestedCallStatus::Failed
                        )
                })
                .map(|(_, c)| c)
                .collect()
        };
        let hidden_count = total_calls.saturating_sub(visible_calls.len());

        let nested_section = (!details.nested_calls.is_empty()).then(|| {
            v_flex()
                .w_full()
                .px(px(8.))
                .py(px(6.))
                .gap(px(3.))
                .border_t_1()
                .border_color(colors.border_variant)
                .children(visible_calls.into_iter().map(|nested| {
                    let call_id = nested.id.clone();
                    let expanded = self
                        .expanded_codemode_calls
                        .contains(&(row_index, call_id.clone()));
                    let has_body = !nested.output.trim().is_empty();
                    let icon = match nested.status {
                        NestedCallStatus::Running => Spinner::new()
                            .size(IconSize::XSmall)
                            .color(Color::Accent)
                            .into_any_element(),
                        NestedCallStatus::Done => Icon::new(IconName::Check)
                            .size(IconSize::XSmall)
                            .color(Color::Success)
                            .into_any_element(),
                        NestedCallStatus::Failed => Icon::new(IconName::Close)
                            .size(IconSize::XSmall)
                            .color(Color::Error)
                            .into_any_element(),
                    };
                    let path_target = nested.path.as_deref().and_then(FileTarget::from_mention);
                    let nested_diff_paths = path_target
                        .as_ref()
                        .map(|target| vec![target.resolved_path(&self.workspace)])
                        .unwrap_or_default();
                    let diff_badge = nested.diff_stats.filter(|s| !s.is_empty()).map(|stats| {
                        self.render_diff_stats_badge(
                            ElementId::Name(format!("nested-diff:{row_index}:{call_id}").into()),
                            stats,
                            nested_diff_paths,
                            None,
                            cx,
                        )
                    });
                    let call_id_click = call_id.clone();
                    let nested_file_icon = path_target
                        .as_ref()
                        .filter(|t| !t.raw_path().ends_with('/'))
                        .map(|t| crate::ui::file_icon::icon_name_for_path(t.raw_path()));
                    let nested_tool_icon = tool_icon(&nested.tool_name);
                    let show_nested_tool_icon =
                        !(nested_file_icon.is_some() && nested_tool_icon == IconName::File);
                    v_flex()
                        .w_full()
                        .rounded(px(5.))
                        .when(expanded, |this| {
                            this.border_1()
                                .border_color(colors.border_variant)
                                .bg(colors.editor_background)
                        })
                        .child(
                            h_flex()
                                .id(ElementId::Name(
                                    format!("nested-call:{row_index}:{call_id}").into(),
                                ))
                                .w_full()
                                .h(ui_px(24., cx))
                                .px(px(6.))
                                .gap(px(6.))
                                .rounded(px(5.))
                                .when(has_body, |this| {
                                    this.cursor_pointer()
                                        .hover(|style| style.bg(colors.ghost_element_hover))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let key = (row_index, call_id_click.clone());
                                            if !this.expanded_codemode_calls.remove(&key) {
                                                this.expanded_codemode_calls.insert(key);
                                            }
                                            this.splice_row(row_index);
                                            cx.notify();
                                        }))
                                })
                                .child(icon)
                                .when(show_nested_tool_icon, |this| {
                                    this.child(
                                        Icon::new(nested_tool_icon)
                                            .size(IconSize::XSmall)
                                            .color(Color::Muted),
                                    )
                                })
                                .child(
                                    Label::new(nested.tool_name.clone())
                                        .size(LabelSize::XSmall)
                                        .weight(FontWeight::MEDIUM),
                                )
                                .child(
                                    div().flex_1().min_w(px(0.)).child(match path_target {
                                        Some(target) => h_flex()
                                            .id(ElementId::Name(
                                                format!("nested-path:{row_index}:{call_id}").into(),
                                            ))
                                            .gap(px(4.))
                                            .min_w(px(0.))
                                            .cursor_pointer()
                                            .hover(|style| style.bg(colors.ghost_element_hover))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.open_file_target(target.clone(), cx);
                                            }))
                                            .when_some(nested_file_icon, |this, stem| {
                                                this.child(
                                                    FileTypeIcon::from_stem(stem)
                                                        .size(IconSize::XSmall),
                                                )
                                            })
                                            .child(
                                                div().min_w(px(0.)).child(
                                                    Label::new(nested.summary.clone())
                                                        .size(LabelSize::XSmall)
                                                        .color(Color::Muted)
                                                        .monospace()
                                                        .truncate(),
                                                ),
                                            )
                                            .into_any_element(),
                                        None => Label::new(nested.summary.clone())
                                            .size(LabelSize::XSmall)
                                            .color(Color::Muted)
                                            .monospace()
                                            .truncate()
                                            .into_any_element(),
                                    }),
                                )
                                .children(diff_badge)
                                .when_some(nested.duration_ms, |this, ms| {
                                    this.child(
                                        Label::new(format_duration(ms))
                                            .size(LabelSize::XSmall)
                                            .color(Color::Placeholder),
                                    )
                                })
                                .when(has_body, |this| {
                                    this.child(
                                        Icon::new(if expanded {
                                            IconName::ChevronDown
                                        } else {
                                            IconName::ChevronRight
                                        })
                                        .size(IconSize::XSmall)
                                        .color(Color::Placeholder),
                                    )
                                }),
                        )
                        .when(expanded && has_body, |this| {
                            let spans = tool_output_spans(
                                &nested.tool_name,
                                &nested.summary,
                                &nested.output,
                                &colors,
                            );
                            this.child(
                                div()
                                    .w_full()
                                    .px(px(8.))
                                    .py(px(6.))
                                    .border_t_1()
                                    .border_color(colors.border_variant)
                                    .child(
                                        SelectableText::new(
                                            SharedString::from(format!(
                                                "{row_index}:nested:{call_id}"
                                            )),
                                            SharedString::from(preview_lines(&nested.output)),
                                            &self.selection,
                                        )
                                        .spans(spans)
                                        .size(LabelSize::XSmall)
                                        .monospace(),
                                    ),
                            )
                        })
                }))
                .when(hidden_count > 0 || show_all && total_calls > CODEMODE_PREVIEW_CALLS, |this| {
                    this.child(
                        div()
                            .id(("codemode-show-all", row_index))
                            .px(px(6.))
                            .py(px(3.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .hover(|style| style.bg(colors.ghost_element_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.expanded_codemode_lists.remove(&row_index) {
                                    this.expanded_codemode_lists.insert(row_index);
                                }
                                this.splice_row(row_index);
                                cx.notify();
                            }))
                            .child(
                                Label::new(if show_all {
                                    t!("codemode-show-fewer")
                                } else {
                                    t!("codemode-show-all", count = total_calls)
                                })
                                .size(LabelSize::XSmall)
                                .color(Color::Accent),
                            ),
                    )
                })
        });

        // 2. Collapsible Script drawer with line numbers + copy.
        let script_open = self.expanded_codemode_scripts.contains(&row_index);
        let script_section = (!call.text.is_empty()).then(|| {
            let copy_script = call.text.to_string();
            let line_count = call.text.lines().count().max(1);
            let numbered = call
                .preview
                .lines()
                .enumerate()
                .map(|(i, l)| format!("{:>3} │ {l}", i + 1))
                .collect::<Vec<_>>()
                .join("\n");
            v_flex()
                .w_full()
                .border_t_1()
                .border_color(colors.border_variant)
                .child(
                    h_flex()
                        .id(("codemode-script-toggle", row_index))
                        .h(ui_px(24., cx))
                        .px(px(8.))
                        .gap(px(6.))
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.ghost_element_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.expanded_codemode_scripts.remove(&row_index) {
                                this.expanded_codemode_scripts.insert(row_index);
                            }
                            this.splice_row(row_index);
                            cx.notify();
                        }))
                        .child(
                            Icon::new(if script_open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(IconSize::XSmall)
                            .color(Color::Placeholder),
                        )
                        .child(
                            Label::new(t!("codemode-drawer-script"))
                                .size(LabelSize::XSmall)
                                .weight(FontWeight::MEDIUM)
                                .color(Color::Muted),
                        )
                        .child(
                            Label::new(t!("chat-codemode-lines", count = line_count))
                                .size(LabelSize::XSmall)
                                .color(Color::Placeholder),
                        )
                        .child(div().flex_1())
                        .child(
                            IconButton::new(("codemode-copy-script", row_index), IconName::Copy)
                                .size(ButtonSize::Compact)
                                .icon_size(IconSize::XSmall)
                                .tooltip(Tooltip::text(t!("ctx-copy")))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    crate::platform::write_clipboard(cx, copy_script.clone());
                                })),
                        ),
                )
                .when(script_open, |this| {
                    this.child(
                        div()
                            .w_full()
                            .px(px(8.))
                            .py(px(6.))
                            .bg(colors.code_block_background)
                            .child(
                                SelectableText::new(
                                    SharedString::from(format!("{row_index}:cm-script")),
                                    SharedString::from(numbered),
                                    &self.selection,
                                )
                                .size(LabelSize::XSmall)
                                .monospace(),
                            ),
                    )
                })
        });

        // 3. Collapsible Output / Console / Error drawer.
        let has_output_drawer =
            details.script_error.is_some() || !details.console.is_empty() || !output.trim().is_empty();
        let output_open = details.script_error.is_some()
            || self.expanded_codemode_outputs.contains(&row_index);
        let output_section = has_output_drawer.then(|| {
            v_flex()
                .w_full()
                .border_t_1()
                .border_color(colors.border_variant)
                .child(
                    h_flex()
                        .id(("codemode-output-toggle", row_index))
                        .h(ui_px(24., cx))
                        .px(px(8.))
                        .gap(px(6.))
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.ghost_element_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.expanded_codemode_outputs.remove(&row_index) {
                                this.expanded_codemode_outputs.insert(row_index);
                            }
                            this.splice_row(row_index);
                            cx.notify();
                        }))
                        .child(
                            Icon::new(if output_open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(IconSize::XSmall)
                            .color(Color::Placeholder),
                        )
                        .child(
                            Label::new(if details.script_error.is_some() {
                                t!("codemode-drawer-error")
                            } else {
                                t!("codemode-drawer-output")
                            })
                            .size(LabelSize::XSmall)
                            .weight(FontWeight::MEDIUM)
                            .color(if details.script_error.is_some() {
                                Color::Error
                            } else {
                                Color::Muted
                            }),
                        ),
                )
                .when(output_open, |this| {
                    this.child(
                        v_flex()
                            .w_full()
                            .px(px(8.))
                            .py(px(6.))
                            .gap(px(6.))
                            .when_some(details.script_error.clone(), |this, err| {
                                this.child(
                                    div()
                                        .w_full()
                                        .px(px(8.))
                                        .py(px(6.))
                                        .rounded(px(5.))
                                        .bg(colors.error_background)
                                        .font_family(font.clone())
                                        .text_size(ui_px(11.5, cx))
                                        .text_color(colors.error)
                                        .child(err),
                                )
                            })
                            .when(!details.console.is_empty(), |this| {
                                this.child(
                                    div()
                                        .w_full()
                                        .px(px(8.))
                                        .py(px(5.))
                                        .rounded(px(5.))
                                        .bg(colors.code_block_background)
                                        .font_family(font.clone())
                                        .text_size(ui_px(11.5, cx))
                                        .text_color(colors.text_muted)
                                        .child(details.console.join("\n")),
                                )
                            })
                            .when(!output.trim().is_empty(), |this| {
                                this.child(
                                    SelectableText::new(
                                        SharedString::from(format!("{row_index}:cm-output")),
                                        SharedString::from(output.to_string()),
                                        &self.selection,
                                    )
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted)
                                    .monospace(),
                                )
                            }),
                    )
                })
        });

        v_flex()
            .w_full()
            .children(nested_section)
            .children(script_section)
            .children(output_section)
            .into_any_element()
    }
}

/// Renders a non-`FileTarget` tool detail (e.g. `grep` `"pattern" in src/chat.rs`
/// or `find` targeting a single file) with an inline `FileTypeIcon` directly in
/// front of any detected file path, while keeping the enclosing row's
/// click-to-expand behavior unchanged.
fn render_non_file_tool_detail(detail: &str) -> AnyElement {
    let refs = markdown::find_inline_file_refs_in_prose(detail);
    if refs.is_empty() {
        return Label::new(detail.to_string())
            .size(LabelSize::Small)
            .color(Color::Muted)
            .monospace()
            .truncate()
            .into_any_element();
    }
    let mut row = h_flex().gap(px(4.)).min_w(px(0.)).overflow_hidden();
    let mut cursor = 0;
    for (idx, (range, _, stem)) in refs.iter().enumerate() {
        if range.start > cursor {
            let chunk = detail[cursor..range.start].trim_end_matches(' ');
            if !chunk.is_empty() {
                row = row.child(
                    div().flex_none().child(
                        Label::new(chunk.to_string())
                            .size(LabelSize::Small)
                            .color(Color::Muted)
                            .monospace(),
                    ),
                );
            }
        }
        let is_last = idx + 1 == refs.len() && detail[range.end..].trim().is_empty();
        let token = &detail[range.clone()];
        row = row.child(
            h_flex()
                .gap(px(4.))
                .min_w(px(0.))
                .when(!is_last, |this| this.flex_none())
                .child(FileTypeIcon::from_stem(*stem).size(IconSize::XSmall))
                .child(
                    div().min_w(px(0.)).child(
                        Label::new(token.to_string())
                            .size(LabelSize::Small)
                            .color(Color::Muted)
                            .monospace()
                            .truncate(),
                    ),
                ),
        );
        cursor = range.end;
    }
    if cursor < detail.len() {
        let tail = detail[cursor..].trim_start_matches(' ');
        if !tail.is_empty() {
            row = row.child(
                div().min_w(px(0.)).overflow_hidden().child(
                    Label::new(tail.to_string())
                        .size(LabelSize::Small)
                        .color(Color::Muted)
                        .monospace()
                        .truncate(),
                ),
            );
        }
    }
    row.into_any_element()
}
