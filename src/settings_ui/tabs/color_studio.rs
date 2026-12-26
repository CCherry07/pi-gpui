//! Appearance Dual-Track Color Studio: Light/Dark track switcher, live mini
//! workspace preview, WCAG 2.1 contrast & polarity diagnostics, Core 4 + 22
//! semantic token editors (90ms debounced JSONC persistence), custom theme
//! library, and `.pie-theme.json` import/export.

use gpui::{AnyElement, App, Context, ElementId, FontWeight, div, prelude::*, px, rgba};
use gpuicn::badge::{Badge, BadgeVariant};
use serde_json::json;

use crate::settings::{self, BuiltinTheme, Settings};
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::settings_section;
use crate::ui::prelude::*;
use crate::ui::theme::{
    self as ui_theme, ResolvedStudioPalette, ThemeModeOverrides, diagnose_palette_accessibility,
    format_hex_rgb, parse_hex_rgb, resolve_studio_palette,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorTokenGroup {
    Core,
    ChatDiff,
    Markdown,
    Syntax,
    Terminal,
}

#[derive(Clone, Copy)]
pub struct ColorTokenSpec {
    pub key: &'static str,
    pub label: fn() -> String,
    pub group: ColorTokenGroup,
}

fn tok_accent() -> String { t!("settings-studio-tok-accent") }
fn tok_background() -> String { t!("settings-studio-tok-background") }
fn tok_surface() -> String { t!("settings-studio-tok-surface") }
fn tok_foreground() -> String { t!("settings-studio-tok-foreground") }
fn tok_user_bubble() -> String { t!("settings-studio-tok-user-bubble") }
fn tok_diff_added() -> String { t!("settings-studio-tok-diff-added") }
fn tok_diff_removed() -> String { t!("settings-studio-tok-diff-removed") }
fn tok_md_heading() -> String { t!("settings-studio-tok-md-heading") }
fn tok_md_link() -> String { t!("settings-studio-tok-md-link") }
fn tok_md_code() -> String { t!("settings-studio-tok-md-code") }
fn tok_md_code_bg() -> String { t!("settings-studio-tok-md-code-bg") }
fn tok_md_quote() -> String { t!("settings-studio-tok-md-quote") }
fn tok_md_quote_border() -> String { t!("settings-studio-tok-md-quote-border") }
fn tok_md_hr() -> String { t!("settings-studio-tok-md-hr") }
fn tok_md_list_bullet() -> String { t!("settings-studio-tok-md-list-bullet") }
fn tok_syntax_keyword() -> String { t!("settings-studio-tok-syntax-keyword") }
fn tok_syntax_type() -> String { t!("settings-studio-tok-syntax-type") }
fn tok_syntax_string() -> String { t!("settings-studio-tok-syntax-string") }
fn tok_syntax_number() -> String { t!("settings-studio-tok-syntax-number") }
fn tok_syntax_comment() -> String { t!("settings-studio-tok-syntax-comment") }
fn tok_syntax_function() -> String { t!("settings-studio-tok-syntax-function") }
fn tok_syntax_attribute() -> String { t!("settings-studio-tok-syntax-attribute") }
fn tok_syntax_variable() -> String { t!("settings-studio-tok-syntax-variable") }
fn tok_term_bg() -> String { t!("settings-studio-tok-term-bg") }
fn tok_term_fg() -> String { t!("settings-studio-tok-term-fg") }
fn tok_term_cursor() -> String { t!("settings-studio-tok-term-cursor") }

pub const STUDIO_TOKENS: &[ColorTokenSpec] = &[
    // Core 4
    ColorTokenSpec { key: "accent", label: tok_accent, group: ColorTokenGroup::Core },
    ColorTokenSpec { key: "background", label: tok_background, group: ColorTokenGroup::Core },
    ColorTokenSpec { key: "surface", label: tok_surface, group: ColorTokenGroup::Core },
    ColorTokenSpec { key: "foreground", label: tok_foreground, group: ColorTokenGroup::Core },
    // Chat & Diff (3)
    ColorTokenSpec { key: "userBubble", label: tok_user_bubble, group: ColorTokenGroup::ChatDiff },
    ColorTokenSpec { key: "diffAdded", label: tok_diff_added, group: ColorTokenGroup::ChatDiff },
    ColorTokenSpec { key: "diffRemoved", label: tok_diff_removed, group: ColorTokenGroup::ChatDiff },
    // Markdown (8)
    ColorTokenSpec { key: "mdHeading", label: tok_md_heading, group: ColorTokenGroup::Markdown },
    ColorTokenSpec { key: "mdLink", label: tok_md_link, group: ColorTokenGroup::Markdown },
    ColorTokenSpec { key: "mdCode", label: tok_md_code, group: ColorTokenGroup::Markdown },
    ColorTokenSpec { key: "mdCodeBg", label: tok_md_code_bg, group: ColorTokenGroup::Markdown },
    ColorTokenSpec { key: "mdQuote", label: tok_md_quote, group: ColorTokenGroup::Markdown },
    ColorTokenSpec { key: "mdQuoteBorder", label: tok_md_quote_border, group: ColorTokenGroup::Markdown },
    ColorTokenSpec { key: "mdHr", label: tok_md_hr, group: ColorTokenGroup::Markdown },
    ColorTokenSpec { key: "mdListBullet", label: tok_md_list_bullet, group: ColorTokenGroup::Markdown },
    // Syntax (8)
    ColorTokenSpec { key: "syntaxKeyword", label: tok_syntax_keyword, group: ColorTokenGroup::Syntax },
    ColorTokenSpec { key: "syntaxType", label: tok_syntax_type, group: ColorTokenGroup::Syntax },
    ColorTokenSpec { key: "syntaxString", label: tok_syntax_string, group: ColorTokenGroup::Syntax },
    ColorTokenSpec { key: "syntaxNumber", label: tok_syntax_number, group: ColorTokenGroup::Syntax },
    ColorTokenSpec { key: "syntaxComment", label: tok_syntax_comment, group: ColorTokenGroup::Syntax },
    ColorTokenSpec { key: "syntaxFunction", label: tok_syntax_function, group: ColorTokenGroup::Syntax },
    ColorTokenSpec { key: "syntaxAttribute", label: tok_syntax_attribute, group: ColorTokenGroup::Syntax },
    ColorTokenSpec { key: "syntaxVariable", label: tok_syntax_variable, group: ColorTokenGroup::Syntax },
    // Terminal (3)
    ColorTokenSpec { key: "terminalBackground", label: tok_term_bg, group: ColorTokenGroup::Terminal },
    ColorTokenSpec { key: "terminalForeground", label: tok_term_fg, group: ColorTokenGroup::Terminal },
    ColorTokenSpec { key: "terminalCursor", label: tok_term_cursor, group: ColorTokenGroup::Terminal },
];

const ACCENT_BEADS: &[(&str, u32)] = &[
    ("pie-blue", 0x007AFF),
    ("sky", 0x3B9EFF),
    ("emerald", 0x10B981),
    ("violet", 0x8B5CF6),
    ("amber", 0xF59E0B),
    ("rose", 0xF43F5E),
    ("rust", 0xEC6F3C),
    ("teal", 0x14B8A6),
    ("cyan", 0x06B6D4),
    ("indigo", 0x6366F1),
];

pub fn normalize_hex_input(raw: &str) -> Option<(u32, String)> {
    parse_hex_rgb(raw).map(|rgb| (rgb, format_hex_rgb(rgb)))
}

fn hsla(rgb: u32) -> gpui::Hsla {
    rgba((rgb << 8) | 0xff).into()
}

fn render_mini_preview(p: &ResolvedStudioPalette, cx: &App) -> AnyElement {
    let mono = Settings::get(cx).buffer_font_family.clone();
    h_flex()
        .id("color-studio-mini-preview")
        .w_full()
        .min_h(ui_px(148., cx))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(p.md_hr))
        .bg(hsla(p.background))
        .overflow_hidden()
        .child(
            // Mini Sidebar
            v_flex()
                .w(px(96.))
                .p(px(10.))
                .gap(px(8.))
                .bg(hsla(p.surface))
                .border_r_1()
                .border_color(hsla(p.md_hr))
                .child(
                    h_flex()
                        .gap(px(5.))
                        .items_center()
                        .child(
                            div()
                                .w(ui_px(7., cx))
                                .h(ui_px(7., cx))
                                .rounded(px(4.))
                                .bg(hsla(p.accent)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h(ui_px(6., cx))
                                .rounded(px(3.))
                                .bg(hsla(p.foreground).opacity(0.75)),
                        ),
                )
                .child(
                    div()
                        .w(px(62.))
                        .h(ui_px(5., cx))
                        .rounded(px(3.))
                        .bg(hsla(p.md_quote).opacity(0.55)),
                )
                .child(
                    div()
                        .w(px(54.))
                        .h(ui_px(5., cx))
                        .rounded(px(3.))
                        .bg(hsla(p.md_quote).opacity(0.4)),
                ),
        )
        .child(
            // Mini Workspace Canvas (Bubble + Markdown + Syntax + Diff + Terminal)
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .p(px(12.))
                .gap(px(8.))
                .child(
                    h_flex().w_full().justify_end().child(
                        div()
                            .px(px(10.))
                            .py(px(5.))
                            .rounded(px(8.))
                            .bg(hsla(p.user_bubble))
                            .text_color(hsla(p.foreground))
                            .text_size(ui_px(11., cx))
                            .child("Refactor theme tokens & check WCAG AA"),
                    ),
                )
                .child(
                    v_flex()
                        .w_full()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_color(hsla(p.md_heading))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(ui_px(12., cx))
                                .child("Heading · Dual-Track Preview"),
                        )
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .items_center()
                                .flex_wrap()
                                .child(
                                    div()
                                        .text_color(hsla(p.md_link))
                                        .text_size(ui_px(11., cx))
                                        .child("theme.rs"),
                                )
                                .child(
                                    div()
                                        .px(px(5.))
                                        .py(px(1.))
                                        .rounded(px(4.))
                                        .bg(hsla(p.md_code_bg))
                                        .text_color(hsla(p.md_code))
                                        .font_family(mono.clone())
                                        .text_size(ui_px(10., cx))
                                        .child("wcag_contrast_ratio()"),
                                )
                                .child(
                                    div()
                                        .pl(px(6.))
                                        .border_l_2()
                                        .border_color(hsla(p.md_quote_border))
                                        .text_color(hsla(p.md_quote))
                                        .text_size(ui_px(10., cx))
                                        .child("4.5:1 AA target"),
                                ),
                        ),
                )
                .child(
                    // Mini Syntax & Diff Strip
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .child(
                            h_flex()
                                .flex_1()
                                .px(px(8.))
                                .py(px(5.))
                                .gap(px(5.))
                                .rounded(px(6.))
                                .bg(hsla(p.surface))
                                .font_family(mono.clone())
                                .text_size(ui_px(10., cx))
                                .child(div().text_color(hsla(p.syntax_keyword)).child("fn"))
                                .child(div().text_color(hsla(p.syntax_function)).child("apply"))
                                .child(div().text_color(hsla(p.syntax_type)).child("Theme"))
                                .child(div().text_color(hsla(p.syntax_string)).child("\"pie\""))
                                .child(div().text_color(hsla(p.syntax_number)).child("26"))
                                .child(div().text_color(hsla(p.syntax_comment)).child("// ok")),
                        )
                        .child(
                            h_flex()
                                .px(px(8.))
                                .py(px(5.))
                                .gap(px(6.))
                                .rounded(px(6.))
                                .bg(hsla(p.surface))
                                .font_family(mono.clone())
                                .text_size(ui_px(10., cx))
                                .child(div().text_color(hsla(p.diff_added)).child("+14"))
                                .child(div().text_color(hsla(p.diff_removed)).child("-3")),
                        ),
                )
                .child(
                    // Mini Terminal Strip
                    h_flex()
                        .w_full()
                        .px(px(8.))
                        .py(px(4.))
                        .gap(px(6.))
                        .items_center()
                        .rounded(px(5.))
                        .bg(hsla(p.terminal_background))
                        .font_family(mono)
                        .text_size(ui_px(10., cx))
                        .child(
                            div()
                                .text_color(hsla(p.terminal_foreground))
                                .child("$ pi status --theme"),
                        )
                        .child(
                            div()
                                .w(ui_px(6., cx))
                                .h(ui_px(11., cx))
                                .bg(hsla(p.terminal_cursor)),
                        ),
                ),
        )
        .into_any_element()
}

fn render_token_editor(
    this: &SettingsWindow,
    spec: ColorTokenSpec,
    resolved_rgb: u32,
    is_overridden: bool,
    dark_track: bool,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let key = spec.key;
    let input = this.color_studio_hex_inputs.get(key).cloned();
    let invalid_text = input
        .as_ref()
        .map(|entity| {
            let txt = entity.read(cx).text().to_string();
            !txt.trim().is_empty() && parse_hex_rgb(&txt).is_none()
        })
        .unwrap_or(false);

    h_flex()
        .id(ElementId::Name(format!("studio-token-{key}").into()))
        .w(px(236.))
        .px(px(8.))
        .py(px(6.))
        .gap(px(8.))
        .items_center()
        .rounded(px(6.))
        .border_1()
        .border_color(if invalid_text {
            colors.error
        } else if is_overridden {
            colors.text_accent.opacity(0.6)
        } else {
            colors.border_variant
        })
        .bg(colors.editor_background)
        .child(
            div()
                .w(ui_px(18., cx))
                .h(ui_px(18., cx))
                .flex_none()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .bg(hsla(resolved_rgb)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap(px(1.))
                .child(Label::new((spec.label)()).size(LabelSize::XSmall).truncate())
                .child(
                    Label::new(key)
                        .size(LabelSize::XSmall)
                        .color(Color::Muted)
                        .truncate(),
                ),
        )
        .when_some(input, |el, entity| {
            el.child(
                div()
                    .w(px(76.))
                    .min_h(ui_px(24., cx))
                    .px(px(5.))
                    .py(px(2.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(colors.border_variant)
                    .bg(colors.panel_background)
                    .child(entity),
            )
        })
        .when(is_overridden, |el| {
            el.child(
                IconButton::new(
                    ElementId::Name(format!("studio-clear-{key}").into()),
                    IconName::Close,
                )
                .size(ButtonSize::Compact)
                .tooltip(Tooltip::text(t!("settings-studio-clear-token")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_color_studio_token_immediate(dark_track, key, None, cx);
                })),
            )
        })
        .into_any_element()
}

pub fn render(
    this: &mut SettingsWindow,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let settings = Settings::get(cx).clone();
    let colors = cx.theme().colors.clone();
    let choice = BuiltinTheme::from_setting(&settings.theme);
    let dark_track = this.color_studio_dark_track;

    let active_custom = settings
        .active_custom_theme
        .as_deref()
        .and_then(|slug| {
            this.custom_themes_cache
                .iter()
                .find(|(s, _)| s == slug)
                .map(|(_, theme)| theme.clone())
        })
        .or_else(|| {
            settings
                .active_custom_theme
                .as_deref()
                .and_then(ui_theme::load_custom_theme)
        });

    // Compute live preview palette once outside the 26-token loop
    let saved_resolved = resolve_studio_palette(
        choice.preset,
        active_custom.as_ref(),
        &settings.theme_overrides,
        dark_track,
    );
    let mut live_overrides = settings.theme_overrides.clone();
    for spec in STUDIO_TOKENS {
        if let Some(input) = this.color_studio_hex_inputs.get(spec.key)
            && let Some((rgb, _)) = normalize_hex_input(&input.read(cx).text())
            && rgb != saved_resolved.get(spec.key)
        {
            live_overrides.track_mut(dark_track).set(spec.key, Some(rgb));
        }
    }
    let palette = resolve_studio_palette(
        choice.preset,
        active_custom.as_ref(),
        &live_overrides,
        dark_track,
    );
    let diag = diagnose_palette_accessibility(&palette, dark_track);

    // 1. Track selector + Quick Actions
    let track_bar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .flex_wrap()
        .child(
            h_flex()
                .gap(px(4.))
                .child(
                    Button::new("studio-track-light", t!("settings-mode-light"))
                        .size(ButtonSize::Compact)
                        .style(if !dark_track {
                            ButtonStyle::Tinted(TintColor::Accent)
                        } else {
                            ButtonStyle::Subtle
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_color_studio_track(false, cx);
                        })),
                )
                .child(
                    Button::new("studio-track-dark", t!("settings-mode-dark"))
                        .size(ButtonSize::Compact)
                        .style(if dark_track {
                            ButtonStyle::Tinted(TintColor::Accent)
                        } else {
                            ButtonStyle::Subtle
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_color_studio_track(true, cx);
                        })),
                ),
        )
        .when_some(active_custom.as_ref(), |el, custom| {
            el.child(
                Badge::new(t!("settings-studio-custom-active", name = custom.name.clone()))
                    .variant(BadgeVariant::Secondary),
            )
        })
        .child(div().flex_1())
        .child(
            Button::new("studio-reset-track", t!("settings-studio-reset-track"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.reset_color_studio_track(dark_track, cx);
                })),
        )
        .child(
            Button::new("studio-reset-all", t!("settings-studio-reset-all"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.reset_color_studio_all(cx);
                })),
        );

    // 2. WCAG 2.1 Contrast & Polarity Diagnostic Strip
    let has_a11y_warn = !diag.fg_passes_aa || !diag.accent_passes_aa || diag.polarity_inverted;
    let wcag_bar = h_flex()
        .id("color-studio-wcag-bar")
        .w_full()
        .px(px(10.))
        .py(px(7.))
        .gap(px(8.))
        .items_center()
        .flex_wrap()
        .rounded(px(8.))
        .border_1()
        .border_color(if has_a11y_warn {
            colors.warning.opacity(0.5)
        } else {
            colors.success.opacity(0.4)
        })
        .bg(if has_a11y_warn {
            colors.warning_background.opacity(0.55)
        } else {
            colors.success_background.opacity(0.45)
        })
        .child(
            Label::new(t!("settings-studio-wcag-title"))
                .size(LabelSize::XSmall)
                .weight(FontWeight::SEMIBOLD),
        )
        .child(
            Badge::new(t!(
                "settings-studio-wcag-text-bg",
                ratio = format!("{:.1}", diag.fg_bg_ratio),
                status = if diag.fg_passes_aa { "AA" } else { "< 4.5" }
            ))
            .variant(if diag.fg_passes_aa {
                BadgeVariant::Secondary
            } else {
                BadgeVariant::Destructive
            }),
        )
        .child(
            Badge::new(t!(
                "settings-studio-wcag-accent-bg",
                ratio = format!("{:.1}", diag.accent_bg_ratio),
                status = if diag.accent_passes_aa { "AA" } else { "< 4.5" }
            ))
            .variant(if diag.accent_passes_aa {
                BadgeVariant::Secondary
            } else {
                BadgeVariant::Destructive
            }),
        )
        .when(diag.polarity_inverted, |el| {
            el.child(
                Badge::new(t!("settings-studio-wcag-polarity"))
                    .variant(BadgeVariant::Destructive),
            )
        });

    // 3. Curated Accent Beads
    let accent_beads = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .flex_wrap()
        .child(
            Label::new(t!("settings-studio-accent-beads"))
                .size(LabelSize::XSmall)
                .color(Color::Muted),
        )
        .children(ACCENT_BEADS.iter().map(|&(name, rgb)| {
            let active = palette.accent == rgb;
            div()
                .id(ElementId::Name(format!("studio-bead-{name}").into()))
                .w(ui_px(20., cx))
                .h(ui_px(20., cx))
                .rounded(px(10.))
                .border_2()
                .border_color(if active {
                    colors.text
                } else {
                    colors.border_variant
                })
                .bg(hsla(rgb))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_color_studio_token_immediate(dark_track, "accent", Some(rgb), cx);
                }))
        }));

    // 4. Core 4 Editors
    let saved_track_ov: &ThemeModeOverrides = settings.theme_overrides.track(dark_track);
    let core_grid = div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .children(
            STUDIO_TOKENS
                .iter()
                .filter(|t| t.group == ColorTokenGroup::Core)
                .map(|&spec| {
                    render_token_editor(
                        this,
                        spec,
                        palette.get(spec.key),
                        saved_track_ov.get(spec.key).is_some(),
                        dark_track,
                        cx,
                    )
                }),
        );

    // 5. Collapsible 22 Semantic Tokens
    let show_semantic = this.color_studio_show_semantic;
    let semantic_toggle = h_flex()
        .w_full()
        .items_center()
        .child(
            Button::new(
                "studio-toggle-semantic",
                if show_semantic {
                    t!("settings-studio-hide-semantic")
                } else {
                    t!("settings-studio-show-semantic")
                },
            )
            .size(ButtonSize::Compact)
            .style(ButtonStyle::Outlined)
            .on_click(cx.listener(|this, _, _, cx| {
                this.color_studio_show_semantic = !this.color_studio_show_semantic;
                cx.notify();
            })),
        );

    let semantic_groups = show_semantic.then(|| {
        let groups = [
            (ColorTokenGroup::ChatDiff, t!("settings-studio-group-chat")),
            (ColorTokenGroup::Markdown, t!("settings-studio-group-markdown")),
            (ColorTokenGroup::Syntax, t!("settings-studio-group-syntax")),
            (ColorTokenGroup::Terminal, t!("settings-studio-group-terminal")),
        ];
        v_flex()
            .w_full()
            .gap(px(12.))
            .children(groups.into_iter().map(|(group, title)| {
                let items = STUDIO_TOKENS
                    .iter()
                    .filter(|t| t.group == group)
                    .map(|&spec| {
                        render_token_editor(
                            this,
                            spec,
                            palette.get(spec.key),
                            saved_track_ov.get(spec.key).is_some(),
                            dark_track,
                            cx,
                        )
                    });
                v_flex()
                    .w_full()
                    .gap(px(6.))
                    .child(
                        Label::new(title)
                            .size(LabelSize::XSmall)
                            .weight(FontWeight::SEMIBOLD)
                            .color(Color::Muted),
                    )
                    .child(div().w_full().flex().flex_wrap().gap(px(8.)).children(items))
            }))
    });

    // 6. Custom Themes Gallery + Save / Import / Export `.pie-theme.json`
    let mut custom_rows = v_flex().w_full().gap(px(8.)).child(
        h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .flex_wrap()
            .child(
                Button::new("studio-save-custom-toggle", t!("settings-studio-save-custom"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Tinted(TintColor::Accent))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.color_studio_save_open = !this.color_studio_save_open;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("studio-import-pie", t!("settings-studio-import"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.import_pie_theme_dialog(cx);
                    })),
            )
            .child(
                Button::new("studio-export-pie", t!("settings-studio-export"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.export_pie_theme_dialog(cx);
                    })),
            ),
    );

    if this.color_studio_save_open {
        custom_rows = custom_rows.child(
            h_flex()
                .w_full()
                .gap(px(8.))
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_h(ui_px(28., cx))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.editor_background)
                        .child(this.color_studio_save_name_input.clone()),
                )
                .child(
                    Button::new("studio-save-custom-confirm", t!("settings-save"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Tinted(TintColor::Accent))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_current_as_custom_theme(cx);
                        })),
                ),
        );
    }

    if !this.custom_themes_cache.is_empty() {
        let active_slug = settings.active_custom_theme.as_deref();
        let cards = this.custom_themes_cache.iter().enumerate().map(|(idx, (slug, theme))| {
            let is_active = active_slug == Some(slug.as_str());
            let slug_apply = slug.clone();
            let slug_delete = slug.clone();
            let light_bg = theme.light.background.unwrap_or(0xFFFFFF);
            let light_acc = theme.light.accent.unwrap_or(0x007AFF);
            let dark_bg = theme.dark.background.unwrap_or(0x171717);
            let dark_acc = theme.dark.accent.unwrap_or(0x3B9EFF);
            h_flex()
                .id(ElementId::Name(format!("studio-custom-card-{idx}").into()))
                .w_full()
                .px(px(10.))
                .py(px(6.))
                .gap(px(8.))
                .items_center()
                .rounded(px(6.))
                .border_1()
                .border_color(if is_active {
                    colors.text_accent
                } else {
                    colors.border_variant
                })
                .bg(colors.editor_background)
                .child(
                    h_flex()
                        .w(px(36.))
                        .h(ui_px(18., cx))
                        .rounded(px(4.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(colors.border_variant)
                        .child(
                            div()
                                .flex_1()
                                .h_full()
                                .bg(hsla(light_bg))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .w(ui_px(6., cx))
                                        .h(ui_px(6., cx))
                                        .rounded(px(3.))
                                        .bg(hsla(light_acc)),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h_full()
                                .bg(hsla(dark_bg))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .w(ui_px(6., cx))
                                        .h(ui_px(6., cx))
                                        .rounded(px(3.))
                                        .bg(hsla(dark_acc)),
                                ),
                        ),
                )
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        Label::new(theme.name.clone())
                            .size(LabelSize::Small)
                            .weight(if is_active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .truncate(),
                    ),
                )
                .child(
                    Button::new(
                        ElementId::Name(format!("studio-custom-apply-{idx}").into()),
                        if is_active {
                            t!("settings-studio-applied")
                        } else {
                            t!("settings-studio-apply")
                        },
                    )
                    .size(ButtonSize::Compact)
                    .style(if is_active {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Outlined
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.color_studio_pending.clear();
                        settings::set_many(
                            cx,
                            &[
                                ("active_custom_theme", json!(slug_apply)),
                                ("theme_overrides", json!({})),
                            ],
                        );
                        this.sync_color_studio_inputs_from_settings(true, cx);
                    })),
                )
                .child(
                    Button::new(
                        ElementId::Name(format!("studio-custom-del-{idx}").into()),
                        t!("settings-delete"),
                    )
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.delete_custom_theme_by_slug(slug_delete.clone(), cx);
                    })),
                )
                .into_any_element()
        });
        custom_rows = custom_rows.child(
            v_flex()
                .w_full()
                .gap(px(6.))
                .pt(px(4.))
                .child(
                    Label::new(t!("settings-studio-saved-themes"))
                        .size(LabelSize::XSmall)
                        .color(Color::Muted),
                )
                .children(cards),
        );
    }

    let mut rows: Vec<AnyElement> = vec![
        track_bar.into_any_element(),
        render_mini_preview(&palette, cx),
        wcag_bar.into_any_element(),
        accent_beads.into_any_element(),
        core_grid.into_any_element(),
        semantic_toggle.into_any_element(),
    ];
    if let Some(sem) = semantic_groups {
        rows.push(sem.into_any_element());
    }
    rows.push(custom_rows.into_any_element());

    settings_section(
        "appearance-color-studio",
        t!("settings-studio-title"),
        Some(t!("settings-studio-about")),
        this.is_section_highlighted("appearance-color-studio"),
        rows,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::{PIE_THEME_TOKEN_KEYS, ThemeModeOverrides};
    use std::collections::HashSet;

    #[test]
    fn token_catalog_covers_all_26_pie_fields_and_normalizes_hex_inputs() {
        assert_eq!(STUDIO_TOKENS.len(), 26);
        let keys: HashSet<&str> = STUDIO_TOKENS.iter().map(|t| t.key).collect();
        assert_eq!(keys.len(), 26);
        for key in PIE_THEME_TOKEN_KEYS {
            assert!(keys.contains(key), "missing token spec for {key}");
        }

        assert_eq!(
            normalize_hex_input("#abc"),
            Some((0xAABBCC, "#aabbcc".to_string()))
        );
        assert_eq!(
            normalize_hex_input("3b9eff"),
            Some((0x3B9EFF, "#3b9eff".to_string()))
        );
        assert_eq!(
            normalize_hex_input("  #3B9EFF  "),
            Some((0x3B9EFF, "#3b9eff".to_string()))
        );
        assert_eq!(normalize_hex_input("not-a-color"), None);
        assert_eq!(normalize_hex_input("#12345"), None);

        let mut ov = ThemeModeOverrides::default();
        if let Some((rgb, _)) = normalize_hex_input("bad-hex") {
            ov.set("accent", Some(rgb));
        }
        assert!(ov.is_empty());
    }
}
