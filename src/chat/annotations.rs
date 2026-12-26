//! Floating selection action bar (`Annotate` · `Ask Sidecar` · `Quote` · `Copy`),
//! Quick Annotation overlay, and cross-surface Pending Annotations pool
//! (`Transcript` / `Diff` / `FileView` / `Terminal`) docked in the composer tray.

use std::path::PathBuf;

use gpui::{Anchor, FontWeight, MouseButton, anchored, deferred, div, point, prelude::*, px};

use super::context_chips::PromptContextKind;
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnnotationSource {
    Transcript { row_index: Option<usize> },
    Diff { path: String, line: Option<u32> },
    File { path: PathBuf, line: Option<u32> },
    Terminal,
}

impl AnnotationSource {
    pub fn badge_label(&self) -> String {
        match self {
            Self::Transcript { .. } => t!("annot-source-transcript"),
            Self::Diff { path, line } => match line {
                Some(line) => format!("Diff · {path}:{line}"),
                None => format!("Diff · {path}"),
            },
            Self::File { path, line } => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                match line {
                    Some(line) => format!("{name}:{line}"),
                    None => name,
                }
            }
            Self::Terminal => t!("annot-source-terminal"),
        }
    }

    pub fn icon(&self) -> IconName {
        match self {
            Self::Transcript { .. } => IconName::Message,
            Self::Diff { .. } => IconName::Diff,
            Self::File { .. } => IconName::File,
            Self::Terminal => IconName::Terminal,
        }
    }

    pub fn file_icon_path(&self) -> Option<String> {
        match self {
            Self::Diff { path, .. } => Some(path.clone()),
            Self::File { path, .. } => Some(path.to_string_lossy().into_owned()),
            Self::Transcript { .. } | Self::Terminal => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAnnotation {
    pub id: u64,
    pub source: AnnotationSource,
    pub quote: String,
    pub comment: String,
}

pub(super) struct QuickAnnotationDraft {
    pub source: AnnotationSource,
    pub quote: String,
    pub input: Entity<TextInput>,
}

/// Formats pending annotations into a clean structured Markdown block ready for
/// the composer's `PromptContextKind::Annotations` context chip or Sidecar.
pub fn format_annotations_markdown(items: &[PendingAnnotation]) -> String {
    let mut out = String::new();
    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            out.push_str("\n\n");
        }
        out.push_str(&format!("{}. **[{}]**", idx + 1, item.source.badge_label()));
        let trimmed_quote = item.quote.trim();
        if !trimmed_quote.is_empty() {
            out.push('\n');
            for line in trimmed_quote.lines().take(6) {
                out.push_str("> ");
                out.push_str(line);
                out.push('\n');
            }
        }
        let comment = item.comment.trim();
        if !comment.is_empty() {
            out.push_str(comment);
        }
    }
    out
}

fn parse_row_index_from_block_key(key: &str) -> Option<usize> {
    key.split(':').next()?.parse().ok()
}

impl ChatView {
    /// Opens the Quick Annotation modal without requiring a `&mut Window`,
    /// focusing its input on the next render pass (for cross-surface events).
    pub fn queue_quick_annotation(
        &mut self,
        source: AnnotationSource,
        quote: String,
        cx: &mut Context<Self>,
    ) {
        let quote = quote.trim().to_string();
        if quote.is_empty() {
            return;
        }
        let input = cx.new(|cx| {
            TextInput::new(t!("annot-note-placeholder"), cx).with_min_lines(2.)
        });
        self.quick_annotation = Some(QuickAnnotationDraft {
            source,
            quote,
            input,
        });
        self.focus_quick_annotation = true;
        self.selection.update(cx, |sel, cx| sel.clear(cx));
        cx.notify();
    }

    pub(super) fn focus_pending_quick_annotation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if std::mem::take(&mut self.focus_quick_annotation)
            && let Some(draft) = &self.quick_annotation
        {
            let focus = draft.input.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        }
    }

    /// Opens the Quick Annotation modal pre-seeded with `source` and `quote`.
    pub fn open_quick_annotation(
        &mut self,
        source: AnnotationSource,
        quote: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.queue_quick_annotation(source, quote, cx);
        self.focus_pending_quick_annotation(window, cx);
    }

    pub fn add_pending_annotation(
        &mut self,
        source: AnnotationSource,
        quote: String,
        comment: String,
        cx: &mut Context<Self>,
    ) {
        let quote = quote.trim().to_string();
        let comment = comment.trim().to_string();
        if quote.is_empty() && comment.is_empty() {
            return;
        }
        self.next_annotation_id += 1;
        let id = self.next_annotation_id;
        self.pending_annotations.push(PendingAnnotation {
            id,
            source,
            quote,
            comment,
        });
        cx.notify();
    }

    pub fn quote_into_composer(
        &mut self,
        source_label: Option<String>,
        quote: String,
        cx: &mut Context<Self>,
    ) {
        self.append_composer_context(PromptContextKind::Quote, source_label, quote, cx);
    }

    fn commit_quick_annotation_to_pool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.quick_annotation.take() else {
            return;
        };
        let comment = draft.input.read(cx).submit_text();
        self.add_pending_annotation(draft.source, draft.quote, comment, cx);
        window.focus(&self.composer_focus_handle(cx), cx);
        cx.notify();
    }

    fn send_quick_annotation_to_main(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.quick_annotation.take() else {
            return;
        };
        let comment = draft.input.read(cx).submit_text();
        let item = PendingAnnotation {
            id: 0,
            source: draft.source.clone(),
            quote: draft.quote,
            comment,
        };
        let body = format_annotations_markdown(&[item]);
        self.append_composer_context(
            PromptContextKind::Annotations,
            Some(draft.source.badge_label()),
            body,
            cx,
        );
        window.focus(&self.composer_focus_handle(cx), cx);
        cx.notify();
    }

    fn send_quick_annotation_to_sidecar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.quick_annotation.take() else {
            return;
        };
        let comment = draft.input.read(cx).submit_text();
        let item = PendingAnnotation {
            id: 0,
            source: draft.source.clone(),
            quote: draft.quote,
            comment,
        };
        let body = format_annotations_markdown(&[item]);
        cx.emit(ChatEvent::AskSidecar {
            source_label: Some(draft.source.badge_label()),
            body,
        });
        window.focus(&self.composer_focus_handle(cx), cx);
        cx.notify();
    }

    fn insert_annotations_into_composer(&mut self, cx: &mut Context<Self>) {
        if self.pending_annotations.is_empty() {
            return;
        }
        let count = self.pending_annotations.len();
        let body = format_annotations_markdown(&self.pending_annotations);
        self.pending_annotations.clear();
        self.annotations_tray_expanded = false;
        self.append_composer_context(
            PromptContextKind::Annotations,
            Some(t!("annot-pool-chip-label", count = count)),
            body,
            cx,
        );
    }

    fn send_annotations_to_sidecar(&mut self, cx: &mut Context<Self>) {
        if self.pending_annotations.is_empty() {
            return;
        }
        let count = self.pending_annotations.len();
        let body = format_annotations_markdown(&self.pending_annotations);
        self.pending_annotations.clear();
        self.annotations_tray_expanded = false;
        cx.emit(ChatEvent::AskSidecar {
            source_label: Some(t!("annot-pool-chip-label", count = count)),
            body,
        });
        cx.notify();
    }

    fn jump_to_annotation_source(&mut self, source: AnnotationSource, cx: &mut Context<Self>) {
        match source {
            AnnotationSource::Transcript {
                row_index: Some(row_ix),
            } => {
                self.ensure_row_unfolded(row_ix);
                if let Some(disp_ix) = self.display_index_for_row(row_ix) {
                    self.list_state.scroll_to_reveal_item(disp_ix);
                    cx.notify();
                }
            }
            AnnotationSource::Diff { .. } => {
                cx.emit(ChatEvent::ReviewChanges);
            }
            AnnotationSource::File { path, line } => {
                cx.emit(ChatEvent::OpenFile { path, line });
            }
            AnnotationSource::Terminal => {
                cx.emit(ChatEvent::OpenTerminal);
            }
            AnnotationSource::Transcript { row_index: None } => {}
        }
    }

    /// Compact floating capsule anchored directly above completed transcript text selection:
    /// `Annotate` · `Ask Sidecar` · `Quote` · `Copy`.
    pub(super) fn render_selection_floating_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !crate::settings::Settings::get(cx).show_selection_action_pill {
            return None;
        }
        let sel = self.selection.read(cx);
        if sel.is_dragging() || sel.markdown_menu().is_some() || self.quick_annotation.is_some() {
            return None;
        }
        let selected = sel.selected_text()?;
        let trimmed = selected.trim();
        if trimmed.is_empty() {
            return None;
        }
        let anchor_pos = sel.selection_anchor_point()?;
        let row_index = sel
            .selection_block_key()
            .and_then(|k| parse_row_index_from_block_key(k));

        let quote_annot = trimmed.to_string();
        let quote_sidecar = trimmed.to_string();
        let quote_insert = trimmed.to_string();
        let quote_copy = selected.clone();

        let pill = gpuicn::theme::primitives::surface::floating(
            h_flex()
                .id("selection-floating-bar")
                .occlude()
                .p(px(3.))
                .gap(px(2.)),
            cx.ui_theme(),
        )
            // Preserve active selection while clicking any button on the bar.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .child(
                Button::new("sel-bar-annotate", t!("annot-action-annotate"))
                    .icon(IconName::Pencil)
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_quick_annotation(
                            AnnotationSource::Transcript { row_index },
                            quote_annot.clone(),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("sel-bar-sidecar", t!("annot-action-sidecar"))
                    .icon(IconName::Sparkle)
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selection.update(cx, |sel, cx| sel.clear(cx));
                        cx.emit(ChatEvent::AskSidecar {
                            source_label: Some(t!("annot-source-transcript")),
                            body: quote_sidecar.clone(),
                        });
                    })),
            )
            .child(
                Button::new("sel-bar-quote", t!("annot-action-quote"))
                    .icon(IconName::Message)
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.selection.update(cx, |sel, cx| sel.clear(cx));
                        this.quote_into_composer(
                            Some(t!("annot-source-transcript")),
                            quote_insert.clone(),
                            cx,
                        );
                        window.focus(&this.composer_focus_handle(cx), cx);
                    })),
            )
            .child(
                Button::new("sel-bar-copy", t!("ctx-copy"))
                    .icon(IconName::Copy)
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        crate::platform::write_clipboard(cx, quote_copy.clone());
                        this.selection.update(cx, |sel, cx| sel.clear(cx));
                    })),
            );

        let bar_pos = point(anchor_pos.x, (anchor_pos.y - px(10.)).max(px(40.)));
        Some(
            deferred(
                anchored()
                    .position(bar_pos)
                    .anchor(Anchor::BottomLeft)
                    .snap_to_window_with_margin(px(12.))
                    .child(pill),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// Quick Annotation modal triggered from any surface (`Transcript` / `Diff` / `FileView` / `Terminal`),
    /// backed by `gpuicn::dialog::dialog_with`.
    pub(super) fn render_quick_annotation_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use gpuicn::badge::{Badge, BadgeVariant};
        use gpuicn::dialog::{
            dialog_close, dialog_footer, dialog_header, dialog_popup, dialog_title, dialog_with,
        };
        use gpuicn::{Button as UiButton, ButtonSize as UiButtonSize, ButtonVariant};

        let draft_data = self.quick_annotation.as_ref().map(|d| {
            (
                d.source.clone(),
                d.quote.clone(),
                d.input.clone(),
            )
        });
        let colors = cx.theme().colors.clone();
        let font = crate::settings::Settings::get(cx).buffer_font_family.clone();
        let view = cx.entity().downgrade();
        let submit_view = view.clone();
        let cancel_view = view.clone();
        let sidecar_view = view.clone();
        let main_view = view.clone();
        let pool_view = view.clone();

        dialog_with(
            "quick-annotation-dialog",
            &self.annotation_dialog_handle,
            move |_, cx| {
                let Some((source, quote, input)) = draft_data else {
                    return div().into_any_element();
                };
                dialog_popup("quick-annotation-popup", t!("annot-modal-title"), cx)
                    .max_w(px(500.))
                    .on_action(move |_: &Submit, window, cx| {
                        let _ = submit_view.update(cx, |this, cx| {
                            this.commit_quick_annotation_to_pool(window, cx);
                        });
                    })
                    .child(dialog_close("annot-close", cx))
                    .child(
                        dialog_header(cx).child(
                            h_flex()
                                .w_full()
                                .gap(px(8.))
                                .child(match source.file_icon_path() {
                                    Some(path) => FileTypeIcon::from_path(&path)
                                        .size(IconSize::Small)
                                        .into_any_element(),
                                    None => Icon::new(source.icon())
                                        .size(IconSize::Small)
                                        .color(Color::Accent)
                                        .into_any_element(),
                                })
                                .child(
                                    dialog_title("annot-modal-title", cx)
                                        .child(t!("annot-modal-title")),
                                )
                                .child(
                                    Badge::new(source.badge_label())
                                        .variant(BadgeVariant::Secondary),
                                ),
                        ),
                    )
                    .child(
                        div()
                            .id("annot-quote-preview")
                            .w_full()
                            .max_h(ui_px(120., cx))
                            .overflow_y_scroll()
                            .px(px(10.))
                            .py(px(6.))
                            .rounded(cx.ui_theme().radius.md)
                            .bg(colors.code_block_background)
                            .border_1()
                            .border_color(colors.border_variant)
                            .font_family(font)
                            .text_size(ui_px(11.5, cx))
                            .text_color(colors.text_muted)
                            .child(truncate_chars(&quote, 600)),
                    )
                    .child(
                        div()
                            .w_full()
                            .rounded(cx.ui_theme().radius.md)
                            .border_1()
                            .border_color(colors.border)
                            .bg(colors.panel_background)
                            .child(input),
                    )
                    .child(
                        dialog_footer(cx)
                            .child(
                                UiButton::new("annot-cancel")
                                    .variant(ButtonVariant::Ghost)
                                    .size(UiButtonSize::Sm)
                                    .label(t!("user-edit-cancel"))
                                    .on_click(move |_, window, cx| {
                                        let _ = cancel_view.update(cx, |this, cx| {
                                            this.quick_annotation = None;
                                            window.focus(&this.composer_focus_handle(cx), cx);
                                            cx.notify();
                                        });
                                    }),
                            )
                            .child(div().flex_1())
                            .child(
                                UiButton::new("annot-sidecar")
                                    .variant(ButtonVariant::Outline)
                                    .size(UiButtonSize::Sm)
                                    .label(t!("annot-action-sidecar"))
                                    .on_click(move |_, window, cx| {
                                        let _ = sidecar_view.update(cx, |this, cx| {
                                            this.send_quick_annotation_to_sidecar(window, cx);
                                        });
                                    }),
                            )
                            .child(
                                UiButton::new("annot-main")
                                    .variant(ButtonVariant::Secondary)
                                    .size(UiButtonSize::Sm)
                                    .label(t!("annot-send-main"))
                                    .on_click(move |_, window, cx| {
                                        let _ = main_view.update(cx, |this, cx| {
                                            this.send_quick_annotation_to_main(window, cx);
                                        });
                                    }),
                            )
                            .child(
                                UiButton::new("annot-add-pool")
                                    .variant(ButtonVariant::Default)
                                    .size(UiButtonSize::Sm)
                                    .label(t!("annot-add-to-pool"))
                                    .on_click(move |_, window, cx| {
                                        let _ = pool_view.update(cx, |this, cx| {
                                            this.commit_quick_annotation_to_pool(window, cx);
                                        });
                                    }),
                            ),
                    )
                    .into_any_element()
            },
            window,
            cx,
        )
        .on_open_change(move |open, _, window, cx| {
            if !open {
                let _ = view.update(cx, |this, cx| {
                    this.quick_annotation = None;
                    window.focus(&this.composer_focus_handle(cx), cx);
                    cx.notify();
                });
            }
        })
        .into_any_element()
    }

    /// Pending Annotations section mounted inside `tray.rs` unified composer tray.
    pub(super) fn render_pending_annotations_tray(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.pending_annotations.is_empty() {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let count = self.pending_annotations.len();
        let expanded = self.annotations_tray_expanded;

        let items: Vec<AnyElement> = if expanded {
            self.pending_annotations
                .iter()
                .map(|item| {
                    let id = item.id;
                    let jump_source = item.source.clone();
                    let summary = if item.comment.is_empty() {
                        sessions::one_line(&item.quote, 90)
                    } else {
                        sessions::one_line(&item.comment, 90)
                    };
                    h_flex()
                        .id(("pending-annot", id))
                        .w_full()
                        .px(px(8.))
                        .py(px(4.))
                        .gap(px(6.))
                        .rounded(px(5.))
                        .bg(colors.elevated_surface_background)
                        .border_1()
                        .border_color(colors.border_variant)
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.element_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.jump_to_annotation_source(jump_source.clone(), cx);
                        }))
                        .child(match item.source.file_icon_path() {
                            Some(path) => FileTypeIcon::from_path(&path)
                                .size(IconSize::XSmall)
                                .into_any_element(),
                            None => Icon::new(item.source.icon())
                                .size(IconSize::XSmall)
                                .color(Color::Accent)
                                .into_any_element(),
                        })
                        .child(
                            Label::new(item.source.badge_label())
                                .size(LabelSize::XSmall)
                                .weight(FontWeight::MEDIUM)
                                .color(Color::Accent),
                        )
                        .child(
                            div().flex_1().min_w(px(0.)).child(
                                Label::new(summary)
                                    .size(LabelSize::XSmall)
                                    .color(Color::Default)
                                    .truncate(),
                            ),
                        )
                        .child(
                            IconButton::new(("pending-annot-del", id), IconName::Close)
                                .size(ButtonSize::Compact)
                                .icon_size(IconSize::XSmall)
                                .tooltip(Tooltip::text(t!("ctx-remove")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.pending_annotations.retain(|a| a.id != id);
                                    cx.notify();
                                })),
                        )
                        .into_any_element()
                })
                .collect()
        } else {
            Vec::new()
        };

        Some(
            v_flex()
                .id("pending-annotations-tray")
                .w_full()
                .px(px(12.))
                .py(px(6.))
                .gap(px(6.))
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(6.))
                        .child(
                            h_flex()
                                .id("pending-annotations-toggle")
                                .gap(px(5.))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.annotations_tray_expanded = !this.annotations_tray_expanded;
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
                                    Icon::new(IconName::Pencil)
                                        .size(IconSize::XSmall)
                                        .color(Color::Accent),
                                )
                                .child(
                                    Label::new(t!("annot-tray-header", count = count))
                                        .size(LabelSize::XSmall)
                                        .weight(FontWeight::SEMIBOLD),
                                ),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("annot-tray-clear", t!("changes-clear-comments"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pending_annotations.clear();
                                    this.annotations_tray_expanded = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("annot-tray-sidecar", t!("annot-action-sidecar"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Outlined)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.send_annotations_to_sidecar(cx);
                                })),
                        )
                        .child(
                            Button::new("annot-tray-insert", t!("annot-tray-insert"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Tinted(TintColor::Accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.insert_annotations_into_composer(cx);
                                })),
                        ),
                )
                .when(expanded && !items.is_empty(), |this| {
                    this.child(
                        div()
                            .id("pending-annotations-list")
                            .w_full()
                            .max_h(ui_px(136., cx))
                            .overflow_y_scroll()
                            .child(v_flex().w_full().gap(px(4.)).children(items)),
                    )
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_cross_surface_annotations_cleanly() {
        let items = vec![
            PendingAnnotation {
                id: 1,
                source: AnnotationSource::File {
                    path: PathBuf::from("src/chat.rs"),
                    line: Some(42),
                },
                quote: "let x = 1;".into(),
                comment: "Should this be cached?".into(),
            },
            PendingAnnotation {
                id: 2,
                source: AnnotationSource::Terminal,
                quote: "error[E0382]: use of moved value".into(),
                comment: "Fix borrow here".into(),
            },
        ];
        let md = format_annotations_markdown(&items);
        assert!(md.contains("1. **[chat.rs:42]**"));
        assert!(md.contains("> let x = 1;"));
        assert!(md.contains("Should this be cached?"));
        assert!(md.contains("2. **[Terminal]**"));
        assert!(md.contains("Fix borrow here"));
    }
}
