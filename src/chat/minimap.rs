//! Left-edge `TurnMinimap` navigation rail and fullscreen image Lightbox overlay.

use gpui::{FontWeight, div, prelude::*, px};

use super::context_chips;
use super::*;

/// Minimum half-gutter width required on the left of the transcript column
/// before the dot rail becomes visible (matches Pie's `>= 34px` threshold).
const MINIMAP_MIN_GUTTER_PX: f32 = 34.;
/// Maximum number of dots shown in a sliding window for very long conversations.
const MINIMAP_MAX_DOTS: usize = 28;

#[derive(Clone, Debug)]
struct MinimapTurn {
    turn_number: usize,
    row_index: usize,
    display_index: usize,
    headline: String,
    reply_preview: Option<String>,
    at: Option<i64>,
    is_running: bool,
}

impl ChatView {
    fn collect_minimap_turns(&self) -> Vec<MinimapTurn> {
        let mut turns = Vec::new();
        let mut turn_number = 0usize;
        for (row_index, row) in self.rows.iter().enumerate() {
            let Row::User { text, at, .. } = row else {
                continue;
            };
            turn_number += 1;
            let parsed = context_chips::parse_contexts(text);
            let typed = sessions::typed_text(&parsed.user_text);
            let headline = sessions::one_line(&attachments::display_text(&typed), 120);
            let headline = if headline.is_empty() && !parsed.contexts.is_empty() {
                parsed.contexts[0].heading()
            } else {
                headline
            };

            // Find the final assistant reply belonging to this turn.
            let mut reply_preview = None;
            let mut is_running = false;
            for later in &self.rows[row_index + 1..] {
                match later {
                    Row::User { .. } => break,
                    Row::Assistant {
                        text, streaming, ..
                    } => {
                        if *streaming {
                            is_running = true;
                        }
                        if !text.trim().is_empty() {
                            reply_preview = Some(sessions::one_line(text, 120));
                        }
                    }
                    Row::Tool {
                        status: ToolStatus::Running,
                        ..
                    } => {
                        is_running = true;
                    }
                    _ => {}
                }
            }

            let display_index = self.display_index_for_row(row_index).unwrap_or(0);
            turns.push(MinimapTurn {
                turn_number,
                row_index,
                display_index,
                headline,
                reply_preview,
                at: *at,
                is_running,
            });
        }
        turns
    }

    /// Left-edge turn dot rail, rendered only when there are at least 2 user
    /// turns and the viewport leaves at least 34px of left margin beside the
    /// centered transcript column.
    pub(super) fn render_turn_minimap(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let turns = self.collect_minimap_turns();
        if turns.len() < 2 {
            return None;
        }
        let max_width = crate::settings::Settings::get(cx).content_max_width?;
        let pane_width = self.transcript_pane_width.get();
        let effective_width = if pane_width > 1. {
            pane_width
        } else {
            f32::from(window.viewport_size().width)
        };
        let half_gutter = (effective_width - max_width) / 2.;
        if half_gutter < MINIMAP_MIN_GUTTER_PX {
            return None;
        }

        let colors = cx.theme().colors.clone();
        let top_display_ix = self.list_state.logical_scroll_top().item_ix;
        let active_turn_pos = turns
            .iter()
            .rposition(|t| t.display_index <= top_display_ix)
            .unwrap_or(0);

        let total = turns.len();
        let window_start = if total <= MINIMAP_MAX_DOTS {
            0
        } else {
            let half = MINIMAP_MAX_DOTS / 2;
            active_turn_pos
                .saturating_sub(half)
                .min(total - MINIMAP_MAX_DOTS)
        };
        let window_end = (window_start + MINIMAP_MAX_DOTS).min(total);
        let visible_turns = &turns[window_start..window_end];

        let hovered_turn = self
            .hovered_minimap_turn
            .and_then(|row_ix| turns.iter().find(|t| t.row_index == row_ix));

        let dots = visible_turns.iter().enumerate().map(|(offset, turn)| {
            let pos = window_start + offset;
            let is_active = pos == active_turn_pos;
            let is_hovered = self.hovered_minimap_turn == Some(turn.row_index);
            let row_ix = turn.row_index;
            let disp_ix = turn.display_index;
            let dot_w = if is_active || is_hovered { 14. } else { 8. };
            let dot_h = if is_active || is_hovered { 4. } else { 3. };
            let dot_color = if turn.is_running {
                colors.text_accent
            } else if is_active || is_hovered {
                colors.text
            } else {
                colors.border
            };

            h_flex()
                .id(("minimap-dot", row_ix))
                .h(ui_px(12., cx))
                .w(px(22.))
                .items_center()
                .justify_start()
                .cursor_pointer()
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.hovered_minimap_turn = Some(row_ix);
                    } else if this.hovered_minimap_turn == Some(row_ix) {
                        this.hovered_minimap_turn = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.list_state.scroll_to_reveal_item(disp_ix);
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(dot_w))
                        .h(ui_px(dot_h, cx))
                        .rounded(px(999.))
                        .bg(dot_color),
                )
        });

        let preview_card = hovered_turn.map(|turn| {
            v_flex()
                .w(px(260.))
                .p(px(10.))
                .gap(px(4.))
                .rounded(px(8.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.elevated_surface_background)
                .shadow_lg()
                .child(
                    h_flex()
                        .gap(px(6.))
                        .child(
                            Label::new(format!("{} / {total}", turn.turn_number))
                                .size(LabelSize::XSmall)
                                .weight(FontWeight::SEMIBOLD)
                                .color(Color::Accent),
                        )
                        .when_some(turn.at, |this, at| {
                            this.child(
                                Label::new(format_time(at, false))
                                    .size(LabelSize::XSmall)
                                    .color(Color::Placeholder),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(ui_px(12., cx))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text)
                        .child(truncate_chars(&turn.headline, 96)),
                )
                .when_some(turn.reply_preview.clone(), |this, reply| {
                    this.child(
                        div()
                            .text_size(ui_px(11., cx))
                            .text_color(colors.text_muted)
                            .child(truncate_chars(&reply, 96)),
                    )
                })
        });

        Some(
            h_flex()
                .id("turn-minimap")
                .absolute()
                .left(px(10.))
                .top_0()
                .bottom_0()
                .items_center()
                .gap(px(8.))
                .child(v_flex().gap(px(2.)).py(px(8.)).children(dots))
                .children(preview_card)
                .into_any_element(),
        )
    }

    /// Opens `picture` inside `gpuicn`'s full-window interactive Lightbox
    /// (wheel zoom up to 8x, drag pan, keyboard zoom & Esc dismissal).
    pub(super) fn open_lightbox(
        &mut self,
        picture: Picture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name: SharedString = match &picture {
            Picture::File(path) => path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| t!("lightbox-image"))
                .into(),
            Picture::Data(_) => t!("lightbox-image").into(),
        };
        let image = gpuicn::lightbox::LightboxImage::new(picture.source(), name);
        let state = cx.new(|_| gpuicn::lightbox::LightboxState::new([image]));
        self.lightbox_image = Some(picture);
        self.lightbox_state = Some(state);
        self.lightbox_handle.open(window, cx);
        cx.notify();
    }

    pub(super) fn close_lightbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.lightbox_handle.close(window, cx);
        self.lightbox_image = None;
        self.lightbox_state = None;
        cx.notify();
    }

    /// Fullscreen interactive `gpuicn` Lightbox for inspecting any transcript or tool image.
    pub(super) fn render_lightbox(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.lightbox_state.as_ref()?;
        let external_path = match self.lightbox_image.as_ref() {
            Some(Picture::File(path)) => Some(path.clone()),
            _ => None,
        };
        let mut actions: Vec<AnyElement> = Vec::new();
        if let Some(path) = external_path {
            actions.push(
                gpuicn::Button::new("lightbox-open-ext")
                    .variant(gpuicn::ButtonVariant::Ghost)
                    .size(gpuicn::ButtonSize::Sm)
                    .label(t!("lightbox-open-external"))
                    .on_click(move |_, _, cx| cx.open_with_system(&path))
                    .into_any_element(),
            );
        }
        let view = cx.entity().downgrade();
        Some(
            gpuicn::lightbox::lightbox(
                "chat-image-lightbox",
                &self.lightbox_handle,
                state,
                actions,
                window,
                cx,
            )
            .on_open_change(move |open, _, _, cx| {
                if !open {
                    let _ = view.update(cx, |this, cx| {
                        this.lightbox_image = None;
                        this.lightbox_state = None;
                        cx.notify();
                    });
                }
            })
            .into_any_element(),
        )
    }
}
