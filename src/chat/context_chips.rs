//! Carried context chips above the composer (`Quote`, `Annotations`,
//! `GitHubRef`, `SidecarLinked`, `SidecarConclusion`) with click-to-inspect
//! popover, expand-into-editor, and CLI-compatible Markdown serialization.

use gpui::{Anchor, MouseButton, anchored, deferred, div, prelude::*, px};

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PromptContextKind {
    Quote,
    Annotations,
    GitHubRef,
    SidecarLinked,
    SidecarConclusion,
}

impl PromptContextKind {
    pub fn as_tag(self) -> &'static str {
        match self {
            Self::Quote => "quote",
            Self::Annotations => "annotations",
            Self::GitHubRef => "github",
            Self::SidecarLinked => "sidecar-linked",
            Self::SidecarConclusion => "sidecar-conclusion",
        }
    }

    pub fn from_tag(tag: &str) -> Self {
        match tag.trim() {
            "annotations" => Self::Annotations,
            "github" => Self::GitHubRef,
            "sidecar-linked" => Self::SidecarLinked,
            "sidecar-conclusion" => Self::SidecarConclusion,
            _ => Self::Quote,
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Quote => IconName::Message,
            Self::Annotations => IconName::Pencil,
            Self::GitHubRef => IconName::Fork,
            Self::SidecarLinked | Self::SidecarConclusion => IconName::Sparkle,
        }
    }

    pub fn prefix_label(self) -> String {
        match self {
            Self::Quote => t!("ctx-kind-quote"),
            Self::Annotations => t!("ctx-kind-annotations"),
            Self::GitHubRef => t!("ctx-kind-github"),
            Self::SidecarLinked => t!("ctx-kind-sidecar-linked"),
            Self::SidecarConclusion => t!("ctx-kind-sidecar-conclusion"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PromptContext {
    pub id: u64,
    pub kind: PromptContextKind,
    pub source_label: Option<String>,
    pub preview: String,
    pub body: String,
}

impl PromptContext {
    pub fn new(
        id: u64,
        kind: PromptContextKind,
        source_label: Option<String>,
        body: String,
    ) -> Self {
        let preview = collapse_preview(&body, 72);
        Self {
            id,
            kind,
            source_label,
            preview,
            body,
        }
    }

    pub fn heading(&self) -> String {
        match &self.source_label {
            Some(label) if !label.trim().is_empty() => {
                format!("{} · {}", self.kind.prefix_label(), label.trim())
            }
            _ => self.kind.prefix_label(),
        }
    }

    pub fn pill_summary(&self) -> String {
        match &self.source_label {
            Some(label) if !label.trim().is_empty() && !self.preview.is_empty() => {
                format!("{} · {}", label.trim(), self.preview)
            }
            Some(label) if !label.trim().is_empty() => label.trim().to_string(),
            _ => self.preview.clone(),
        }
    }
}

fn collapse_preview(raw: &str, max_chars: usize) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (idx, ch) in collapsed.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

const CTX_OPEN_PREFIX: &str = "<!-- pie-ctx:";
const CTX_CLOSE: &str = "<!-- /pie-ctx -->";

/// Serializes carried contexts ahead of `user_text` in a CLI-readable format
/// that `parse_contexts` can round-trip cleanly for user bubbles.
pub(crate) fn serialize_contexts(contexts: &[PromptContext], user_text: &str) -> String {
    if contexts.is_empty() {
        return user_text.to_string();
    }
    let mut out = String::new();
    for ctx in contexts {
        let source = ctx
            .source_label
            .as_deref()
            .unwrap_or_default()
            .replace("-->", "")
            .replace('\n', " ");
        out.push_str(CTX_OPEN_PREFIX);
        out.push_str(ctx.kind.as_tag());
        if !source.is_empty() {
            out.push('|');
            out.push_str(source.trim());
        }
        out.push_str(" -->\n");
        out.push_str(ctx.body.trim_end());
        out.push('\n');
        out.push_str(CTX_CLOSE);
        out.push_str("\n\n");
    }
    out.push_str(user_text);
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedPrompt {
    pub contexts: Vec<PromptContext>,
    pub raw_prefix: Option<String>,
    pub user_text: String,
}

/// Extracts leading `<!-- pie-ctx:... -->` blocks from a stored user message.
pub(crate) fn parse_contexts(raw: &str) -> ParsedPrompt {
    let mut rest = raw;
    let mut contexts = Vec::new();
    let mut consumed_end = 0usize;
    let mut next_id = 1u64;

    loop {
        let trimmed_lead = rest.trim_start_matches(['\n', '\r']);
        let lead_offset = raw.len() - trimmed_lead.len();
        let Some(after_open) = trimmed_lead.strip_prefix(CTX_OPEN_PREFIX) else {
            break;
        };
        let Some(header_end) = after_open.find(" -->") else {
            break;
        };
        let header = &after_open[..header_end];
        let body_start_str = after_open[header_end + 4..].trim_start_matches(['\r', '\n']);
        let Some(close_pos) = body_start_str.find(CTX_CLOSE) else {
            break;
        };
        let body = body_start_str[..close_pos].trim_end().to_string();
        let (kind_tag, source_label) = match header.split_once('|') {
            Some((k, s)) => (k, (!s.trim().is_empty()).then(|| s.trim().to_string())),
            None => (header, None),
        };
        contexts.push(PromptContext::new(
            next_id,
            PromptContextKind::from_tag(kind_tag),
            source_label,
            body,
        ));
        next_id += 1;

        let after_close = &body_start_str[close_pos + CTX_CLOSE.len()..];
        let after_close_trimmed = after_close.trim_start_matches(['\r', '\n']);
        consumed_end = raw.len() - after_close_trimmed.len();
        let _ = lead_offset;
        rest = after_close;
    }

    if contexts.is_empty() {
        ParsedPrompt {
            contexts,
            raw_prefix: None,
            user_text: raw.to_string(),
        }
    } else {
        let raw_prefix = raw[..consumed_end].trim_end().to_string();
        let user_text = raw[consumed_end..].to_string();
        ParsedPrompt {
            contexts,
            raw_prefix: (!raw_prefix.is_empty()).then_some(raw_prefix),
            user_text,
        }
    }
}

impl ChatView {
    pub(crate) fn append_composer_context(
        &mut self,
        kind: PromptContextKind,
        source_label: Option<String>,
        body: String,
        cx: &mut Context<Self>,
    ) {
        if body.trim().is_empty() {
            return;
        }
        self.next_context_id += 1;
        let id = self.next_context_id;
        self.composer_contexts
            .push(PromptContext::new(id, kind, source_label, body));
        cx.notify();
    }

    pub(super) fn remove_composer_context(&mut self, id: u64, cx: &mut Context<Self>) {
        self.composer_contexts.retain(|ctx| ctx.id != id);
        if self.inspecting_context_id == Some(id) {
            self.inspecting_context_id = None;
        }
        cx.notify();
    }

    pub(super) fn expand_composer_context_into_editor(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pos) = self.composer_contexts.iter().position(|ctx| ctx.id == id) else {
            return;
        };
        let ctx = self.composer_contexts.remove(pos);
        if self.inspecting_context_id == Some(id) {
            self.inspecting_context_id = None;
        }
        self.composer.update(cx, |composer, cx| {
            let needs_gap = !composer.text().is_empty() && !composer.text().ends_with('\n');
            let insertion = if needs_gap {
                format!("\n\n{}", ctx.body)
            } else {
                ctx.body
            };
            composer.insert_text(&insertion, false, false, cx);
        });
        let focus = self.composer.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    pub(super) fn render_context_chips_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.composer_contexts.is_empty() {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let total = self.composer_contexts.len();

        let pills: Vec<AnyElement> = self
            .composer_contexts
            .iter()
            .map(|ctx| {
                let id = ctx.id;
                let inspecting = self.inspecting_context_id == Some(id);
                let is_linked = ctx.kind == PromptContextKind::SidecarLinked;
                let tint = if is_linked {
                    colors.text_muted
                } else {
                    colors.text_accent
                };
                let tip_body = collapse_preview(&ctx.body, 180);
                let pill_row = h_flex()
                    .id(("ctx-chip", id))
                    .w_full()
                    .gap(px(6.))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(8.))
                    .bg(if inspecting {
                        tint.opacity(0.15)
                    } else {
                        tint.opacity(0.08)
                    })
                    .border_1()
                    .border_color(tint.opacity(if inspecting { 0.4 } else { 0.2 }))
                    .hover(|style| style.bg(tint.opacity(0.14)))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .tooltip(Tooltip::text(tip_body))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.inspecting_context_id =
                            if this.inspecting_context_id == Some(id) {
                                None
                            } else {
                                Some(id)
                            };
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
                                .color(if is_linked {
                                    Color::Muted
                                } else {
                                    Color::Accent
                                })
                                .into_any_element(),
                        },
                    )
                    .child(
                        Label::new(ctx.kind.prefix_label())
                            .size(LabelSize::XSmall)
                            .weight(FontWeight::SEMIBOLD)
                            .color(if is_linked { Color::Muted } else { Color::Accent }),
                    )
                    .child(
                        div().flex_1().min_w(px(0.)).child(
                            Label::new(ctx.pill_summary())
                                .size(LabelSize::XSmall)
                                .color(Color::Default)
                                .truncate(),
                        ),
                    )
                    .child(
                        IconButton::new(("ctx-chip-remove", id), IconName::Close)
                            .size(ButtonSize::Compact)
                            .icon_size(IconSize::XSmall)
                            .tooltip(Tooltip::text(t!("ctx-remove")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.remove_composer_context(id, cx);
                            })),
                    );

                let popover = inspecting.then(|| self.render_context_inspector_popover(ctx, cx));

                div()
                    .relative()
                    .w_full()
                    .child(pill_row)
                    .when_some(popover, |this, pop| {
                        this.child(
                            div().absolute().top_0().left_0().child(
                                deferred(
                                    anchored()
                                        .anchor(Anchor::BottomLeft)
                                        .snap_to_window_with_margin(px(8.))
                                        .child(div().pb(px(6.)).child(pop)),
                                )
                                .with_priority(2),
                            ),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        let stack: AnyElement = if total > 3 {
            div()
                .id("composer-ctx-chips-scroll")
                .w_full()
                .max_h(ui_px(96., cx))
                .overflow_y_scroll()
                .child(v_flex().w_full().gap(px(4.)).children(pills))
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap(px(4.))
                .children(pills)
                .into_any_element()
        };

        Some(
            div()
                .w_full()
                .px(px(10.))
                .pt(px(8.))
                .child(stack)
                .into_any_element(),
        )
    }

    fn render_context_inspector_popover(
        &self,
        ctx: &PromptContext,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let id = ctx.id;
        let copy_body = ctx.body.clone();
        let font = crate::settings::Settings::get(cx).buffer_font_family.clone();

        v_flex()
            .id(("ctx-popover", id))
            .occlude()
            .w(px(420.))
            .p(px(10.))
            .gap(px(8.))
            .rounded(px(10.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.elevated_surface_background)
            .shadow_lg()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.inspecting_context_id = None;
                cx.notify();
            }))
            .child(
                h_flex()
                    .w_full()
                    .gap(px(6.))
                    .child(
                        Icon::new(ctx.kind.icon())
                            .size(IconSize::XSmall)
                            .color(Color::Accent),
                    )
                    .child(
                        div().flex_1().min_w(px(0.)).child(
                            Label::new(ctx.heading())
                                .size(LabelSize::Small)
                                .weight(FontWeight::SEMIBOLD)
                                .truncate(),
                        ),
                    )
                    .child(
                        Button::new(("ctx-copy", id), t!("ctx-copy"))
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                crate::platform::write_clipboard(cx, copy_body.clone());
                                this.inspecting_context_id = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new(("ctx-expand", id), t!("ctx-expand-into-editor"))
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Filled)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.expand_composer_context_into_editor(id, window, cx);
                            })),
                    )
                    .child(
                        Button::new(("ctx-del", id), t!("ctx-remove"))
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_composer_context(id, cx);
                            })),
                    ),
            )
            .child(div().h(px(1.)).bg(colors.border_variant))
            .child(
                div()
                    .id(("ctx-body-scroll", id))
                    .w_full()
                    .max_h(ui_px(220., cx))
                    .overflow_y_scroll()
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(6.))
                    .bg(colors.code_block_background)
                    .font_family(font)
                    .text_size(ui_px(12., cx))
                    .text_color(colors.text)
                    .child(ctx.body.clone()),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_serialized_contexts() {
        let contexts = vec![
            PromptContext::new(
                1,
                PromptContextKind::Quote,
                Some("src/chat.rs:42".into()),
                "let x = 1;\nlet y = 2;".into(),
            ),
            PromptContext::new(
                2,
                PromptContextKind::GitHubRef,
                Some("PR #128".into()),
                "Fix streaming fold barrier".into(),
            ),
        ];
        let encoded = serialize_contexts(&contexts, "Please review this.");
        let parsed = parse_contexts(&encoded);
        assert_eq!(parsed.contexts.len(), 2);
        assert_eq!(parsed.contexts[0].kind, PromptContextKind::Quote);
        assert_eq!(
            parsed.contexts[0].source_label.as_deref(),
            Some("src/chat.rs:42")
        );
        assert_eq!(parsed.contexts[0].body, "let x = 1;\nlet y = 2;");
        assert_eq!(parsed.contexts[1].kind, PromptContextKind::GitHubRef);
        assert_eq!(parsed.user_text, "Please review this.");
        assert!(parsed.raw_prefix.is_some());
    }

    #[test]
    fn leaves_plain_prompts_untouched() {
        let parsed = parse_contexts("Just a regular message");
        assert!(parsed.contexts.is_empty());
        assert!(parsed.raw_prefix.is_none());
        assert_eq!(parsed.user_text, "Just a regular message");
    }
}
