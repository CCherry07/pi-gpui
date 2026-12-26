//! Composer container, Double-Bezel visual chrome, empty-state Landing Hero,
//! and Jump-to-Latest floating scroll button.

use gpui::{MouseButton, div, point, prelude::*, px};

use super::*;

/// Distance from the bottom of the transcript before the Jump-to-Latest pill
/// appears, flush with real message content crossing the composer's top edge.
const JUMP_TO_LATEST_THRESHOLD_PX: f32 = 24.;

impl ChatView {
    /// True when the chat is empty and ready for its opening prompt:
    /// displays the centered Landing Hero + Context Strip + Composer together.
    pub(super) fn is_empty_landing(&self) -> bool {
        self.role == ChatRole::Main
            && self.rows.is_empty()
            && !self.loading_history
            && !self.promoting_worktree
            && matches!(self.connection, Connection::Ready(_))
    }

    /// Distance in pixels from the bottom of the virtualized transcript list.
    pub(super) fn distance_from_bottom(&self) -> Pixels {
        let overflow = self.list_state.max_offset_for_scrollbar().y;
        let top = -self.list_state.scroll_px_offset_for_scrollbar().y;
        (overflow - top).max(px(0.))
    }

    pub(super) fn jump_to_latest(&mut self, cx: &mut Context<Self>) {
        if self.display_items.is_empty() {
            return;
        }
        let overflow = self.list_state.max_offset_for_scrollbar().y;
        self.list_state
            .set_offset_from_scrollbar(point(px(0.), overflow));
        let last = self.display_items.len() - 1;
        self.list_state.scroll_to_reveal_item(last);
        cx.notify();
    }

    /// Centered opening question shown directly above the composer in an empty chat.
    pub(super) fn render_landing_hero(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let project = self.project_display_name();
        v_flex()
            .items_center()
            .gap(px(6.))
            .pb(px(14.))
            .px(px(24.))
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(ui_px(21., cx))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.text)
                            .child(t!("chat-landing-headline", project = project)),
                    ),
            )
            .into_any_element()
    }

    /// Floating circular `↓` button hovering above the composer when scrolled up,
    /// animated smoothly via `gpuicn::theme::presence`.
    pub(super) fn render_jump_to_latest(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let show = !self.display_items.is_empty()
            && self.distance_from_bottom() > px(JUMP_TO_LATEST_THRESHOLD_PX);
        let sample = gpuicn::theme::presence("jump-to-latest-presence", show, window, cx);
        if !sample.should_render() {
            return None;
        }
        let progress = sample.progress;
        let colors = cx.theme().colors.clone();
        Some(
            div()
                .absolute()
                .bottom(px(6. - 6. * (1. - progress)))
                .left_0()
                .right_0()
                .opacity(progress)
                .flex()
                .justify_center()
                .child(
                    h_flex()
                        .id("jump-to-latest")
                        .justify_center()
                        .size(ui_px(30., cx))
                        .rounded(px(999.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.elevated_surface_background)
                        .shadow_md()
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.element_hover))
                        .active(|style| style.bg(colors.element_active))
                        .on_mouse_down(MouseButton::Left, |_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .tooltip(Tooltip::text(t!("chat-jump-to-latest")))
                        .on_click(cx.listener(|this, _, _, cx| this.jump_to_latest(cx)))
                        .child(
                            Icon::new(IconName::ArrowDown)
                                .size(IconSize::Small)
                                .color(Color::Default),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Renders the frosted-matte composer card with its unified tucked tray
    /// directly above it (used both centered in Landing mode and pinned at the
    /// bottom during an active conversation so focus & draft never reset).
    pub(super) fn render_composer(&self, _window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let ready = matches!(self.connection, Connection::Ready(_)) && !self.promoting_worktree;
        let composer_focus = self.composer.read(cx).focus_handle(cx);
        let slash_matches = self.slash_matches(cx);
        let slash_menu =
            (!slash_matches.is_empty()).then(|| self.render_slash_menu(&slash_matches, cx));
        let mention_menu = if slash_menu.is_none() {
            let mention_matches = self.mention_matches(cx);
            let loading = self.mention_loading_visible(cx);
            (!mention_matches.is_empty() || loading)
                .then(|| self.render_mention_menu(&mention_matches, loading, cx))
        } else {
            None
        };
        let github_ref_menu = if slash_menu.is_none() && mention_menu.is_none() {
            let gh_matches = self.github_ref_matches(cx);
            let loading = self.github_ref_loading_visible(cx);
            (!gh_matches.is_empty() || loading)
                .then(|| self.render_github_ref_menu(&gh_matches, loading, cx))
        } else {
            None
        };
        let menu_open = slash_menu.is_some() || mention_menu.is_some() || github_ref_menu.is_some();
        let history_active = !menu_open && self.history_passthrough(cx);
        self.composer.update(cx, |composer, _| {
            composer.set_edge_passthrough(history_active)
        });
        let has_text =
            !self.composer.read(cx).text().trim().is_empty() || !self.composer_contexts.is_empty();

        // Only occupy vertical space when an active runtime status exists.
        let activity_line = self.activity().map(|activity| {
            h_flex()
                .w_full()
                .h(ui_px(22., cx))
                .px(px(12.))
                .gap(px(6.))
                .child(Spinner::new().size(IconSize::XSmall).color(Color::Accent))
                .child(LoadingLabel::new(activity).size(LabelSize::Small))
                .when(self.running, |this| {
                    this.child(div().flex_1()).child(
                        h_flex()
                            .gap(px(4.))
                            .child(
                                Label::new(t!("chat-to-stop"))
                                    .size(LabelSize::XSmall)
                                    .color(Color::Placeholder),
                            )
                            .child(KeyHint::new("Esc")),
                    )
                })
        });

        let plugin_buttons: Vec<AnyElement> = {
            let registry = self.plugins.read(cx);
            registry
                .composer_commands()
                .map(|command| {
                    let active = registry.is_command_active(&command.id);
                    let tooltip = Tooltip::with_optional_keys(
                        command.title.clone(),
                        command
                            .keybinding
                            .as_deref()
                            .map(|keys| plugins::display_keys(keys).into()),
                    );
                    let command_id = command.id.clone();
                    IconButton::new(
                        ElementId::Name(format!("plugin-command:{}", command.id).into()),
                        command.icon,
                    )
                    .size(ButtonSize::Medium)
                    .when(active, |this| {
                        this.style(ButtonStyle::Tinted(TintColor::Error))
                    })
                    .tooltip(tooltip)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.run_plugin_command(&command_id, cx)),
                    )
                    .into_any_element()
                })
                .collect()
        };

        let actions = self.render_composer_primary_actions(plugin_buttons, has_text, ready, cx);
        let context_strip = self.render_context_strip(cx);
        let unified_tray = self.render_unified_tray(context_strip, cx);

        let context_chips_bar = self.render_context_chips_bar(cx);

        let is_sidecar = self.role != ChatRole::Main;
        let is_dark = cx.theme().is_dark();

        // Clean frosted-matte composer frame: crisp inner card cradled inside a
        // soft, borderless translucent frosted rim with no focus/active chrome.
        let inner_card = v_flex()
            .w_full()
            .rounded(px(16.))
            .border_1()
            .border_color(colors.border_variant)
            .bg(colors.elevated_surface_background)
            .when(context_chips_bar.is_none(), |this| this.pt(px(2.)))
            .when(!ready, |this| this.opacity(0.65))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&composer_focus, cx);
                cx.stop_propagation();
            })
            .children(context_chips_bar)
            .child(self.composer.clone())
            .child(
                h_flex()
                    .gap(px(if is_sidecar { 4. } else { 8. }))
                    .px(px(if is_sidecar { 8. } else { 10. }))
                    .pb(px(7.))
                    .pt(px(0.))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(if is_sidecar { 3. } else { 4. }))
                            .child(
                                IconButton::new("composer-attach", IconName::Plus)
                                    .size(ButtonSize::Compact)
                                    .icon_size(IconSize::Small)
                                    .disabled(!ready)
                                    .tooltip(Tooltip::text(t!("composer-attach-tooltip")))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.choose_attachments(window, cx)
                                    })),
                            )
                            .child(self.render_model_chip(cx))
                            .when(!is_sidecar, |this| {
                                this.children(self.render_permission_chip(cx))
                            })
                            .children(self.render_usage_ring(cx))
                            .when(!is_sidecar, |this| {
                                this.child(
                                    IconButton::new("compact", IconName::Compact)
                                        .icon_size(IconSize::Small)
                                        .disabled(!self.can_compact())
                                        .loading(self.compacting)
                                        .tooltip(Tooltip::with_keys(
                                            t!("chat-compact-context"),
                                            "⌘⇧C",
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.compact(&Compact, window, cx)
                                        })),
                                )
                            }),
                    )
                    .child(actions),
            );

        let outer_cradle = div()
            .relative()
            .w_full()
            .p(px(4.))
            .rounded(px(20.))
            .bg(if is_dark {
                colors.text.opacity(0.06)
            } else {
                colors.text.opacity(0.042)
            })
            .when(menu_open, |this| this.key_context(SLASH_CONTEXT))
            .when(history_active, |this| this.key_context(HISTORY_CONTEXT))
            // Files dropped from Finder become chips, like pasted ones.
            .on_drop(cx.listener(
                |this, paths: &gpui::ExternalPaths, window, cx| {
                    let paths = paths.paths().to_vec();
                    this.composer.update(cx, |composer, cx| {
                        composer.attach_paths(&paths, cx)
                    });
                    window.focus(&this.composer.read(cx).focus_handle(cx), cx);
                },
            ))
            .drag_over::<gpui::ExternalPaths>({
                let accent = colors.text_accent;
                move |style, _, _, _| style.bg(accent.opacity(0.08))
            })
            .children(slash_menu)
            .children(mention_menu)
            .children(github_ref_menu)
            .child(inner_card);

        let landing = self.is_empty_landing();
        div()
            .flex_none()
            .w_full()
            .flex()
            .justify_center()
            .px(self.effective_row_gutter(crate::settings::Settings::get(cx)))
            .pt(px(0.))
            .pb(px(if landing {
                0.
            } else if is_sidecar {
                10.
            } else {
                14.
            }))
            .child(
                v_flex()
                    .w_full()
                    .when_some(
                        crate::settings::Settings::get(cx).content_max_width,
                        |this, width| this.max_w(px(width)),
                    )
                    .gap(px(6.))
                    .children(activity_line)
                    .children(self.render_queue(cx))
                    .children(unified_tray)
                    .child(outer_cradle),
            )
            .into_any_element()
    }
}
