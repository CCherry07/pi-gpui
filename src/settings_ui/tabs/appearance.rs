//! Appearance tab: 11 dual-track theme presets gallery, typography/scale,
//! scrollbars, thinking display, transcript density, turn metadata, and reduced motion.

use gpui::{AnyElement, Context, ElementId, FontWeight, Window, div, prelude::*, px, rgba};
use serde_json::json;

use super::super::SettingsWindow;
use super::super::components::{SettingsLayoutTier, settings_row, settings_section};
use crate::settings::{
    self, BuiltinTheme, EDITOR_TAB_WIDTH_CHOICES, ScrollbarShow, Settings, ThemeMode,
    ThinkingDisplayMode, TranscriptDensity,
};
use crate::ui::prelude::*;
use crate::ui::theme::{self as ui_theme, ThemePresetMeta, ThemePreviewSwatches};

const MONO_FONT_CHOICES: &[&str] = &[
    "SF Mono",
    "JetBrains Mono NL",
    "Menlo",
    "Fira Code",
    "Cascadia Code",
];

fn rgb_color(hex: u32) -> gpui::Hsla {
    rgba((hex << 8) | 0xff).into()
}

/// Renders one half (Light or Dark track) of a theme preset thumbnail.
fn swatch_half(s: ThemePreviewSwatches, cx: &gpui::App) -> AnyElement {
    h_flex()
        .flex_1()
        .h_full()
        .bg(rgb_color(s.background))
        .overflow_hidden()
        .child(
            div()
                .w(px(14.))
                .h_full()
                .bg(rgb_color(s.surface))
                .p(px(3.))
                .child(
                    div()
                        .w(px(6.))
                        .h(ui_px(4., cx))
                        .rounded(px(2.))
                        .bg(rgb_color(s.accent)),
                ),
        )
        .child(
            v_flex()
                .flex_1()
                .h_full()
                .p(px(5.))
                .gap(px(4.))
                .justify_center()
                .child(
                    div()
                        .w(px(26.))
                        .h(ui_px(5., cx))
                        .rounded(px(3.))
                        .bg(rgb_color(s.user_bubble)),
                )
                .child(
                    h_flex()
                        .gap(px(3.))
                        .child(
                            div()
                                .w(px(12.))
                                .h(ui_px(3., cx))
                                .rounded(px(2.))
                                .bg(rgb_color(s.keyword)),
                        )
                        .child(
                            div()
                                .w(px(16.))
                                .h(ui_px(3., cx))
                                .rounded(px(2.))
                                .bg(rgb_color(s.string)),
                        ),
                )
                .child(
                    div()
                        .w(px(22.))
                        .h(ui_px(3., cx))
                        .rounded(px(2.))
                        .bg(rgb_color(s.foreground).opacity(0.65)),
                ),
        )
        .into_any_element()
}

fn render_preset_card(
    meta: &'static ThemePresetMeta,
    active: bool,
    mode: ThemeMode,
    cx: &gpui::App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let id = meta.id;
    let preview = match mode {
        ThemeMode::Light => h_flex()
            .w_full()
            .h(ui_px(46., cx))
            .rounded(px(6.))
            .border_1()
            .border_color(colors.border_variant)
            .overflow_hidden()
            .child(swatch_half(meta.light, cx)),
        ThemeMode::Dark => h_flex()
            .w_full()
            .h(ui_px(46., cx))
            .rounded(px(6.))
            .border_1()
            .border_color(colors.border_variant)
            .overflow_hidden()
            .child(swatch_half(meta.dark, cx)),
        ThemeMode::System => h_flex()
            .w_full()
            .h(ui_px(46., cx))
            .rounded(px(6.))
            .border_1()
            .border_color(colors.border_variant)
            .overflow_hidden()
            .child(swatch_half(meta.light, cx))
            .child(swatch_half(meta.dark, cx)),
    };

    v_flex()
        .id(ElementId::Name(format!("appearance-preset-{id}").into()))
        .w(px(176.))
        .p(px(8.))
        .gap(px(6.))
        .rounded(px(8.))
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
            let next = BuiltinTheme { preset: id, mode }.setting();
            settings::set_many(
                cx,
                &[
                    ("active_custom_theme", serde_json::Value::Null),
                    ("theme", json!(next)),
                ],
            );
        })
        .child(preview)
        .child(
            h_flex()
                .gap(px(4.))
                .items_center()
                .child(
                    Label::new(meta.label)
                        .size(LabelSize::Small)
                        .weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        }),
                )
                .when(active, |this| {
                    this.child(div().flex_1()).child(
                        Icon::new(IconName::Check)
                            .size(IconSize::XSmall)
                            .color(Color::Accent),
                    )
                }),
        )
        .child(
            Label::new((meta.subtitle)())
                .size(LabelSize::XSmall)
                .color(Color::Muted)
                .truncate(),
        )
        .into_any_element()
}

pub fn render(
    this: &mut SettingsWindow,
    _tier: SettingsLayoutTier,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let settings = Settings::get(cx).clone();
    let colors = cx.theme().colors.clone();
    let current = BuiltinTheme::from_setting(&settings.theme);

    // 1. Theme Mode + 11 Dual-Track Preset Gallery
    let mode_control = h_flex().gap(px(4.)).children(ThemeMode::OPTIONS.into_iter().map(|mode| {
        let active = current.mode == mode;
        let preset = current.preset;
        Button::new(
            ElementId::Name(format!("appearance-mode-{mode:?}").into()),
            mode.label(),
        )
        .size(ButtonSize::Compact)
        .style(if active {
            ButtonStyle::Tinted(TintColor::Accent)
        } else {
            ButtonStyle::Subtle
        })
        .on_click(move |_, _, cx| {
            let next = BuiltinTheme { preset, mode }.setting();
            settings::set(cx, "theme", json!(next));
        })
    }));

    let preset_grid = div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .children(ui_theme::preset_metas().iter().map(|meta| {
            let is_active =
                settings.active_custom_theme.is_none() && current.preset == meta.id;
            render_preset_card(meta, is_active, current.mode, cx)
        }));

    let theme_section = settings_section(
        "appearance-theme",
        t!("settings-search-theme"),
        Some(t!("settings-theme-gallery-about")),
        this.is_section_highlighted("appearance-theme"),
        vec![
            settings_row(
                t!("settings-theme-mode"),
                t!("settings-theme-mode-about"),
                mode_control.into_any_element(),
            ),
            preset_grid.into_any_element(),
        ],
        cx,
    );

    // 2. Typography & Scale
    let stepper = |key: &'static str,
                   label: String,
                   smaller: serde_json::Value,
                   larger: serde_json::Value| {
        h_flex()
            .gap(px(4.))
            .child(
                IconButton::new(
                    ElementId::Name(format!("app-{key}-down").into()),
                    IconName::Dash,
                )
                .size(ButtonSize::Compact)
                .tooltip(Tooltip::text(t!("settings-smaller")))
                .on_click(move |_, _, cx| settings::set(cx, key, smaller.clone())),
            )
            .child(
                div()
                    .w(px(52.))
                    .flex()
                    .justify_center()
                    .child(Label::new(label).size(LabelSize::Small)),
            )
            .child(
                IconButton::new(
                    ElementId::Name(format!("app-{key}-up").into()),
                    IconName::Plus,
                )
                .size(ButtonSize::Compact)
                .tooltip(Tooltip::text(t!("settings-larger")))
                .on_click(move |_, _, cx| settings::set(cx, key, larger.clone())),
            )
            .into_any_element()
    };

    let ui_font_field = div()
        .w(px(210.))
        .rounded(px(6.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.editor_background)
        .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
            this.commit_font_field("ui_font_family", cx);
        }))
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.commit_font_field("ui_font_family", cx);
        }))
        .child(this.ui_font_input.clone());

    let code_font_field = v_flex()
        .gap(px(6.))
        .items_end()
        .child(
            div()
                .w(px(210.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.editor_background)
                .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                    this.commit_font_field("buffer_font_family", cx);
                }))
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.commit_font_field("buffer_font_family", cx);
                }))
                .child(this.code_font_input.clone()),
        )
        .child(h_flex().flex_wrap().gap(px(4.)).children(
            MONO_FONT_CHOICES.iter().map(|&font| {
                let active = settings.buffer_font_family.as_ref().eq_ignore_ascii_case(font);
                Button::new(
                    ElementId::Name(format!("mono-font-{font}").into()),
                    font,
                )
                .size(ButtonSize::Compact)
                .style(if active {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    settings::set(cx, "buffer_font_family", json!(font));
                    this.code_font_input
                        .update(cx, |input, cx| input.set_text(font, cx));
                }))
            }),
        ));

    let width_control = h_flex().gap(px(4.)).children([
        ("standard", t!("settings-width-standard"), Some(780.0_f32)),
        ("wide", t!("settings-width-wide"), Some(1200.0_f32)),
        ("full", t!("settings-width-full"), None),
    ].into_iter().map(|(id, label, width)| {
        let active = match (settings.content_max_width, width) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() < 1.,
            _ => false,
        };
        Button::new(ElementId::Name(format!("content-width-{id}").into()), label)
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(move |_, _, cx| {
                settings::set(
                    cx,
                    "content_max_width",
                    match width {
                        Some(w) => json!(w as u64),
                        None => serde_json::Value::Null,
                    },
                );
            })
    }));

    let tab_width_control =
        h_flex()
            .gap(px(4.))
            .children(EDITOR_TAB_WIDTH_CHOICES.iter().copied().map(|width| {
                let active = settings.editor_tab_width == width;
                Button::new(
                    ElementId::Name(format!("tab-width-{width}").into()),
                    format!("{width}"),
                )
                .size(ButtonSize::Compact)
                .style(if active {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(move |_, _, cx| {
                    settings::set(cx, "editor_tab_width", json!(width));
                })
            }));

    let scrollbar_control = h_flex().gap(px(4.)).children(ScrollbarShow::OPTIONS.into_iter().map(
        |opt| {
            let active = settings.scrollbar == opt;
            Button::new(
                ElementId::Name(format!("scrollbar-{}", opt.setting()).into()),
                opt.label(),
            )
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(move |_, _, cx| {
                settings::set(cx, "scrollbar", json!(opt.setting()));
            })
        },
    ));

    let agent_down = (settings.agent_font_size - 1.).clamp(settings::MIN_FONT_SIZE, settings::MAX_FONT_SIZE) as u64;
    let agent_up = (settings.agent_font_size + 1.).clamp(settings::MIN_FONT_SIZE, settings::MAX_FONT_SIZE) as u64;
    let code_down = (settings.buffer_font_size - 1.).clamp(settings::MIN_FONT_SIZE, settings::MAX_FONT_SIZE) as u64;
    let code_up = (settings.buffer_font_size + 1.).clamp(settings::MIN_FONT_SIZE, settings::MAX_FONT_SIZE) as u64;

    let typography_section = settings_section(
        "appearance-typography",
        t!("settings-search-fonts"),
        None,
        this.is_section_highlighted("appearance-typography"),
        vec![
            settings_row(
                t!("settings-ui-scale"),
                t!("settings-ui-scale-about"),
                stepper(
                    "ui_font_scale",
                    settings::ui_scale_label(settings.ui_font_scale),
                    json!(settings::step_ui_scale(settings.ui_font_scale, false)),
                    json!(settings::step_ui_scale(settings.ui_font_scale, true)),
                ),
            ),
            settings_row(
                t!("settings-agent-font-size"),
                t!("settings-agent-font-size-about"),
                stepper(
                    "agent_font_size",
                    format!("{} px", settings.agent_font_size as u64),
                    json!(agent_down),
                    json!(agent_up),
                ),
            ),
            settings_row(
                t!("settings-buffer-font-size"),
                t!("settings-buffer-font-size-about"),
                stepper(
                    "buffer_font_size",
                    format!("{} px", settings.buffer_font_size as u64),
                    json!(code_down),
                    json!(code_up),
                ),
            ),
            settings_row(
                t!("settings-ui-font"),
                t!("settings-ui-font-about"),
                ui_font_field.into_any_element(),
            ),
            settings_row(
                t!("settings-buffer-font"),
                t!("settings-buffer-font-about"),
                code_font_field.into_any_element(),
            ),
            settings_row(
                t!("settings-content-width"),
                t!("settings-content-width-about"),
                width_control.into_any_element(),
            ),
            settings_row(
                t!("settings-tab-width"),
                t!("settings-tab-width-about"),
                tab_width_control.into_any_element(),
            ),
            settings_row(
                t!("settings-scrollbar"),
                t!("settings-scrollbar-about"),
                scrollbar_control.into_any_element(),
            ),
        ],
        cx,
    );

    // 3. Transcript Display & Accessibility
    let thinking_control =
        h_flex()
            .gap(px(4.))
            .children(ThinkingDisplayMode::OPTIONS.into_iter().map(|opt| {
                let active = settings.thinking_display == opt;
                Button::new(
                    ElementId::Name(format!("thinking-{}", opt.setting()).into()),
                    opt.label(),
                )
                .size(ButtonSize::Compact)
                .style(if active {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(move |_, _, cx| {
                    settings::set(cx, "thinking_display", json!(opt.setting()));
                })
            }));

    let density_control =
        h_flex()
            .gap(px(4.))
            .children(TranscriptDensity::OPTIONS.into_iter().map(|opt| {
                let active = settings.transcript_density == opt;
                let label = match opt {
                    TranscriptDensity::Comfortable => t!("settings-density-comfortable"),
                    TranscriptDensity::Compact => t!("settings-density-compact"),
                };
                Button::new(
                    ElementId::Name(format!("density-{}", opt.setting()).into()),
                    label,
                )
                .size(ButtonSize::Compact)
                .style(if active {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(move |_, _, cx| {
                    settings::set(cx, "transcript_density", json!(opt.setting()));
                })
            }));

    let show_meta = settings.show_turn_metadata;
    let reduced_motion = settings.reduced_motion;

    let transcript_section = settings_section(
        "appearance-transcript",
        t!("settings-search-transcript"),
        None,
        this.is_section_highlighted("appearance-transcript"),
        vec![
            settings_row(
                t!("settings-thinking-display"),
                t!("settings-thinking-display-about"),
                thinking_control.into_any_element(),
            ),
            settings_row(
                t!("settings-transcript-density"),
                t!("settings-transcript-density-about"),
                density_control.into_any_element(),
            ),
            settings_row(
                t!("settings-turn-metadata"),
                t!("settings-turn-metadata-about"),
                Button::new(
                    "appearance-turn-meta",
                    if show_meta {
                        t!("settings-enabled")
                    } else {
                        t!("settings-disabled")
                    },
                )
                .size(ButtonSize::Compact)
                .style(if show_meta {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(move |_, _, cx| {
                    settings::set(cx, "show_turn_metadata", json!(!show_meta));
                })
                .into_any_element(),
            ),
            settings_row(
                t!("settings-reduced-motion"),
                t!("settings-reduced-motion-about"),
                h_flex()
                    .gap(px(4.))
                    .children(
                        [
                            ("system", t!("settings-mode-system"), None),
                            ("on", t!("settings-enabled"), Some(true)),
                            ("off", t!("settings-disabled"), Some(false)),
                        ]
                        .into_iter()
                        .map(|(id, label, val)| {
                            let active = reduced_motion == val;
                            Button::new(
                                ElementId::Name(format!("appearance-reduced-motion-{id}").into()),
                                label,
                            )
                            .size(ButtonSize::Compact)
                            .style(if active {
                                ButtonStyle::Tinted(TintColor::Accent)
                            } else {
                                ButtonStyle::Subtle
                            })
                            .on_click(move |_, _, cx| {
                                settings::set(
                                    cx,
                                    "reduced_motion",
                                    match val {
                                        Some(v) => json!(v),
                                        None => serde_json::Value::Null,
                                    },
                                );
                            })
                        }),
                    )
                    .into_any_element(),
            ),
        ],
        cx,
    );

    let color_studio_section = super::color_studio::render(this, cx);

    v_flex()
        .w_full()
        .gap(px(16.))
        .child(theme_section)
        .child(color_studio_section)
        .child(typography_section)
        .child(transcript_section)
        .into_any_element()
}
