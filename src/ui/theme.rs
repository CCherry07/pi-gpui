//! Single application theme backed directly by `gpuicn::UiTheme`.
//!
//! `gpuicn::UiTheme` is the sole theme source of truth: calling
//! [`install_ui_theme`] updates `gpuicn`, `gpui-kit` / `gpui-component` /
//! `gpui-base`, and derives [`Theme`] from those exact tokens so every view
//! across `pi-code` stays 100% palette-consistent without a dual-theme bridge.

use gpui::{App, Global, Hsla, Rgba, SharedString, rgba};
pub use gpuicn::{ThemeMode as UiThemeMode, UiTheme};

/// Built-in shadcn / `gpuicn` presets available in Settings.
const PRESETS: &[(&str, &str)] = &[
    ("pie", "Pie"),
    ("neutral", "Neutral"),
    ("zinc", "Zinc"),
    ("slate", "Slate"),
    ("stone", "Stone"),
];

const ZINC_CSS: &str = r#"
:root {
  --background: #ffffff;
  --foreground: #09090b;
  --card: #ffffff;
  --card-foreground: #09090b;
  --popover: #ffffff;
  --popover-foreground: #09090b;
  --primary: #18181b;
  --primary-foreground: #fafafa;
  --secondary: #f4f4f5;
  --secondary-foreground: #18181b;
  --muted: #f4f4f5;
  --muted-foreground: #71717a;
  --accent: #f4f4f5;
  --accent-foreground: #18181b;
  --border: #e4e4e7;
  --input: #e4e4e7;
  --ring: #a1a1aa;
  --sidebar: #fafafa;
  --sidebar-foreground: #09090b;
  --sidebar-accent: #f4f4f5;
  --sidebar-accent-foreground: #18181b;
  --sidebar-border: #e4e4e7;
}
.dark {
  --background: #09090b;
  --foreground: #fafafa;
  --card: #18181b;
  --card-foreground: #fafafa;
  --popover: #18181b;
  --popover-foreground: #fafafa;
  --primary: #e4e4e7;
  --primary-foreground: #18181b;
  --secondary: #27272a;
  --secondary-foreground: #fafafa;
  --muted: #27272a;
  --muted-foreground: #a1a1aa;
  --accent: #27272a;
  --accent-foreground: #fafafa;
  --border: #27272a;
  --input: #3f3f46;
  --ring: #71717a;
  --sidebar: #18181b;
  --sidebar-foreground: #fafafa;
  --sidebar-accent: #27272a;
  --sidebar-accent-foreground: #fafafa;
  --sidebar-border: #27272a;
}
"#;

const SLATE_CSS: &str = r#"
:root {
  --background: #ffffff;
  --foreground: #020617;
  --card: #ffffff;
  --card-foreground: #020617;
  --popover: #ffffff;
  --popover-foreground: #020617;
  --primary: #0f172a;
  --primary-foreground: #f8fafc;
  --secondary: #f1f5f9;
  --secondary-foreground: #0f172a;
  --muted: #f1f5f9;
  --muted-foreground: #64748b;
  --accent: #f1f5f9;
  --accent-foreground: #0f172a;
  --border: #e2e8f0;
  --input: #e2e8f0;
  --ring: #94a3b8;
  --sidebar: #f8fafc;
  --sidebar-foreground: #020617;
  --sidebar-accent: #f1f5f9;
  --sidebar-accent-foreground: #0f172a;
  --sidebar-border: #e2e8f0;
}
.dark {
  --background: #020617;
  --foreground: #f8fafc;
  --card: #0f172a;
  --card-foreground: #f8fafc;
  --popover: #0f172a;
  --popover-foreground: #f8fafc;
  --primary: #e2e8f0;
  --primary-foreground: #0f172a;
  --secondary: #1e293b;
  --secondary-foreground: #f8fafc;
  --muted: #1e293b;
  --muted-foreground: #94a3b8;
  --accent: #1e293b;
  --accent-foreground: #f8fafc;
  --border: #1e293b;
  --input: #334155;
  --ring: #64748b;
  --sidebar: #0f172a;
  --sidebar-foreground: #f8fafc;
  --sidebar-accent: #1e293b;
  --sidebar-accent-foreground: #f8fafc;
  --sidebar-border: #1e293b;
}
"#;

const STONE_CSS: &str = r#"
:root {
  --background: #ffffff;
  --foreground: #0c0a09;
  --card: #ffffff;
  --card-foreground: #0c0a09;
  --popover: #ffffff;
  --popover-foreground: #0c0a09;
  --primary: #1c1917;
  --primary-foreground: #fafaf9;
  --secondary: #f5f5f4;
  --secondary-foreground: #1c1917;
  --muted: #f5f5f4;
  --muted-foreground: #78716c;
  --accent: #f5f5f4;
  --accent-foreground: #1c1917;
  --border: #e7e5e4;
  --input: #e7e5e4;
  --ring: #a8a29e;
  --sidebar: #fafaf9;
  --sidebar-foreground: #0c0a09;
  --sidebar-accent: #f5f5f4;
  --sidebar-accent-foreground: #1c1917;
  --sidebar-border: #e7e5e4;
}
.dark {
  --background: #0c0a09;
  --foreground: #fafaf9;
  --card: #1c1917;
  --card-foreground: #fafaf9;
  --popover: #1c1917;
  --popover-foreground: #fafaf9;
  --primary: #e7e5e4;
  --primary-foreground: #1c1917;
  --secondary: #292524;
  --secondary-foreground: #fafaf9;
  --muted: #292524;
  --muted-foreground: #a8a29e;
  --accent: #292524;
  --accent-foreground: #fafaf9;
  --border: #292524;
  --input: #44403c;
  --ring: #78716c;
  --sidebar: #1c1917;
  --sidebar-foreground: #fafaf9;
  --sidebar-accent: #292524;
  --sidebar-accent-foreground: #fafaf9;
  --sidebar-border: #292524;
}
"#;

const PIE_CSS: &str = r#"
:root {
  --background: #ffffff;
  --foreground: #1c1c1e;
  --card: #ffffff;
  --card-foreground: #1c1c1e;
  --popover: #ffffff;
  --popover-foreground: #1c1c1e;
  --primary: #1c1c1e;
  --primary-foreground: #ffffff;
  --secondary: #f4f4f5;
  --secondary-foreground: #1c1c1e;
  --muted: #f5f5f7;
  --muted-foreground: #707070;
  --accent: #ececef;
  --accent-foreground: #1c1c1e;
  --info: #007aff;
  --success: #268547;
  --warning: #c97310;
  --destructive: #c9302c;
  --border: #e5e5e5;
  --input: #e5e5e5;
  --ring: #007aff;
  --sidebar: #fafafa;
  --sidebar-foreground: #1c1c1e;
  --sidebar-accent: #ebebed;
  --sidebar-accent-foreground: #1c1c1e;
  --sidebar-border: #ebebeb;
}
.dark {
  --background: #171717;
  --foreground: #ebebf0;
  --card: #222222;
  --card-foreground: #ebebf0;
  --popover: #262626;
  --popover-foreground: #ebebf0;
  --primary: #ebebf0;
  --primary-foreground: #171717;
  --secondary: #262626;
  --secondary-foreground: #ebebf0;
  --muted: #262626;
  --muted-foreground: #9e9e9e;
  --accent: #2c2c2c;
  --accent-foreground: #ebebf0;
  --info: #3b9eff;
  --success: #63b07a;
  --warning: #f0a444;
  --destructive: #f16b68;
  --border: #2e2e2e;
  --input: #363636;
  --ring: #3b9eff;
  --sidebar: #1e1e1e;
  --sidebar-foreground: #ebebf0;
  --sidebar-accent: #2c2c2c;
  --sidebar-accent-foreground: #ebebf0;
  --sidebar-border: #282828;
}
"#;

/// All built-in `gpuicn` palette presets `(id, display_name)`.
pub fn presets() -> impl Iterator<Item = (&'static str, &'static str)> {
    PRESETS.iter().copied()
}

/// Resolves a preset identifier or display name (case-insensitive).
pub fn preset_id(name: &str) -> Option<&'static str> {
    let key = name.trim();
    PRESETS.iter().find_map(|&(id, label)| {
        (id.eq_ignore_ascii_case(key) || label.eq_ignore_ascii_case(key)).then_some(id)
    })
}

/// Display label for a preset identifier.
pub fn preset_label(id: &str) -> &'static str {
    PRESETS
        .iter()
        .find_map(|&(preset, label)| (preset == id).then_some(label))
        .unwrap_or("Pie")
}

/// Builds a pure `gpuicn::UiTheme` for `preset` and `dark`.
pub fn build_ui_theme(preset: &str, dark: bool) -> UiTheme {
    let mode = if dark {
        UiThemeMode::Dark
    } else {
        UiThemeMode::Light
    };
    let css = match preset {
        "zinc" => Some(ZINC_CSS),
        "slate" => Some(SLATE_CSS),
        "stone" => Some(STONE_CSS),
        "neutral" => None,
        _ => Some(PIE_CSS),
    };
    match css.and_then(|src| UiTheme::from_shadcn_css(src, mode).ok()) {
        Some(theme) => theme,
        None if dark => UiTheme::neutral_dark(),
        None => UiTheme::neutral_light(),
    }
}

/// Installs `ui_theme` as the sole application theme for `gpuicn`, `gpui-kit`,
/// and `pi-code` views alike.
pub fn install_ui_theme(cx: &mut App, preset: &str, name: SharedString, ui_theme: UiTheme) {
    let derived = Theme::from_ui_theme_for_preset(preset, name, &ui_theme);
    UiTheme::set(cx, ui_theme);
    cx.set_global(derived);
}

/// Semantic color slots projected directly from [`UiTheme::colors`] and
/// [`UiTheme::control`], plus code syntax colors.
#[derive(Clone)]
pub struct ThemeColors {
    pub title_bar_background: Hsla,
    pub title_bar_inactive_background: Hsla,
    pub panel_background: Hsla,
    pub editor_background: Hsla,
    pub elevated_surface_background: Hsla,
    pub element_background: Hsla,
    pub element_hover: Hsla,
    pub element_active: Hsla,
    pub element_selected: Hsla,
    pub ghost_element_hover: Hsla,
    pub ghost_element_active: Hsla,
    pub ghost_element_selected: Hsla,
    pub border: Hsla,
    pub border_variant: Hsla,
    pub border_focused: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub text_placeholder: Hsla,
    pub text_disabled: Hsla,
    pub text_accent: Hsla,
    pub icon: Hsla,
    pub icon_muted: Hsla,
    pub icon_disabled: Hsla,
    pub icon_accent: Hsla,
    pub error: Hsla,
    pub error_background: Hsla,
    pub warning: Hsla,
    pub warning_background: Hsla,
    pub success: Hsla,
    pub success_background: Hsla,
    pub info: Hsla,
    pub info_background: Hsla,
    /// Behind fenced code in answers.
    pub code_block_background: Hsla,
    /// Right-aligned user message bubble background.
    pub user_bubble: Hsla,
    /// Semantic Markdown rendering tokens (aligned with Pie's `ThemeMarkdownColors`).
    pub markdown: MarkdownColors,
    pub syntax: SyntaxColors,
}

/// Dedicated Markdown semantic colors modeled on Pie's `ThemeMarkdownColors`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkdownColors {
    pub heading: Hsla,
    pub link: Hsla,
    pub inline_code: Hsla,
    pub inline_code_bg: Hsla,
    pub quote: Hsla,
    pub quote_border: Hsla,
    pub hr: Hsla,
    pub list_bullet: Hsla,
    pub code_header_bg: Hsla,
    pub selection_bg: Hsla,
}

impl MarkdownColors {
    /// Pie Default Light markdown tokens (`ThemePalette.swift` + Option C airy links).
    pub fn pie_light() -> Self {
        Self {
            heading: hex(0x1c1c1eff),
            link: hex(0x0969daff),
            inline_code: hex(0x242426ff),
            inline_code_bg: hex(0x000000ff).opacity(0.048),
            quote: hex(0x707070ff),
            quote_border: hex(0xe8e8e8ff),
            hr: hex(0xe8e8e8ff),
            list_bullet: hex(0x1c1c1eff),
            code_header_bg: hex(0x000000ff).opacity(0.032),
            selection_bg: hex(0xb3d6ffff).opacity(0.55),
        }
    }

    /// Pie Default Dark markdown tokens (`ThemePalette.swift` + Option C airy links).
    pub fn pie_dark() -> Self {
        Self {
            heading: hex(0xe8e8ecff),
            link: hex(0x58a6ffff),
            inline_code: hex(0xe4e4e8ff),
            inline_code_bg: hex(0xffffffff).opacity(0.07),
            quote: hex(0x9e9e9eff),
            quote_border: hex(0x2e2e2eff),
            hr: hex(0x2e2e2eff),
            list_bullet: hex(0xe8e8ecff),
            code_header_bg: hex(0xffffffff).opacity(0.04),
            selection_bg: hex(0x264363ff).opacity(0.72),
        }
    }

    fn from_ui_theme(ui: &UiTheme) -> Self {
        let c = ui.colors;
        let dark = ui.mode == UiThemeMode::Dark;
        let fg: Hsla = c.foreground.into();
        let muted: Hsla = c.muted_foreground.into();
        let info: Hsla = c.info.into();
        let border: Hsla = c.border.into();
        Self {
            heading: fg,
            link: info,
            inline_code: fg,
            inline_code_bg: if dark {
                hex(0xffffffff).opacity(0.07)
            } else {
                hex(0x000000ff).opacity(0.048)
            },
            quote: muted,
            quote_border: border,
            hr: if dark { border } else { border.opacity(0.82) },
            list_bullet: fg,
            code_header_bg: if dark {
                hex(0xffffffff).opacity(0.04)
            } else {
                hex(0x000000ff).opacity(0.032)
            },
            selection_bg: info.opacity(0.30),
        }
    }
}

impl ThemeColors {
    pub fn from_ui_theme(ui: &UiTheme) -> Self {
        Self::from_ui_theme_for_preset("neutral", ui)
    }

    pub fn from_ui_theme_for_preset(preset: &str, ui: &UiTheme) -> Self {
        let c = ui.colors;
        let ctl = ui.control();
        let dark = ui.mode == UiThemeMode::Dark;
        let is_pie = preset.eq_ignore_ascii_case("pie");
        let tint_bg = |color: Rgba| -> Hsla {
            let color: Hsla = color.into();
            color.opacity(if dark { 0.16 } else { 0.10 })
        };
        let border: Hsla = if is_pie {
            if dark {
                hex(0xffffffff).opacity(0.10)
            } else {
                hex(0x000000ff).opacity(0.095)
            }
        } else {
            c.border.into()
        };
        let border_variant: Hsla = if is_pie {
            if dark {
                hex(0xffffffff).opacity(0.065)
            } else {
                hex(0x000000ff).opacity(0.06)
            }
        } else if dark {
            border
        } else {
            border.opacity(0.82)
        };
        let accent: Hsla = c.info.into();
        let muted_fg: Hsla = c.muted_foreground.into();
        let fg: Hsla = c.foreground.into();
        let sidebar: Hsla = c.sidebar.into();
        let editor_background: Hsla = c.background.into();
        let code_block_background: Hsla = if is_pie {
            if dark {
                hex(0x1e1e1eff)
            } else {
                hex(0xf6f7f9ff)
            }
        } else if dark {
            c.card.into()
        } else {
            c.muted.into()
        };
        let user_bubble: Hsla = if is_pie {
            if dark {
                hex(0x223953ff)
            } else {
                hex(0xe7f3ffff)
            }
        } else {
            editor_background.blend(accent.opacity(if dark { 0.20 } else { 0.11 }))
        };
        let markdown = if is_pie {
            if dark {
                MarkdownColors::pie_dark()
            } else {
                MarkdownColors::pie_light()
            }
        } else {
            MarkdownColors::from_ui_theme(ui)
        };
        let syntax = if is_pie {
            if dark {
                SyntaxColors::pie_dark()
            } else {
                SyntaxColors::pie_light()
            }
        } else if dark {
            SyntaxColors::github_dark()
        } else {
            SyntaxColors::github_light()
        };
        Self {
            title_bar_background: sidebar,
            title_bar_inactive_background: sidebar,
            panel_background: sidebar,
            editor_background,
            elevated_surface_background: c.card.into(),
            element_background: c.secondary.into(),
            element_hover: c.accent.into(),
            element_active: ctl.pressed.into(),
            element_selected: c.accent.into(),
            ghost_element_hover: ctl.ghost_hover.into(),
            ghost_element_active: ctl.pressed.into(),
            ghost_element_selected: c.accent.into(),
            border,
            border_variant,
            border_focused: c.ring.into(),
            text: fg,
            text_muted: muted_fg,
            text_placeholder: muted_fg.opacity(0.75),
            text_disabled: muted_fg.opacity(0.48),
            text_accent: accent,
            icon: fg,
            icon_muted: muted_fg,
            icon_disabled: muted_fg.opacity(0.48),
            icon_accent: accent,
            error: c.destructive.into(),
            error_background: tint_bg(c.destructive),
            warning: c.warning.into(),
            warning_background: tint_bg(c.warning),
            success: c.success.into(),
            success_background: tint_bg(c.success),
            info: c.info.into(),
            info_background: tint_bg(c.info),
            code_block_background,
            user_bubble,
            markdown,
            syntax,
        }
    }
}

/// Code colors, one per scope group (see `highlight.rs`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntaxColors {
    pub comment: Hsla,
    pub keyword: Hsla,
    pub string: Hsla,
    pub number: Hsla,
    pub function: Hsla,
    pub r#type: Hsla,
    pub constant: Hsla,
    pub operator: Hsla,
    /// `None` keeps the text color.
    pub punctuation: Option<Hsla>,
    pub property: Hsla,
    pub tag: Hsla,
    pub attribute: Hsla,
}

impl SyntaxColors {
    #[allow(clippy::too_many_arguments)]
    const fn palette(
        comment: u32,
        keyword: u32,
        string: u32,
        number: u32,
        function: u32,
        r#type: u32,
        constant: u32,
        operator: u32,
        punctuation: Option<u32>,
        property: u32,
        tag: u32,
        attribute: u32,
    ) -> [Option<u32>; 12] {
        [
            Some(comment),
            Some(keyword),
            Some(string),
            Some(number),
            Some(function),
            Some(r#type),
            Some(constant),
            Some(operator),
            punctuation,
            Some(property),
            Some(tag),
            Some(attribute),
        ]
    }

    fn from_palette(palette: [Option<u32>; 12]) -> Self {
        let color = |index: usize| hex((palette[index].unwrap_or(0) << 8) | 0xff);
        Self {
            comment: color(0),
            keyword: color(1),
            string: color(2),
            number: color(3),
            function: color(4),
            r#type: color(5),
            constant: color(6),
            operator: color(7),
            punctuation: palette[8].map(|value| hex((value << 8) | 0xff)),
            property: color(9),
            tag: color(10),
            attribute: color(11),
        }
    }

    /// Pie Default Dark syntax palette (`ThemePalette.swift` + `transcript.css`).
    pub fn pie_dark() -> Self {
        Self::from_palette(Self::palette(
            0x7f8c98, 0xfc5fa3, 0xfc6a5d, 0xd0bf69, 0x67b7a4, 0x9ef1dd, 0xd0bf69, 0xfc5fa3, None,
            0xa167e6, 0x9ef1dd, 0xa167e6,
        ))
    }

    /// Pie Default Light syntax palette (`ThemePalette.swift` + `transcript.css`).
    pub fn pie_light() -> Self {
        Self::from_palette(Self::palette(
            0x6a737d, 0x9b2393, 0xc41a16, 0x1c00cf, 0x326d74, 0x0b4f79, 0x1c00cf, 0x9b2393, None,
            0x5c2699, 0x0b4f79, 0x5c2699,
        ))
    }

    /// GitHub Dark Default.
    pub fn github_dark() -> Self {
        Self::from_palette(Self::palette(
            0x8b949e, 0xff7b72, 0xa5d6ff, 0x79c0ff, 0xd2a8ff, 0xffa657, 0x79c0ff, 0xff7b72, None,
            0x79c0ff, 0x7ee787, 0x79c0ff,
        ))
    }

    /// GitHub Light Default.
    pub fn github_light() -> Self {
        Self::from_palette(Self::palette(
            0x6e7781, 0xcf222e, 0x0a3069, 0x0550ae, 0x8250df, 0x953800, 0x0550ae, 0xcf222e, None,
            0x0550ae, 0x116329, 0x0550ae,
        ))
    }
}

pub struct Theme {
    pub name: SharedString,
    pub mode: UiThemeMode,
    pub colors: ThemeColors,
}

impl Global for Theme {}

impl Theme {
    pub fn from_ui_theme(name: SharedString, ui: &UiTheme) -> Self {
        Self::from_ui_theme_for_preset("neutral", name, ui)
    }

    pub fn from_ui_theme_for_preset(preset: &str, name: SharedString, ui: &UiTheme) -> Self {
        Self {
            name,
            mode: ui.mode,
            colors: ThemeColors::from_ui_theme_for_preset(preset, ui),
        }
    }

    /// Default dark theme fixture for unit tests.
    #[cfg(test)]
    pub fn dark_default() -> Self {
        let ui = build_ui_theme("pie", true);
        Self::from_ui_theme_for_preset("pie", SharedString::new_static("Pie Dark"), &ui)
    }

    /// True when the active `gpuicn::UiTheme` is dark.
    pub fn is_dark(&self) -> bool {
        self.mode == UiThemeMode::Dark
    }

    /// Background color for right-aligned user message bubbles.
    pub fn user_bubble(&self) -> Hsla {
        self.colors.user_bubble
    }
}

pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
    fn ui_theme(&self) -> &UiTheme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }

    fn ui_theme(&self) -> &UiTheme {
        UiTheme::read(self)
    }
}

/// Semantic text and icon colors projected from the active `UiTheme`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Color {
    #[default]
    Default,
    Muted,
    Placeholder,
    Disabled,
    Accent,
    Error,
    Warning,
    Success,
}

impl Color {
    pub fn text(self, cx: &App) -> Hsla {
        let colors = &cx.theme().colors;
        match self {
            Color::Default => colors.text,
            Color::Muted => colors.text_muted,
            Color::Placeholder => colors.text_placeholder,
            Color::Disabled => colors.text_disabled,
            Color::Accent => colors.text_accent,
            Color::Error => colors.error,
            Color::Warning => colors.warning,
            Color::Success => colors.success,
        }
    }

    pub fn icon(self, cx: &App) -> Hsla {
        let colors = &cx.theme().colors;
        match self {
            Color::Default => colors.icon,
            Color::Muted => colors.icon_muted,
            Color::Placeholder | Color::Disabled => colors.icon_disabled,
            Color::Accent => colors.icon_accent,
            _ => self.text(cx),
        }
    }
}

fn hex(value: u32) -> Hsla {
    rgba(value).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gpuicn_preset_builds_clean_light_and_dark_themes() {
        for (id, label) in presets() {
            assert_eq!(preset_id(id), Some(id));
            assert_eq!(preset_id(label), Some(id));

            let light = build_ui_theme(id, false);
            assert_eq!(light.mode, UiThemeMode::Light, "{id} light mode");
            let light_theme = Theme::from_ui_theme_for_preset(id, label.into(), &light);
            assert!(!light_theme.is_dark());

            let dark = build_ui_theme(id, true);
            assert_eq!(dark.mode, UiThemeMode::Dark, "{id} dark mode");
            let dark_theme = Theme::from_ui_theme_for_preset(id, label.into(), &dark);
            assert!(dark_theme.is_dark());
        }
    }

    #[test]
    fn pie_preset_uses_pie_page_markdown_and_syntax_palettes() {
        let light_ui = build_ui_theme("pie", false);
        let light = Theme::from_ui_theme_for_preset("pie", "Pie Light".into(), &light_ui);
        assert_eq!(light.colors.code_block_background, hex(0xf6f7f9ff));
        assert_eq!(light.user_bubble(), hex(0xe7f3ffff));
        assert_eq!(light.colors.markdown, MarkdownColors::pie_light());
        assert_eq!(light.colors.syntax, SyntaxColors::pie_light());

        let dark_ui = build_ui_theme("pie", true);
        let dark = Theme::from_ui_theme_for_preset("pie", "Pie Dark".into(), &dark_ui);
        assert_eq!(dark.colors.code_block_background, hex(0x1e1e1eff));
        assert_eq!(dark.user_bubble(), hex(0x223953ff));
        assert_eq!(dark.colors.markdown, MarkdownColors::pie_dark());
        assert_eq!(dark.colors.syntax, SyntaxColors::pie_dark());
    }
}
