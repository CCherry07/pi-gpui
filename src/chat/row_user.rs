//! User message bubble rendering: carried context chips, auto-collapse for long
//! prompts, inline edit & resend, explicit resend, and clickable image thumbnails.

use gpui::{FontWeight, MouseButton, div, prelude::*, px};

use super::context_chips;
use super::*;

const USER_COLLAPSE_LINES: usize = 8;
const USER_COLLAPSE_CHARS: usize = 600;

/// Active in-place editor inside a historical user message bubble.
pub(super) struct InlineEditState {
    pub row: usize,
    pub input: Entity<TextInput>,
    /// Original serialized `<!-- pie-ctx:... -->` prefix preserved on save.
    pub raw_prefix: Option<String>,
}

fn should_collapse_user_text(text: &str) -> bool {
    text.lines().count() > USER_COLLAPSE_LINES || text.chars().count() > USER_COLLAPSE_CHARS
}

fn collapsed_user_preview(text: &str) -> String {
    let lines: Vec<&str> = text.lines().take(USER_COLLAPSE_LINES).collect();
    let joined = lines.join("\n");
    truncate_chars(&joined, USER_COLLAPSE_CHARS)
}

impl ChatView {
    /// Opens an inline editor inside user message `row`, keeping any serialized
    /// `<!-- pie-ctx:... -->` prefix intact.
    pub(super) fn start_inline_edit(
        &mut self,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_fork() {
            return;
        }
        let Some(Row::User { text, .. }) = self.rows.get(row) else {
            return;
        };
        let parsed = context_chips::parse_contexts(text);
        let editable = sessions::typed_text(&parsed.user_text);
        let input = cx.new(|cx| {
            let mut field = TextInput::new(t!("chat-message-placeholder"), cx).with_min_lines(2.);
            field.set_text(editable, cx);
            field
        });
        let focus = input.read(cx).focus_handle(cx);
        self.inline_edit = Some(InlineEditState {
            row,
            input,
            raw_prefix: parsed.raw_prefix,
        });
        window.focus(&focus, cx);
        self.splice_row(row);
        cx.notify();
    }

    pub(super) fn cancel_inline_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(edit) = self.inline_edit.take() {
            self.splice_row(edit.row);
            window.focus(&self.composer_focus_handle(cx), cx);
            cx.notify();
        }
    }

    pub(super) fn confirm_inline_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.inline_edit.take() else {
            return;
        };
        let edited_body = edit.input.read(cx).submit_text();
        let trimmed = edited_body.trim();
        if trimmed.is_empty() && edit.raw_prefix.is_none() {
            self.splice_row(edit.row);
            window.focus(&self.composer_focus_handle(cx), cx);
            cx.notify();
            return;
        }
        let full_prompt = match edit.raw_prefix {
            Some(prefix) if !prefix.is_empty() => format!("{prefix}\n\n{trimmed}"),
            _ => trimmed.to_string(),
        };
        self.pending_inline_resend = Some(full_prompt);
        self.splice_row(edit.row);
        window.focus(&self.composer_focus_handle(cx), cx);
        self.jump_to_row(edit.row, cx);
    }

    /// Re-sends a user message directly as a fresh turn.
    pub(super) fn resend_user_row(&mut self, row: usize, cx: &mut Context<Self>) {
        if !matches!(self.connection, Connection::Ready(_))
            || self.is_running()
            || self.compacting
            || self.navigating.is_some()
        {
            return;
        }
        let Some(Row::User { text, images, .. }) = self.rows.get(row) else {
            return;
        };
        let raw = text.to_string();
        let images = images.clone();
        let (sent, kept) = slash::with_skills(&raw, &self.slash_commands);
        self.send_message(sent, kept, images, Origin::Composer, cx);
    }

    /// Switches to a sibling branch (`delta = -1` for previous, `+1` for next)
    /// for the user message at `row`.
    pub(super) fn switch_user_branch(
        &mut self,
        row: usize,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        if !self.can_fork() {
            return;
        }
        let Some(info) = self.user_branch_info_for_row(row) else {
            return;
        };
        let total = info.sibling_leaf_ids.len();
        if total <= 1 {
            return;
        }
        let next_idx = (info.current_index as isize + delta).rem_euclid(total as isize) as usize;
        if next_idx == info.current_index {
            return;
        }
        let target_id = info.sibling_leaf_ids[next_idx].clone();
        let synthetic = tree::TreeLine {
            id: target_id,
            parent_id: None,
            kind: tree::NodeKind::Assistant,
            text: String::new(),
            gutter: Vec::new(),
            active: false,
            current: false,
            label: None,
        };
        let previous_len = self.rows.len();
        self.navigate_to(&synthetic, false);
        self.sync_list(previous_len, Vec::new());
        cx.notify();
    }

    /// Looks up sibling branch metadata for `Row::User` at `row`.
    pub(super) fn user_branch_info_for_row(&self, row: usize) -> Option<&tree::UserBranchInfo> {
        let Some(Row::User { text, .. }) = self.rows.get(row) else {
            return None;
        };
        if self.branch_siblings.is_empty() {
            return None;
        }
        let user_ordinal = self.rows[..row]
            .iter()
            .filter(|r| matches!(r, Row::User { .. }))
            .count();
        let wanted: String = text.split_whitespace().collect();
        self.branch_siblings
            .get(user_ordinal)
            .filter(|info| info.text_key == wanted)
            .or_else(|| {
                self.branch_siblings
                    .iter()
                    .find(|info| info.text_key == wanted)
            })
    }

    pub(super) fn render_user_row(
        &self,
        index: usize,
        text: &SharedString,
        steering: bool,
        images: &[Picture],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let user_bubble = cx.theme().user_bubble();
        let key = |part: &str| SharedString::from(format!("{index}:{part}"));

        // Active inline editor replaces the bubble body.
        if let Some(edit) = self.inline_edit.as_ref().filter(|e| e.row == index) {
            return div()
                .w_full()
                .child(
                    h_flex().w_full().justify_end().child(
                        v_flex()
                            .w_full()
                            .max_w(gpui::relative(0.86))
                            .p(px(10.))
                            .gap(px(8.))
                            .rounded(px(14.))
                            .border_1()
                            .border_color(colors.border_focused)
                            .bg(colors.elevated_surface_background)
                            .on_action(cx.listener(|this, _: &Submit, window, cx| {
                                this.confirm_inline_edit(window, cx);
                            }))
                            .child(edit.input.clone())
                            .child(
                                h_flex()
                                    .w_full()
                                    .justify_end()
                                    .gap(px(6.))
                                    .child(
                                        Button::new("inline-edit-cancel", t!("user-edit-cancel"))
                                            .size(ButtonSize::Compact)
                                            .style(ButtonStyle::Subtle)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.cancel_inline_edit(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("inline-edit-send", t!("user-edit-send"))
                                            .size(ButtonSize::Compact)
                                            .style(ButtonStyle::Tinted(TintColor::Accent))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.confirm_inline_edit(window, cx);
                                            })),
                                    ),
                            ),
                    ),
                )
                .into_any_element();
        }

        let parsed = context_chips::parse_contexts(text);
        let (skills, body) = sessions::split_skill_blocks(&parsed.user_text);
        let full_display = attachments::display_text(body);
        let collapsible = should_collapse_user_text(&full_display);
        let is_expanded = !collapsible || self.expanded_user_rows.contains(&index);
        let display = if is_expanded {
            full_display
        } else {
            collapsed_user_preview(&full_display)
        };

        let settings = crate::settings::Settings::get(cx);
        let text_el = (!display.is_empty()).then(|| {
            let (mention_text, spans) = build_user_mention_text(&display, colors.text_accent);
            SelectableText::new(key("user"), mention_text, &self.selection)
                .text_size(px(settings.agent_font_size), px(settings.agent_line_height()))
                .wrap_when_wider()
                .spans(spans)
        });

        let has_chips = !parsed.contexts.is_empty() || !skills.is_empty();
        let tight_width = if !has_chips && !collapsible {
            text_el
                .as_ref()
                .map(|el| el.natural_width(window, cx) + px(32.))
        } else {
            None
        };

        let font = settings.buffer_font_family.clone();
        let ctx_chips = (!parsed.contexts.is_empty()).then(|| {
            v_flex()
                .w_full()
                .gap(px(4.))
                .when(!body.is_empty() || !skills.is_empty(), |this| {
                    this.mb(px(6.))
                })
                .children(parsed.contexts.iter().map(|ctx| {
                    let ctx_id = ctx.id;
                    let open = self.expanded_user_contexts.contains(&(index, ctx_id));
                    v_flex()
                        .w_full()
                        .rounded(px(7.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.panel_background)
                        .overflow_hidden()
                        .child(
                            h_flex()
                                .id(ElementId::Name(
                                    format!("user-ctx:{index}:{ctx_id}").into(),
                                ))
                                .w_full()
                                .px(px(8.))
                                .py(px(4.))
                                .gap(px(6.))
                                .cursor_pointer()
                                .hover(|style| style.bg(colors.element_hover))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if !this.expanded_user_contexts.remove(&(index, ctx_id)) {
                                        this.expanded_user_contexts.insert((index, ctx_id));
                                    }
                                    this.splice_row(index);
                                    cx.notify();
                                }))
                                .child(
                                    match ctx
                                        .source_label
                                        .as_deref()
                                        .and_then(crate::ui::file_icon::extract_file_path_from_label)
                                    {
                                        Some(path) => FileTypeIcon::from_path(path)
                                            .size(IconSize::XSmall)
                                            .into_any_element(),
                                        None => Icon::new(ctx.kind.icon())
                                            .size(IconSize::XSmall)
                                            .color(Color::Accent)
                                            .into_any_element(),
                                    },
                                )
                                .child(
                                    Label::new(ctx.heading())
                                        .size(LabelSize::XSmall)
                                        .weight(FontWeight::MEDIUM)
                                        .color(Color::Accent),
                                )
                                .child(
                                    div().flex_1().min_w(px(0.)).child(
                                        Label::new(ctx.preview.clone())
                                            .size(LabelSize::XSmall)
                                            .color(Color::Muted)
                                            .truncate(),
                                    ),
                                )
                                .child(
                                    Icon::new(if open {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size(IconSize::XSmall)
                                    .color(Color::Placeholder),
                                ),
                        )
                        .when(open, |this| {
                            this.child(
                                div()
                                    .w_full()
                                    .px(px(8.))
                                    .py(px(6.))
                                    .border_t_1()
                                    .border_color(colors.border_variant)
                                    .font_family(font.clone())
                                    .text_size(ui_px(11.5, cx))
                                    .text_color(colors.text_muted)
                                    .child(ctx.body.clone()),
                            )
                        })
                }))
        });

        div()
            .w_full()
            .when(steering, |this| {
                this.child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .mb(px(4.))
                        .gap(px(4.))
                        .child(
                            Icon::new(IconName::ArrowUp)
                                .size(IconSize::XSmall)
                                .color(Color::Accent),
                        )
                        .child(
                            Label::new(t!("chat-steering-message"))
                                .size(LabelSize::XSmall)
                                .color(Color::Accent),
                        ),
                )
            })
            .child(
                h_flex().w_full().justify_end().child(
                    v_flex()
                        .min_w(px(0.))
                        .map(|this| match tight_width {
                            Some(width) => this.w(width).max_w(gpui::relative(0.82)),
                            None => this.w_full().max_w(gpui::relative(0.82)),
                        })
                        .px(px(14.))
                        .py(px(8.))
                        .rounded(px(18.))
                        .bg(user_bubble)
                        .children(ctx_chips)
                        .when(!skills.is_empty(), |this| {
                            this.child(
                                h_flex()
                                    .flex_wrap()
                                    .gap(px(4.))
                                    .when(!body.is_empty(), |this| this.mb(px(6.)))
                                    .children(skills.iter().map(|skill| {
                                        h_flex()
                                            .h(ui_px(20., cx))
                                            .px(px(6.))
                                            .gap(px(4.))
                                            .rounded(px(4.))
                                            .border_1()
                                            .border_color(colors.border_variant)
                                            .bg(colors.element_background)
                                            .child(
                                                Icon::new(IconName::Sparkle)
                                                    .size(IconSize::XSmall)
                                                    .color(Color::Muted),
                                            )
                                            .child(
                                                Label::new(skill.to_string())
                                                    .size(LabelSize::XSmall)
                                                    .color(Color::Muted),
                                            )
                                    })),
                            )
                        })
                        .children(text_el)
                        .when(collapsible, |this| {
                            this.child(
                                h_flex().pt(px(4.)).child(
                                    div()
                                        .id(("user-collapse-toggle", index))
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(px(4.))
                                        .cursor_pointer()
                                        .hover(|style| style.bg(colors.element_hover))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if !this.expanded_user_rows.remove(&index) {
                                                this.expanded_user_rows.insert(index);
                                            }
                                            this.splice_row(index);
                                            cx.notify();
                                        }))
                                        .child(
                                            Label::new(if is_expanded {
                                                t!("user-msg-show-less")
                                            } else {
                                                t!("user-msg-show-full")
                                            })
                                            .size(LabelSize::XSmall)
                                            .color(Color::Accent),
                                        ),
                                ),
                            )
                        }),
                ),
            )
            .when(!images.is_empty(), |this| {
                this.child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .mt(px(4.))
                        .child(self.render_thumbnails(index, images, cx)),
                )
            })
            .into_any_element()
    }
}

fn build_user_mention_text(
    display: &str,
    mention_color: gpui::Hsla,
) -> (String, Vec<(std::ops::Range<usize>, crate::selectable::SpanStyle)>) {
    let ranges = mention::find_mentions(display);
    if ranges.is_empty() {
        return (display.to_string(), Vec::new());
    }
    let mut out = String::with_capacity(
        display.len() + ranges.len() * crate::selectable::INLINE_ICON_SPACER.len(),
    );
    let mut spans = Vec::with_capacity(ranges.len());
    let mut cursor = 0;
    for range in ranges {
        if range.start > cursor {
            out.push_str(&display[cursor..range.start]);
        }
        let token = &display[range.clone()];
        let is_file = crate::ui::file_icon::is_file_mention(token);
        let span_start = out.len();
        if is_file {
            out.push_str(crate::selectable::INLINE_ICON_SPACER);
        }
        out.push_str(token);
        let span_end = out.len();
        spans.push((
            span_start..span_end,
            crate::selectable::SpanStyle {
                code: is_file,
                color: Some(mention_color),
                background: Some(mention_color.opacity(0.12)),
                mention: Some(token.to_string().into()),
                file_icon: is_file.then(|| crate::ui::file_icon::icon_name_for_path(token)),
                ..Default::default()
            },
        ));
        cursor = range.end;
    }
    if cursor < display.len() {
        out.push_str(&display[cursor..]);
    }
    (out, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_bubble_adds_file_icons_only_to_file_mentions() {
        let input = "Check @src/chat.rs, @\"docs/my notes.md\", @MainActor, and @src/ please";
        let (rebuilt, spans) = build_user_mention_text(input, gpui::hsla(0.6, 0.8, 0.5, 1.0));
        assert_eq!(crate::selectable::strip_inline_icon_spacers(&rebuilt), input);
        assert_eq!(spans.len(), 4);
        assert_eq!(spans[0].1.file_icon, Some("rust"));
        assert!(spans[0].1.code, "file mention should use scaled code pill layout");
        assert!(spans[0].1.background.is_some(), "file mention should preserve resting pill background");
        assert!(rebuilt[spans[0].0.clone()].starts_with(crate::selectable::INLINE_ICON_SPACER));
        assert_eq!(spans[1].1.file_icon, Some("markdown"));
        assert!(spans[1].1.code, "quoted file mention should use scaled code pill layout");
        assert!(rebuilt[spans[1].0.clone()].starts_with(crate::selectable::INLINE_ICON_SPACER));
        assert_eq!(spans[2].1.file_icon, None);
        assert!(!spans[2].1.code);
        assert!(!rebuilt[spans[2].0.clone()].contains(crate::selectable::INLINE_ICON_SPACER));
        assert_eq!(spans[3].1.file_icon, None);
        assert!(!spans[3].1.code);
        assert!(!rebuilt[spans[3].0.clone()].contains(crate::selectable::INLINE_ICON_SPACER));
    }
}
