//! Compact theme quick-switcher popover mounted in `HubView`'s sidebar footer.

use gpui::{AnyElement, App, ElementId, FontWeight, MouseButton, div, prelude::*, px, rgba};
use serde_json::json;

use crate::app_bridge::{AppBridge, SettingsTab};
use crate::settings::{self, BuiltinTheme, Settings, ThemeMode};
use crate::ui::prelude::*;
use crate::ui::theme as ui_theme;

fn rgb_color(hex: u32) -> gpui::Hsla {
    rgba((hex << 8) | 0xff).into()
}

/// Renders the compact theme switcher popover card.
pub fn render_sidebar_theme_popover(
    on_close: impl Fn(&mut App) + Clone + 'static,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let settings = Settings::get(cx);
    let current = BuiltinTheme::from_setting(&settings.theme);
    let is_dark = cx.theme().is_dark();

    let mode_row = h_flex().w_full().gap(px(4.)).children(
        ThemeMode::OPTIONS.into_iter().map(|mode| {
            let active = current.mode == mode;
            let preset = current.preset;
            Button::new(
                ElementId::Name(format!("popover-mode-{mode:?}").into()),
                mode.label(),
            )
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(move |_, _, cx| {
                settings::set(cx, "theme", json!(BuiltinTheme { preset, mode }.setting()));
            })
        }),
    );

    let preset_items = ui_theme::preset_metas().iter().map(|meta| {
        let active = current.preset == meta.id;
        let id = meta.id;
        let mode = current.mode;
        let swatches = if is_dark { meta.dark } else { meta.light };
        h_flex()
            .id(ElementId::Name(format!("popover-preset-{id}").into()))
            .w(px(124.))
            .h(ui_px(28., cx))
            .px(px(7.))
            .gap(px(6.))
            .rounded(px(6.))
            .border_1()
            .border_color(if active {
                colors.text_accent
            } else {
                colors.border_variant
            })
            .bg(if active {
                colors.info_background.opacity(0.45)
            } else {
                colors.editor_background
            })
            .cursor_pointer()
            .hover(|style| style.bg(colors.ghost_element_hover))
            .on_click(move |_, _, cx| {
                settings::set(cx, "theme", json!(BuiltinTheme { preset: id, mode }.setting()));
            })
            .child(
                h_flex()
                    .gap(px(2.))
                    .child(
                        div()
                            .size(ui_px(8., cx))
                            .rounded(px(99.))
                            .bg(rgb_color(swatches.background))
                            .border_1()
                            .border_color(colors.border),
                    )
                    .child(
                        div()
                            .size(ui_px(8., cx))
                            .rounded(px(99.))
                            .bg(rgb_color(swatches.accent)),
                    ),
            )
            .child(
                div().flex_1().min_w(px(0.)).child(
                    Label::new(meta.label)
                        .size(LabelSize::XSmall)
                        .weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .truncate(),
                ),
            )
    });

    let close_for_more = on_close.clone();
    let card = v_flex()
        .id("sidebar-theme-popover")
        .w(px(278.))
        .p(px(10.))
        .gap(px(8.))
        .rounded(px(10.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.elevated_surface_background)
        .shadow_lg()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(move |_, _, cx| on_close(cx))
        .child(
            Label::new(t!("settings-search-theme"))
                .size(LabelSize::XSmall)
                .weight(FontWeight::SEMIBOLD)
                .color(Color::Muted),
        )
        .child(mode_row)
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .children(preset_items),
        )
        .child(
            div()
                .w_full()
                .pt(px(6.))
                .border_t_1()
                .border_color(colors.border_variant)
                .child(
                    Button::new("popover-open-appearance", t!("settings-more-appearance"))
                        .icon(IconName::Settings)
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Subtle)
                        .on_click(move |_, _, cx| {
                            close_for_more(cx);
                            AppBridge::open_settings(Some(SettingsTab::Appearance), None, cx);
                        }),
                ),
        );

    card.into_any_element()
}
