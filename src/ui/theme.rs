//! Single application theme backed directly by `gpuicn::UiTheme`.
//!
//! `gpuicn::UiTheme` is the sole theme source of truth: calling
//! [`install_ui_theme`] updates `gpuicn`, `gpui-kit` / `gpui-component` /
//! `gpui-base`, and derives [`Theme`] from those exact tokens so every view
//! across `pi-code` stays 100% palette-consistent without a dual-theme bridge.

use std::path::{Path, PathBuf};

use gpui::{App, Global, Hsla, Rgba, SharedString, rgba};
pub use gpuicn::{ThemeMode as UiThemeMode, UiTheme};
use serde_json::{Map, Value};

/// Six-swatch preview colors used by the Appearance preset gallery and the
/// sidebar theme quick-switcher popover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemePreviewSwatches {
    pub background: u32,
    pub surface: u32,
    pub accent: u32,
    pub foreground: u32,
    pub user_bubble: u32,
    pub keyword: u32,
    pub string: u32,
}

/// Metadata for a built-in dual-track theme preset.
#[derive(Clone, Copy)]
pub struct ThemePresetMeta {
    pub id: &'static str,
    pub label: &'static str,
    pub subtitle: fn() -> String,
    pub light: ThemePreviewSwatches,
    pub dark: ThemePreviewSwatches,
}

#[derive(Clone, Copy)]
struct PieModeSpec {
    background: u32,
    surface: u32,
    accent: u32,
    foreground: u32,
    user_bubble: u32,
    selection_bg: u32,
    diff_added: u32,
    diff_removed: u32,
    heading: u32,
    link: u32,
    inline_code: u32,
    inline_code_bg: u32,
    quote: u32,
    quote_border: u32,
    hr: u32,
    list_bullet: u32,
    keyword: u32,
    r#type: u32,
    string: u32,
    number: u32,
    comment: u32,
    function: u32,
    attribute: u32,
}

impl PieModeSpec {
    const fn swatches(&self) -> ThemePreviewSwatches {
        ThemePreviewSwatches {
            background: self.background,
            surface: self.surface,
            accent: self.accent,
            foreground: self.foreground,
            user_bubble: self.user_bubble,
            keyword: self.keyword,
            string: self.string,
        }
    }
}

#[derive(Clone, Copy)]
struct PiePresetSpec {
    id: &'static str,
    light: PieModeSpec,
    dark: PieModeSpec,
}

const PIE_SPECS: &[PiePresetSpec] = &[
    PiePresetSpec {
        id: "pie",
        light: PieModeSpec {
            background: 0xFFFFFF,
            surface: 0xFAFAFA,
            accent: 0x007AFF,
            foreground: 0x1C1C1E,
            user_bubble: 0xE7F3FF,
            selection_bg: 0xB3D6FF,
            diff_added: 0x268547,
            diff_removed: 0xB83338,
            heading: 0x1C1C1E,
            link: 0x0969DA,
            inline_code: 0x242426,
            inline_code_bg: 0xF1F1F1,
            quote: 0x707070,
            quote_border: 0xE8E8E8,
            hr: 0xE8E8E8,
            list_bullet: 0x1C1C1E,
            keyword: 0x9B2393,
            r#type: 0x0B4F79,
            string: 0xC41A16,
            number: 0x1C00CF,
            comment: 0x6A737D,
            function: 0x326D74,
            attribute: 0x5C2699,
        },
        dark: PieModeSpec {
            background: 0x171717,
            surface: 0x1E1E1E,
            accent: 0x3B9EFF,
            foreground: 0xEBEBF0,
            user_bubble: 0x223953,
            selection_bg: 0x264363,
            diff_added: 0x63B07A,
            diff_removed: 0xCC666B,
            heading: 0xE8E8EC,
            link: 0x58A6FF,
            inline_code: 0xE4E4E8,
            inline_code_bg: 0x2A2A2A,
            quote: 0x9E9E9E,
            quote_border: 0x2E2E2E,
            hr: 0x2E2E2E,
            list_bullet: 0xE8E8EC,
            keyword: 0xFC5FA3,
            r#type: 0x9EF1DD,
            string: 0xFC6A5D,
            number: 0xD0BF69,
            comment: 0x7F8C98,
            function: 0x67B7A4,
            attribute: 0xA167E6,
        },
    },
    PiePresetSpec {
        id: "pure-black",
        light: PieModeSpec {
            background: 0xFFFFFF,
            surface: 0xF5F5F7,
            accent: 0x0066FF,
            foreground: 0x0F1115,
            user_bubble: 0xE6F0FF,
            selection_bg: 0xCFE2FF,
            diff_added: 0x15803D,
            diff_removed: 0xDC2626,
            heading: 0x000000,
            link: 0x0066FF,
            inline_code: 0xA626A4,
            inline_code_bg: 0xF0F2F5,
            quote: 0x525866,
            quote_border: 0xCBD0D8,
            hr: 0xE0E3E8,
            list_bullet: 0x8A909E,
            keyword: 0x9B2393,
            r#type: 0x0B4F79,
            string: 0xC41A16,
            number: 0x1C00CF,
            comment: 0x6A737D,
            function: 0x2B6CB0,
            attribute: 0x5C2699,
        },
        dark: PieModeSpec {
            background: 0x000000,
            surface: 0x0E0E10,
            accent: 0x58A6FF,
            foreground: 0xF2F4F8,
            user_bubble: 0x152236,
            selection_bg: 0x1B2B45,
            diff_added: 0x56D364,
            diff_removed: 0xF85149,
            heading: 0xFFFFFF,
            link: 0x58A6FF,
            inline_code: 0x79C0FF,
            inline_code_bg: 0x161B22,
            quote: 0x9CA3AF,
            quote_border: 0x30363D,
            hr: 0x262B32,
            list_bullet: 0x6E7681,
            keyword: 0xFF7B72,
            r#type: 0x79C0FF,
            string: 0xA5D6FF,
            number: 0xD2A8FF,
            comment: 0x8B949E,
            function: 0xD2A8FF,
            attribute: 0xFFA657,
        },
    },
    PiePresetSpec {
        id: "vesper",
        light: PieModeSpec {
            background: 0xFCFBF8,
            surface: 0xF3F0EA,
            accent: 0xB45309,
            foreground: 0x1C1917,
            user_bubble: 0xF5ECE0,
            selection_bg: 0xEAE4DA,
            diff_added: 0x0F766E,
            diff_removed: 0xC8333A,
            heading: 0x0C0A09,
            link: 0x0F766E,
            inline_code: 0xB45309,
            inline_code_bg: 0xF0EAE0,
            quote: 0x57534E,
            quote_border: 0xC6BEB2,
            hr: 0xDDD7CC,
            list_bullet: 0x8C857B,
            keyword: 0xB45309,
            r#type: 0x1C1917,
            string: 0x0F766E,
            number: 0x9A3412,
            comment: 0x78716C,
            function: 0xA16207,
            attribute: 0x7E22CE,
        },
        dark: PieModeSpec {
            background: 0x101010,
            surface: 0x171717,
            accent: 0xFFC799,
            foreground: 0xEAEAEA,
            user_bubble: 0x241F1A,
            selection_bg: 0x2A2724,
            diff_added: 0x99FFE4,
            diff_removed: 0xFF8080,
            heading: 0xFFFFFF,
            link: 0x99FFE4,
            inline_code: 0xFFC799,
            inline_code_bg: 0x22201D,
            quote: 0x9C9C9C,
            quote_border: 0x525252,
            hr: 0x525252,
            list_bullet: 0x737373,
            keyword: 0xFFC799,
            r#type: 0xFFFFFF,
            string: 0x99FFE4,
            number: 0xFFC799,
            comment: 0x737373,
            function: 0xFFE0B5,
            attribute: 0xD4A8FF,
        },
    },
    PiePresetSpec {
        id: "forge",
        light: PieModeSpec {
            background: 0xF7F4EE,
            surface: 0xEFEAE0,
            accent: 0xB3451C,
            foreground: 0x1D1E20,
            user_bubble: 0xF1E6DC,
            selection_bg: 0xE2EAF0,
            diff_added: 0x1B6F50,
            diff_removed: 0xBD2E36,
            heading: 0x111214,
            link: 0x256F9C,
            inline_code: 0x9E3C16,
            inline_code_bg: 0xE9E2D4,
            quote: 0x5C5E64,
            quote_border: 0xBCB7AC,
            hr: 0xBCB7AC,
            list_bullet: 0x9A958B,
            keyword: 0xB3451C,
            r#type: 0x945A14,
            string: 0x247044,
            number: 0x99600B,
            comment: 0x7D7F86,
            function: 0x256F9C,
            attribute: 0x6B4C9A,
        },
        dark: PieModeSpec {
            background: 0x121316,
            surface: 0x181A1F,
            accent: 0xF28C57,
            foreground: 0xE8E6E1,
            user_bubble: 0x25201E,
            selection_bg: 0x222933,
            diff_added: 0x5CC99B,
            diff_removed: 0xEE6D6B,
            heading: 0xF6F4EF,
            link: 0x62B2DB,
            inline_code: 0xF5BC69,
            inline_code_bg: 0x242122,
            quote: 0x90949E,
            quote_border: 0x41454F,
            hr: 0x41454F,
            list_bullet: 0x525763,
            keyword: 0xF28C57,
            r#type: 0xF5BC69,
            string: 0x7FD6AB,
            number: 0xF4B742,
            comment: 0x666B76,
            function: 0x62B2DB,
            attribute: 0xB58AE0,
        },
    },
    PiePresetSpec {
        id: "rust",
        light: PieModeSpec {
            background: 0xEFECE4,
            surface: 0xE4DFD4,
            accent: 0xB7410E,
            foreground: 0x2A2623,
            user_bubble: 0xE8DDD1,
            selection_bg: 0xDFD7C8,
            diff_added: 0x246B40,
            diff_removed: 0xB5282C,
            heading: 0x1C1816,
            link: 0x226285,
            inline_code: 0x8F3112,
            inline_code_bg: 0xDFD8CA,
            quote: 0x5D554E,
            quote_border: 0xB7AFA2,
            hr: 0xB7AFA2,
            list_bullet: 0x948B7E,
            keyword: 0xA3370C,
            r#type: 0x8C5408,
            string: 0x246B40,
            number: 0x9C4416,
            comment: 0x7A7168,
            function: 0x226285,
            attribute: 0x8C5408,
        },
        dark: PieModeSpec {
            background: 0x151312,
            surface: 0x1C1917,
            accent: 0xEC6F3C,
            foreground: 0xE6DFD5,
            user_bubble: 0x261D18,
            selection_bg: 0x2A231F,
            diff_added: 0x74CF84,
            diff_removed: 0xEF6660,
            heading: 0xF5EFE6,
            link: 0x67B8A8,
            inline_code: 0xDEA584,
            inline_code_bg: 0x27201C,
            quote: 0x968D84,
            quote_border: 0x47403B,
            hr: 0x47403B,
            list_bullet: 0x5C544D,
            keyword: 0xEC6F3C,
            r#type: 0xEAB563,
            string: 0x88CC8A,
            number: 0xF09A6E,
            comment: 0x6E665E,
            function: 0xDEA584,
            attribute: 0xEAB563,
        },
    },
    PiePresetSpec {
        id: "ink",
        light: PieModeSpec {
            background: 0xFFFCF0,
            surface: 0xF2F0E5,
            accent: 0x205EA6,
            foreground: 0x181715,
            user_bubble: 0xF4EBE1,
            selection_bg: 0xE2EAF2,
            diff_added: 0x24837B,
            diff_removed: 0xAF3029,
            heading: 0x100F0F,
            link: 0x205EA6,
            inline_code: 0x9A3412,
            inline_code_bg: 0xECE8DC,
            quote: 0x575550,
            quote_border: 0xA39F96,
            hr: 0xA39F96,
            list_bullet: 0x78756E,
            keyword: 0x205EA6,
            r#type: 0x9A3412,
            string: 0x66800B,
            number: 0xBC5215,
            comment: 0x78756E,
            function: 0x5E409D,
            attribute: 0xBC5215,
        },
        dark: PieModeSpec {
            background: 0x131516,
            surface: 0x191C1E,
            accent: 0x6EC4B8,
            foreground: 0xE6E4DD,
            user_bubble: 0x24211C,
            selection_bg: 0x1E2A29,
            diff_added: 0x78C78E,
            diff_removed: 0xE06D6E,
            heading: 0xF3F1EB,
            link: 0x7BB5DC,
            inline_code: 0x85D6CA,
            inline_code_bg: 0x1F2728,
            quote: 0x8F9693,
            quote_border: 0x414946,
            hr: 0x414946,
            list_bullet: 0x505956,
            keyword: 0xE0A96D,
            r#type: 0xD8C79A,
            string: 0x8FD19E,
            number: 0xE0A96D,
            comment: 0x656D6A,
            function: 0x6EC4B8,
            attribute: 0xD8C79A,
        },
    },
    PiePresetSpec {
        id: "geist",
        light: PieModeSpec {
            background: 0xFFFFFF,
            surface: 0xFAFAFA,
            accent: 0x0070F3,
            foreground: 0x171717,
            user_bubble: 0xEBF5FF,
            selection_bg: 0xDCEBFF,
            diff_added: 0x1A7F37,
            diff_removed: 0xE5484D,
            heading: 0x000000,
            link: 0x0070F3,
            inline_code: 0x0062D6,
            inline_code_bg: 0xF0F4F8,
            quote: 0x666666,
            quote_border: 0xD4D4D8,
            hr: 0xE4E4E7,
            list_bullet: 0x8F8F98,
            keyword: 0x0070F3,
            r#type: 0x171717,
            string: 0x0E8A5F,
            number: 0x0062D6,
            comment: 0x71717A,
            function: 0x7928CA,
            attribute: 0x7928CA,
        },
        dark: PieModeSpec {
            background: 0x0A0A0A,
            surface: 0x141416,
            accent: 0x52A8FF,
            foreground: 0xEDEDED,
            user_bubble: 0x151E2C,
            selection_bg: 0x1C2433,
            diff_added: 0x45D483,
            diff_removed: 0xFF6166,
            heading: 0xFFFFFF,
            link: 0x52A8FF,
            inline_code: 0x79C0FF,
            inline_code_bg: 0x1B212B,
            quote: 0xA1A1AA,
            quote_border: 0x52525B,
            hr: 0x52525B,
            list_bullet: 0x71717A,
            keyword: 0x52A8FF,
            r#type: 0xFFFFFF,
            string: 0x6EE7B7,
            number: 0x79C0FF,
            comment: 0x71717A,
            function: 0xC4B5FD,
            attribute: 0xC4B5FD,
        },
    },
    PiePresetSpec {
        id: "ayu",
        light: PieModeSpec {
            background: 0xFAFAFA,
            surface: 0xF3F4F5,
            accent: 0xD97706,
            foreground: 0x3D424D,
            user_bubble: 0xFBF0E4,
            selection_bg: 0xE4EEF7,
            diff_added: 0x3D8B27,
            diff_removed: 0xC93B42,
            heading: 0x1F2430,
            link: 0x2574A9,
            inline_code: 0xD95C00,
            inline_code_bg: 0xEFECE6,
            quote: 0x6C7680,
            quote_border: 0xD2D6DC,
            hr: 0xE1E4E8,
            list_bullet: 0x939CA6,
            keyword: 0xD95C00,
            r#type: 0x2574A9,
            string: 0x5B8C1B,
            number: 0x8246BF,
            comment: 0x828C99,
            function: 0xC27810,
            attribute: 0xB85124,
        },
        dark: PieModeSpec {
            background: 0x0F1419,
            surface: 0x151B22,
            accent: 0xFFB454,
            foreground: 0xD0D7DE,
            user_bubble: 0x211D18,
            selection_bg: 0x1D2836,
            diff_added: 0xAAD94C,
            diff_removed: 0xF07178,
            heading: 0xF3F4F5,
            link: 0x59C2FF,
            inline_code: 0xFF8F40,
            inline_code_bg: 0x1D242D,
            quote: 0x828E9B,
            quote_border: 0x323C48,
            hr: 0x323C48,
            list_bullet: 0x4A5564,
            keyword: 0xFF8F40,
            r#type: 0x59C2FF,
            string: 0xAAD94C,
            number: 0xD2A6FF,
            comment: 0x636E7B,
            function: 0xFFB454,
            attribute: 0xF29668,
        },
    },
    PiePresetSpec {
        id: "tokyo-night",
        light: PieModeSpec {
            background: 0xF7F8FC,
            surface: 0xECEFF8,
            accent: 0x2E7DE9,
            foreground: 0x24283B,
            user_bubble: 0xE2ECFE,
            selection_bg: 0xD6E2F9,
            diff_added: 0x248A5A,
            diff_removed: 0xC93652,
            heading: 0x2E5BBF,
            link: 0x0F7A94,
            inline_code: 0x117A65,
            inline_code_bg: 0xE8EDF7,
            quote: 0x616885,
            quote_border: 0xBAC2DC,
            hr: 0xD2D8EA,
            list_bullet: 0x8A92AE,
            keyword: 0x7847BD,
            r#type: 0x0F7A94,
            string: 0x487A2B,
            number: 0xB15C00,
            comment: 0x7A8299,
            function: 0x2E5BBF,
            attribute: 0x9A6B16,
        },
        dark: PieModeSpec {
            background: 0x1A1B26,
            surface: 0x16161E,
            accent: 0x7DCFFF,
            foreground: 0xD5DDF8,
            user_bubble: 0x232A42,
            selection_bg: 0x283457,
            diff_added: 0x9ECE6A,
            diff_removed: 0xF7768E,
            heading: 0x7AA2F7,
            link: 0x7DCFFF,
            inline_code: 0x73DACA,
            inline_code_bg: 0x252A40,
            quote: 0x9AA5CE,
            quote_border: 0x565F89,
            hr: 0x565F89,
            list_bullet: 0x565F89,
            keyword: 0xBB9AF7,
            r#type: 0x2AC3DE,
            string: 0x9ECE6A,
            number: 0xFF9E64,
            comment: 0x6F7BB6,
            function: 0x7AA2F7,
            attribute: 0xE0AF68,
        },
    },
    PiePresetSpec {
        id: "catppuccin",
        light: PieModeSpec {
            background: 0xEFF1F5,
            surface: 0xE6E9EF,
            accent: 0x8839EF,
            foreground: 0x4C4F69,
            user_bubble: 0xE3DBF8,
            selection_bg: 0xD8DFEE,
            diff_added: 0x40A02B,
            diff_removed: 0xD20F39,
            heading: 0x1E66F5,
            link: 0x04A5E5,
            inline_code: 0x179299,
            inline_code_bg: 0xE3E7F0,
            quote: 0x6C6F85,
            quote_border: 0xACB0BE,
            hr: 0xCCD0DA,
            list_bullet: 0x8C8FA1,
            keyword: 0x8839EF,
            r#type: 0xDF8E1D,
            string: 0x40A02B,
            number: 0xFE640B,
            comment: 0x7C7F93,
            function: 0x1E66F5,
            attribute: 0x179299,
        },
        dark: PieModeSpec {
            background: 0x1E1E2E,
            surface: 0x181825,
            accent: 0xCBA6F7,
            foreground: 0xDCE3FA,
            user_bubble: 0x282D46,
            selection_bg: 0x313244,
            diff_added: 0xA6E3A1,
            diff_removed: 0xF38BA8,
            heading: 0xB4BEFE,
            link: 0x89DCEB,
            inline_code: 0x94E2D5,
            inline_code_bg: 0x2C2D40,
            quote: 0xA6ADC8,
            quote_border: 0x6C7086,
            hr: 0x6C7086,
            list_bullet: 0x6C7086,
            keyword: 0xCBA6F7,
            r#type: 0xF9E2AF,
            string: 0xA6E3A1,
            number: 0xFAB387,
            comment: 0x7F849C,
            function: 0x89B4FA,
            attribute: 0x94E2D5,
        },
    },
    PiePresetSpec {
        id: "emerald",
        light: PieModeSpec {
            background: 0xF6FAF8,
            surface: 0xEBF3EE,
            accent: 0x059669,
            foreground: 0x162620,
            user_bubble: 0xDFF3EA,
            selection_bg: 0xD4ECE2,
            diff_added: 0x059669,
            diff_removed: 0xDC2626,
            heading: 0x064E3B,
            link: 0x0284C7,
            inline_code: 0x047857,
            inline_code_bg: 0xE3F0EA,
            quote: 0x4B6359,
            quote_border: 0xB4CBC0,
            hr: 0xCFE0D8,
            list_bullet: 0x749184,
            keyword: 0x059669,
            r#type: 0x0284C7,
            string: 0x15803D,
            number: 0xB45309,
            comment: 0x6E847A,
            function: 0x0369A1,
            attribute: 0x0D9488,
        },
        dark: PieModeSpec {
            background: 0x111614,
            surface: 0x171D1A,
            accent: 0x3ECF8E,
            foreground: 0xE6EEE9,
            user_bubble: 0x172620,
            selection_bg: 0x1C2B24,
            diff_added: 0x3ECF8E,
            diff_removed: 0xF87171,
            heading: 0xD1FAE5,
            link: 0x7DD3FC,
            inline_code: 0x6EE7B7,
            inline_code_bg: 0x1B2922,
            quote: 0x94A89E,
            quote_border: 0x4C5E56,
            hr: 0x4C5E56,
            list_bullet: 0x6C8077,
            keyword: 0x3ECF8E,
            r#type: 0x93C5FD,
            string: 0xA7F3D0,
            number: 0xFCD34D,
            comment: 0x6C8077,
            function: 0x7DD3FC,
            attribute: 0xA7F3D0,
        },
    },
];

fn sub_pie() -> String {
    t!("settings-preset-pie-sub")
}
fn sub_pure_black() -> String {
    t!("settings-preset-pure-black-sub")
}
fn sub_vesper() -> String {
    t!("settings-preset-vesper-sub")
}
fn sub_forge() -> String {
    t!("settings-preset-forge-sub")
}
fn sub_rust() -> String {
    t!("settings-preset-rust-sub")
}
fn sub_ink() -> String {
    t!("settings-preset-ink-sub")
}
fn sub_geist() -> String {
    t!("settings-preset-geist-sub")
}
fn sub_ayu() -> String {
    t!("settings-preset-ayu-sub")
}
fn sub_tokyo_night() -> String {
    t!("settings-preset-tokyo-night-sub")
}
fn sub_catppuccin() -> String {
    t!("settings-preset-catppuccin-sub")
}
fn sub_emerald() -> String {
    t!("settings-preset-emerald-sub")
}

/// The 11 built-in dual-track presets surfaced in Appearance & the theme popover.
const PRESET_METAS: &[ThemePresetMeta] = &[
    ThemePresetMeta {
        id: "pie",
        label: "Pie",
        subtitle: sub_pie,
        light: PIE_SPECS[0].light.swatches(),
        dark: PIE_SPECS[0].dark.swatches(),
    },
    ThemePresetMeta {
        id: "pure-black",
        label: "Pure Black",
        subtitle: sub_pure_black,
        light: PIE_SPECS[1].light.swatches(),
        dark: PIE_SPECS[1].dark.swatches(),
    },
    ThemePresetMeta {
        id: "vesper",
        label: "Vesper",
        subtitle: sub_vesper,
        light: PIE_SPECS[2].light.swatches(),
        dark: PIE_SPECS[2].dark.swatches(),
    },
    ThemePresetMeta {
        id: "forge",
        label: "Forge",
        subtitle: sub_forge,
        light: PIE_SPECS[3].light.swatches(),
        dark: PIE_SPECS[3].dark.swatches(),
    },
    ThemePresetMeta {
        id: "rust",
        label: "Rust",
        subtitle: sub_rust,
        light: PIE_SPECS[4].light.swatches(),
        dark: PIE_SPECS[4].dark.swatches(),
    },
    ThemePresetMeta {
        id: "ink",
        label: "Ink",
        subtitle: sub_ink,
        light: PIE_SPECS[5].light.swatches(),
        dark: PIE_SPECS[5].dark.swatches(),
    },
    ThemePresetMeta {
        id: "geist",
        label: "Geist",
        subtitle: sub_geist,
        light: PIE_SPECS[6].light.swatches(),
        dark: PIE_SPECS[6].dark.swatches(),
    },
    ThemePresetMeta {
        id: "ayu",
        label: "Ayu",
        subtitle: sub_ayu,
        light: PIE_SPECS[7].light.swatches(),
        dark: PIE_SPECS[7].dark.swatches(),
    },
    ThemePresetMeta {
        id: "tokyo-night",
        label: "Tokyo Night",
        subtitle: sub_tokyo_night,
        light: PIE_SPECS[8].light.swatches(),
        dark: PIE_SPECS[8].dark.swatches(),
    },
    ThemePresetMeta {
        id: "catppuccin",
        label: "Catppuccin",
        subtitle: sub_catppuccin,
        light: PIE_SPECS[9].light.swatches(),
        dark: PIE_SPECS[9].dark.swatches(),
    },
    ThemePresetMeta {
        id: "emerald",
        label: "Emerald",
        subtitle: sub_emerald,
        light: PIE_SPECS[10].light.swatches(),
        dark: PIE_SPECS[10].dark.swatches(),
    },
];

/// Legacy shadcn presets kept for backward compatibility in `settings.json`.
const LEGACY_PRESETS: &[(&str, &str)] = &[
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

/// All 11 built-in dual-track Pie presets with swatch previews and localized subtitles.
pub fn preset_metas() -> &'static [ThemePresetMeta] {
    PRESET_METAS
}

/// All built-in palette presets `(id, display_name)` shown in Settings.
pub fn presets() -> impl Iterator<Item = (&'static str, &'static str)> {
    PRESET_METAS.iter().map(|meta| (meta.id, meta.label))
}

/// Resolves a preset identifier or display name (case-insensitive), including
/// legacy shadcn presets (`neutral`, `zinc`, `slate`, `stone`).
pub fn preset_id(name: &str) -> Option<&'static str> {
    let key = name.trim();
    PRESET_METAS
        .iter()
        .find_map(|meta| {
            (meta.id.eq_ignore_ascii_case(key) || meta.label.eq_ignore_ascii_case(key))
                .then_some(meta.id)
        })
        .or_else(|| {
            LEGACY_PRESETS.iter().find_map(|&(id, label)| {
                (id.eq_ignore_ascii_case(key) || label.eq_ignore_ascii_case(key)).then_some(id)
            })
        })
}

/// Display label for a preset identifier.
pub fn preset_label(id: &str) -> &'static str {
    PRESET_METAS
        .iter()
        .find_map(|meta| (meta.id == id).then_some(meta.label))
        .or_else(|| {
            LEGACY_PRESETS
                .iter()
                .find_map(|&(preset, label)| (preset == id).then_some(label))
        })
        .unwrap_or("Pie")
}

fn pie_preset_spec(preset: &str) -> Option<&'static PiePresetSpec> {
    PIE_SPECS
        .iter()
        .find(|spec| spec.id.eq_ignore_ascii_case(preset))
}

fn css_for_pie_spec(spec: &PiePresetSpec) -> String {
    let block = |m: &PieModeSpec, warning: u32| {
        format!(
            "  --background: #{:06x};\n\
             \x20 --foreground: #{:06x};\n\
             \x20 --card: #{:06x};\n\
             \x20 --card-foreground: #{:06x};\n\
             \x20 --popover: #{:06x};\n\
             \x20 --popover-foreground: #{:06x};\n\
             \x20 --primary: #{:06x};\n\
             \x20 --primary-foreground: #{:06x};\n\
             \x20 --secondary: #{:06x};\n\
             \x20 --secondary-foreground: #{:06x};\n\
             \x20 --muted: #{:06x};\n\
             \x20 --muted-foreground: #{:06x};\n\
             \x20 --accent: #{:06x};\n\
             \x20 --accent-foreground: #{:06x};\n\
             \x20 --info: #{:06x};\n\
             \x20 --success: #{:06x};\n\
             \x20 --warning: #{:06x};\n\
             \x20 --destructive: #{:06x};\n\
             \x20 --border: #{:06x};\n\
             \x20 --input: #{:06x};\n\
             \x20 --ring: #{:06x};\n\
             \x20 --sidebar: #{:06x};\n\
             \x20 --sidebar-foreground: #{:06x};\n\
             \x20 --sidebar-accent: #{:06x};\n\
             \x20 --sidebar-accent-foreground: #{:06x};\n\
             \x20 --sidebar-border: #{:06x};\n",
            m.background,
            m.foreground,
            m.surface,
            m.foreground,
            m.surface,
            m.foreground,
            m.foreground,
            m.background,
            m.inline_code_bg,
            m.foreground,
            m.surface,
            m.quote,
            m.inline_code_bg,
            m.foreground,
            m.accent,
            m.diff_added,
            warning,
            m.diff_removed,
            m.hr,
            m.quote_border,
            m.accent,
            m.surface,
            m.foreground,
            m.inline_code_bg,
            m.foreground,
            m.hr,
        )
    };
    format!(
        ":root {{\n{}}}\n.dark {{\n{}}}\n",
        block(&spec.light, 0xc97310),
        block(&spec.dark, 0xf0a444)
    )
}

/// Builds a pure `gpuicn::UiTheme` for `preset` and `dark`.
pub fn build_ui_theme(preset: &str, dark: bool) -> UiTheme {
    let mode = if dark {
        UiThemeMode::Dark
    } else {
        UiThemeMode::Light
    };
    match preset {
        "pie" => UiTheme::from_shadcn_css(PIE_CSS, mode).unwrap_or_else(|_| {
            if dark {
                UiTheme::neutral_dark()
            } else {
                UiTheme::neutral_light()
            }
        }),
        "zinc" => UiTheme::from_shadcn_css(ZINC_CSS, mode).unwrap_or_else(|_| {
            if dark {
                UiTheme::neutral_dark()
            } else {
                UiTheme::neutral_light()
            }
        }),
        "slate" => UiTheme::from_shadcn_css(SLATE_CSS, mode).unwrap_or_else(|_| {
            if dark {
                UiTheme::neutral_dark()
            } else {
                UiTheme::neutral_light()
            }
        }),
        "stone" => UiTheme::from_shadcn_css(STONE_CSS, mode).unwrap_or_else(|_| {
            if dark {
                UiTheme::neutral_dark()
            } else {
                UiTheme::neutral_light()
            }
        }),
        "neutral" => {
            if dark {
                UiTheme::neutral_dark()
            } else {
                UiTheme::neutral_light()
            }
        }
        other => {
            if let Some(spec) = pie_preset_spec(other) {
                let css = css_for_pie_spec(spec);
                UiTheme::from_shadcn_css(&css, mode).unwrap_or_else(|_| {
                    if dark {
                        UiTheme::neutral_dark()
                    } else {
                        UiTheme::neutral_light()
                    }
                })
            } else {
                UiTheme::from_shadcn_css(PIE_CSS, mode).unwrap_or_else(|_| {
                    if dark {
                        UiTheme::neutral_dark()
                    } else {
                        UiTheme::neutral_light()
                    }
                })
            }
        }
    }
}

/// Installs `ui_theme` as the sole application theme for `gpuicn`, `gpui-kit`,
/// and `pi-code` views alike.
pub fn install_ui_theme(cx: &mut App, preset: &str, name: SharedString, ui_theme: UiTheme) {
    let derived = Theme::from_ui_theme_for_preset(preset, name, &ui_theme);
    UiTheme::set(cx, ui_theme);
    cx.set_global(derived);
}

/// All 26 Pie semantic color override slots for a single track (Light or Dark).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeModeOverrides {
    pub background: Option<u32>,
    pub surface: Option<u32>,
    pub accent: Option<u32>,
    pub foreground: Option<u32>,
    pub user_bubble: Option<u32>,
    pub diff_added: Option<u32>,
    pub diff_removed: Option<u32>,
    pub md_heading: Option<u32>,
    pub md_link: Option<u32>,
    pub md_code: Option<u32>,
    pub md_code_bg: Option<u32>,
    pub md_quote: Option<u32>,
    pub md_quote_border: Option<u32>,
    pub md_hr: Option<u32>,
    pub md_list_bullet: Option<u32>,
    pub syntax_keyword: Option<u32>,
    pub syntax_type: Option<u32>,
    pub syntax_string: Option<u32>,
    pub syntax_number: Option<u32>,
    pub syntax_comment: Option<u32>,
    pub syntax_function: Option<u32>,
    pub syntax_attribute: Option<u32>,
    pub syntax_variable: Option<u32>,
    pub terminal_background: Option<u32>,
    pub terminal_foreground: Option<u32>,
    pub terminal_cursor: Option<u32>,
}

impl ThemeModeOverrides {
    pub fn is_empty(&self) -> bool {
        self.background.is_none()
            && self.surface.is_none()
            && self.accent.is_none()
            && self.foreground.is_none()
            && self.user_bubble.is_none()
            && self.diff_added.is_none()
            && self.diff_removed.is_none()
            && self.md_heading.is_none()
            && self.md_link.is_none()
            && self.md_code.is_none()
            && self.md_code_bg.is_none()
            && self.md_quote.is_none()
            && self.md_quote_border.is_none()
            && self.md_hr.is_none()
            && self.md_list_bullet.is_none()
            && self.syntax_keyword.is_none()
            && self.syntax_type.is_none()
            && self.syntax_string.is_none()
            && self.syntax_number.is_none()
            && self.syntax_comment.is_none()
            && self.syntax_function.is_none()
            && self.syntax_attribute.is_none()
            && self.syntax_variable.is_none()
            && self.terminal_background.is_none()
            && self.terminal_foreground.is_none()
            && self.terminal_cursor.is_none()
    }

    pub fn get(&self, key: &str) -> Option<u32> {
        match key {
            "background" => self.background,
            "surface" => self.surface,
            "accent" => self.accent,
            "foreground" => self.foreground,
            "userBubble" => self.user_bubble,
            "diffAdded" => self.diff_added,
            "diffRemoved" => self.diff_removed,
            "mdHeading" => self.md_heading,
            "mdLink" => self.md_link,
            "mdCode" => self.md_code,
            "mdCodeBg" => self.md_code_bg,
            "mdQuote" => self.md_quote,
            "mdQuoteBorder" => self.md_quote_border,
            "mdHr" => self.md_hr,
            "mdListBullet" => self.md_list_bullet,
            "syntaxKeyword" => self.syntax_keyword,
            "syntaxType" => self.syntax_type,
            "syntaxString" => self.syntax_string,
            "syntaxNumber" => self.syntax_number,
            "syntaxComment" => self.syntax_comment,
            "syntaxFunction" => self.syntax_function,
            "syntaxAttribute" => self.syntax_attribute,
            "syntaxVariable" => self.syntax_variable,
            "terminalBackground" => self.terminal_background,
            "terminalForeground" => self.terminal_foreground,
            "terminalCursor" => self.terminal_cursor,
            _ => None,
        }
    }

    pub fn set(&mut self, key: &str, value: Option<u32>) {
        match key {
            "background" => self.background = value,
            "surface" => self.surface = value,
            "accent" => self.accent = value,
            "foreground" => self.foreground = value,
            "userBubble" => self.user_bubble = value,
            "diffAdded" => self.diff_added = value,
            "diffRemoved" => self.diff_removed = value,
            "mdHeading" => self.md_heading = value,
            "mdLink" => self.md_link = value,
            "mdCode" => self.md_code = value,
            "mdCodeBg" => self.md_code_bg = value,
            "mdQuote" => self.md_quote = value,
            "mdQuoteBorder" => self.md_quote_border = value,
            "mdHr" => self.md_hr = value,
            "mdListBullet" => self.md_list_bullet = value,
            "syntaxKeyword" => self.syntax_keyword = value,
            "syntaxType" => self.syntax_type = value,
            "syntaxString" => self.syntax_string = value,
            "syntaxNumber" => self.syntax_number = value,
            "syntaxComment" => self.syntax_comment = value,
            "syntaxFunction" => self.syntax_function = value,
            "syntaxAttribute" => self.syntax_attribute = value,
            "syntaxVariable" => self.syntax_variable = value,
            "terminalBackground" => self.terminal_background = value,
            "terminalForeground" => self.terminal_foreground = value,
            "terminalCursor" => self.terminal_cursor = value,
            _ => {}
        }
    }

    pub fn from_palette(p: &ResolvedStudioPalette) -> Self {
        Self {
            background: Some(p.background),
            surface: Some(p.surface),
            accent: Some(p.accent),
            foreground: Some(p.foreground),
            user_bubble: Some(p.user_bubble),
            diff_added: Some(p.diff_added),
            diff_removed: Some(p.diff_removed),
            md_heading: Some(p.md_heading),
            md_link: Some(p.md_link),
            md_code: Some(p.md_code),
            md_code_bg: Some(p.md_code_bg),
            md_quote: Some(p.md_quote),
            md_quote_border: Some(p.md_quote_border),
            md_hr: Some(p.md_hr),
            md_list_bullet: Some(p.md_list_bullet),
            syntax_keyword: Some(p.syntax_keyword),
            syntax_type: Some(p.syntax_type),
            syntax_string: Some(p.syntax_string),
            syntax_number: Some(p.syntax_number),
            syntax_comment: Some(p.syntax_comment),
            syntax_function: Some(p.syntax_function),
            syntax_attribute: Some(p.syntax_attribute),
            syntax_variable: Some(p.syntax_variable),
            terminal_background: Some(p.terminal_background),
            terminal_foreground: Some(p.terminal_foreground),
            terminal_cursor: Some(p.terminal_cursor),
        }
    }

    pub fn from_json(value: &Value) -> Self {
        let Some(obj) = value.as_object() else {
            return Self::default();
        };
        let mut out = Self::default();
        for key in PIE_THEME_TOKEN_KEYS {
            if let Some(raw) = obj.get(key).and_then(Value::as_str)
                && let Some(rgb) = parse_hex_rgb(raw)
            {
                out.set(key, Some(rgb));
            }
        }
        out
    }

    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        for key in PIE_THEME_TOKEN_KEYS {
            if let Some(rgb) = self.get(key) {
                map.insert(key.to_string(), Value::String(format_hex_rgb(rgb)));
            }
        }
        Value::Object(map)
    }
}

pub const PIE_THEME_TOKEN_KEYS: [&str; 26] = [
    "background",
    "surface",
    "accent",
    "foreground",
    "userBubble",
    "diffAdded",
    "diffRemoved",
    "mdHeading",
    "mdLink",
    "mdCode",
    "mdCodeBg",
    "mdQuote",
    "mdQuoteBorder",
    "mdHr",
    "mdListBullet",
    "syntaxKeyword",
    "syntaxType",
    "syntaxString",
    "syntaxNumber",
    "syntaxComment",
    "syntaxFunction",
    "syntaxAttribute",
    "syntaxVariable",
    "terminalBackground",
    "terminalForeground",
    "terminalCursor",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeOverrides {
    pub light: ThemeModeOverrides,
    pub dark: ThemeModeOverrides,
}

impl ThemeOverrides {
    pub fn is_empty(&self) -> bool {
        self.light.is_empty() && self.dark.is_empty()
    }

    pub fn track(&self, dark: bool) -> &ThemeModeOverrides {
        if dark { &self.dark } else { &self.light }
    }

    pub fn track_mut(&mut self, dark: bool) -> &mut ThemeModeOverrides {
        if dark { &mut self.dark } else { &mut self.light }
    }

    pub fn from_json(value: &Value) -> Self {
        let Some(obj) = value.as_object() else {
            return Self::default();
        };
        Self {
            light: obj
                .get("light")
                .map(ThemeModeOverrides::from_json)
                .unwrap_or_default(),
            dark: obj
                .get("dark")
                .map(ThemeModeOverrides::from_json)
                .unwrap_or_default(),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        if !self.light.is_empty() {
            map.insert("light".into(), self.light.to_json());
        }
        if !self.dark.is_empty() {
            map.insert("dark".into(), self.dark.to_json());
        }
        Value::Object(map)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportedPieTheme {
    pub name: String,
    pub light: ThemeModeOverrides,
    pub dark: ThemeModeOverrides,
}

impl ExportedPieTheme {
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let obj = value
            .as_object()
            .ok_or_else(|| "theme file must contain a top-level JSON object".to_string())?;
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .ok_or_else(|| "theme file must contain a non-empty \"name\" field".to_string())?
            .to_string();
        let light = obj
            .get("light")
            .map(ThemeModeOverrides::from_json)
            .unwrap_or_default();
        let dark = obj
            .get("dark")
            .map(ThemeModeOverrides::from_json)
            .unwrap_or_default();
        Ok(Self { name, light, dark })
    }

    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        map.insert("name".into(), Value::String(self.name.clone()));
        map.insert("light".into(), self.light.to_json());
        map.insert("dark".into(), self.dark.to_json());
        Value::Object(map)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedStudioPalette {
    pub background: u32,
    pub surface: u32,
    pub accent: u32,
    pub foreground: u32,
    pub user_bubble: u32,
    pub selection_bg: u32,
    pub diff_added: u32,
    pub diff_removed: u32,
    pub md_heading: u32,
    pub md_link: u32,
    pub md_code: u32,
    pub md_code_bg: u32,
    pub md_quote: u32,
    pub md_quote_border: u32,
    pub md_hr: u32,
    pub md_list_bullet: u32,
    pub syntax_keyword: u32,
    pub syntax_type: u32,
    pub syntax_string: u32,
    pub syntax_number: u32,
    pub syntax_comment: u32,
    pub syntax_function: u32,
    pub syntax_attribute: u32,
    pub syntax_variable: u32,
    pub terminal_background: u32,
    pub terminal_foreground: u32,
    pub terminal_cursor: u32,
}

impl ResolvedStudioPalette {
    pub fn get(&self, key: &str) -> u32 {
        match key {
            "background" => self.background,
            "surface" => self.surface,
            "accent" => self.accent,
            "foreground" => self.foreground,
            "userBubble" => self.user_bubble,
            "diffAdded" => self.diff_added,
            "diffRemoved" => self.diff_removed,
            "mdHeading" => self.md_heading,
            "mdLink" => self.md_link,
            "mdCode" => self.md_code,
            "mdCodeBg" => self.md_code_bg,
            "mdQuote" => self.md_quote,
            "mdQuoteBorder" => self.md_quote_border,
            "mdHr" => self.md_hr,
            "mdListBullet" => self.md_list_bullet,
            "syntaxKeyword" => self.syntax_keyword,
            "syntaxType" => self.syntax_type,
            "syntaxString" => self.syntax_string,
            "syntaxNumber" => self.syntax_number,
            "syntaxComment" => self.syntax_comment,
            "syntaxFunction" => self.syntax_function,
            "syntaxAttribute" => self.syntax_attribute,
            "syntaxVariable" => self.syntax_variable,
            "terminalBackground" => self.terminal_background,
            "terminalForeground" => self.terminal_foreground,
            "terminalCursor" => self.terminal_cursor,
            _ => self.foreground,
        }
    }

    fn apply_overrides(&mut self, ov: &ThemeModeOverrides) {
        if let Some(v) = ov.background {
            self.background = v;
        }
        if let Some(v) = ov.surface {
            self.surface = v;
        }
        if let Some(v) = ov.accent {
            self.accent = v;
        }
        if let Some(v) = ov.foreground {
            self.foreground = v;
        }
        if let Some(v) = ov.user_bubble {
            self.user_bubble = v;
        }
        if let Some(v) = ov.diff_added {
            self.diff_added = v;
        }
        if let Some(v) = ov.diff_removed {
            self.diff_removed = v;
        }
        if let Some(v) = ov.md_heading {
            self.md_heading = v;
        }
        if let Some(v) = ov.md_link {
            self.md_link = v;
        }
        if let Some(v) = ov.md_code {
            self.md_code = v;
        }
        if let Some(v) = ov.md_code_bg {
            self.md_code_bg = v;
        }
        if let Some(v) = ov.md_quote {
            self.md_quote = v;
        }
        if let Some(v) = ov.md_quote_border {
            self.md_quote_border = v;
        }
        if let Some(v) = ov.md_hr {
            self.md_hr = v;
        }
        if let Some(v) = ov.md_list_bullet {
            self.md_list_bullet = v;
        }
        if let Some(v) = ov.syntax_keyword {
            self.syntax_keyword = v;
        }
        if let Some(v) = ov.syntax_type {
            self.syntax_type = v;
        }
        if let Some(v) = ov.syntax_string {
            self.syntax_string = v;
        }
        if let Some(v) = ov.syntax_number {
            self.syntax_number = v;
        }
        if let Some(v) = ov.syntax_comment {
            self.syntax_comment = v;
        }
        if let Some(v) = ov.syntax_function {
            self.syntax_function = v;
        }
        if let Some(v) = ov.syntax_attribute {
            self.syntax_attribute = v;
        }
        if let Some(v) = ov.syntax_variable {
            self.syntax_variable = v;
        }
        if let Some(v) = ov.terminal_background {
            self.terminal_background = v;
        }
        if let Some(v) = ov.terminal_foreground {
            self.terminal_foreground = v;
        }
        if let Some(v) = ov.terminal_cursor {
            self.terminal_cursor = v;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WcagDiagnostic {
    pub fg_bg_ratio: f64,
    pub accent_bg_ratio: f64,
    pub fg_passes_aa: bool,
    pub accent_passes_aa: bool,
    pub polarity_inverted: bool,
}

/// Parses `#rrggbb`, `rrggbb`, `#rgb`, or `rgb` into a 24-bit `0x00RRGGBB` integer.
pub fn parse_hex_rgb(raw: &str) -> Option<u32> {
    let trimmed = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    match trimmed.len() {
        6 => u32::from_str_radix(trimmed, 16).ok(),
        3 => {
            let mut bytes = [0u8; 6];
            for (i, ch) in trimmed.as_bytes().iter().enumerate() {
                if !ch.is_ascii_hexdigit() {
                    return None;
                }
                bytes[i * 2] = *ch;
                bytes[i * 2 + 1] = *ch;
            }
            let expanded = std::str::from_utf8(&bytes).ok()?;
            u32::from_str_radix(expanded, 16).ok()
        }
        _ => None,
    }
}

pub fn format_hex_rgb(rgb: u32) -> String {
    format!("#{:06x}", rgb & 0x00ff_ffff)
}

fn srgb_channel_linear(byte: u8) -> f64 {
    let s = f64::from(byte) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(rgb: u32) -> f64 {
    let r = ((rgb >> 16) & 0xff) as u8;
    let g = ((rgb >> 8) & 0xff) as u8;
    let b = (rgb & 0xff) as u8;
    0.2126 * srgb_channel_linear(r)
        + 0.7152 * srgb_channel_linear(g)
        + 0.0722 * srgb_channel_linear(b)
}

/// WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
pub fn wcag_contrast_ratio(fg: u32, bg: u32) -> f64 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn diagnose_palette_accessibility(
    palette: &ResolvedStudioPalette,
    is_dark_track: bool,
) -> WcagDiagnostic {
    let fg_bg_ratio = wcag_contrast_ratio(palette.foreground, palette.background);
    let accent_bg_ratio = wcag_contrast_ratio(palette.accent, palette.background);
    let bg_lum = relative_luminance(palette.background);
    let polarity_inverted = if is_dark_track {
        bg_lum > 0.5
    } else {
        bg_lum < 0.5
    };
    WcagDiagnostic {
        fg_bg_ratio,
        accent_bg_ratio,
        fg_passes_aa: fg_bg_ratio >= 4.5,
        accent_passes_aa: accent_bg_ratio >= 4.5,
        polarity_inverted,
    }
}

fn rgba_to_rgb_u32(c: Rgba) -> u32 {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 16) | (g << 8) | b
}

fn palette_from_pie_spec(m: &PieModeSpec) -> ResolvedStudioPalette {
    ResolvedStudioPalette {
        background: m.background,
        surface: m.surface,
        accent: m.accent,
        foreground: m.foreground,
        user_bubble: m.user_bubble,
        selection_bg: m.selection_bg,
        diff_added: m.diff_added,
        diff_removed: m.diff_removed,
        md_heading: m.heading,
        md_link: m.link,
        md_code: m.inline_code,
        md_code_bg: m.inline_code_bg,
        md_quote: m.quote,
        md_quote_border: m.quote_border,
        md_hr: m.hr,
        md_list_bullet: m.list_bullet,
        syntax_keyword: m.keyword,
        syntax_type: m.r#type,
        syntax_string: m.string,
        syntax_number: m.number,
        syntax_comment: m.comment,
        syntax_function: m.function,
        syntax_attribute: m.attribute,
        syntax_variable: m.foreground,
        terminal_background: m.background,
        terminal_foreground: m.foreground,
        terminal_cursor: m.accent,
    }
}

pub fn resolve_studio_palette(
    preset: &str,
    custom: Option<&ExportedPieTheme>,
    overrides: &ThemeOverrides,
    dark: bool,
) -> ResolvedStudioPalette {
    let mut palette = if let Some(spec) = pie_preset_spec(preset) {
        palette_from_pie_spec(if dark { &spec.dark } else { &spec.light })
    } else {
        let ui = build_ui_theme(preset, dark);
        let c = ui.colors;
        let base_spec = if dark {
            &PIE_SPECS[0].dark
        } else {
            &PIE_SPECS[0].light
        };
        let mut pal = palette_from_pie_spec(base_spec);
        pal.background = rgba_to_rgb_u32(c.background);
        pal.surface = rgba_to_rgb_u32(c.sidebar);
        pal.accent = rgba_to_rgb_u32(c.info);
        pal.foreground = rgba_to_rgb_u32(c.foreground);
        pal.diff_added = rgba_to_rgb_u32(c.success);
        pal.diff_removed = rgba_to_rgb_u32(c.destructive);
        pal.md_heading = pal.foreground;
        pal.md_link = pal.accent;
        pal.md_quote = rgba_to_rgb_u32(c.muted_foreground);
        pal.md_quote_border = rgba_to_rgb_u32(c.border);
        pal.md_hr = rgba_to_rgb_u32(c.border);
        pal.terminal_background = pal.background;
        pal.terminal_foreground = pal.foreground;
        pal.terminal_cursor = pal.accent;
        pal
    };

    if let Some(theme) = custom {
        palette.apply_overrides(if dark { &theme.dark } else { &theme.light });
    }
    palette.apply_overrides(overrides.track(dark));
    palette
}

fn css_for_studio_palettes(light: &ResolvedStudioPalette, dark: &ResolvedStudioPalette) -> String {
    let block = |m: &ResolvedStudioPalette, warning: u32| {
        format!(
            "  --background: #{:06x};\n\
             \x20 --foreground: #{:06x};\n\
             \x20 --card: #{:06x};\n\
             \x20 --card-foreground: #{:06x};\n\
             \x20 --popover: #{:06x};\n\
             \x20 --popover-foreground: #{:06x};\n\
             \x20 --primary: #{:06x};\n\
             \x20 --primary-foreground: #{:06x};\n\
             \x20 --secondary: #{:06x};\n\
             \x20 --secondary-foreground: #{:06x};\n\
             \x20 --muted: #{:06x};\n\
             \x20 --muted-foreground: #{:06x};\n\
             \x20 --accent: #{:06x};\n\
             \x20 --accent-foreground: #{:06x};\n\
             \x20 --info: #{:06x};\n\
             \x20 --success: #{:06x};\n\
             \x20 --warning: #{:06x};\n\
             \x20 --destructive: #{:06x};\n\
             \x20 --border: #{:06x};\n\
             \x20 --input: #{:06x};\n\
             \x20 --ring: #{:06x};\n\
             \x20 --sidebar: #{:06x};\n\
             \x20 --sidebar-foreground: #{:06x};\n\
             \x20 --sidebar-accent: #{:06x};\n\
             \x20 --sidebar-accent-foreground: #{:06x};\n\
             \x20 --sidebar-border: #{:06x};\n",
            m.background,
            m.foreground,
            m.surface,
            m.foreground,
            m.surface,
            m.foreground,
            m.foreground,
            m.background,
            m.md_code_bg,
            m.foreground,
            m.surface,
            m.md_quote,
            m.md_code_bg,
            m.foreground,
            m.accent,
            m.diff_added,
            warning,
            m.diff_removed,
            m.md_hr,
            m.md_quote_border,
            m.accent,
            m.surface,
            m.foreground,
            m.md_code_bg,
            m.foreground,
            m.md_hr,
        )
    };
    format!(
        ":root {{\n{}}}\n.dark {{\n{}}}\n",
        block(light, 0xc97310),
        block(dark, 0xf0a444)
    )
}

pub fn build_ui_theme_with_overrides(
    preset: &str,
    custom: Option<&ExportedPieTheme>,
    overrides: &ThemeOverrides,
    dark: bool,
) -> UiTheme {
    if custom.is_none() && overrides.track(dark).is_empty() {
        return build_ui_theme(preset, dark);
    }
    let light_pal = resolve_studio_palette(preset, custom, overrides, false);
    let dark_pal = resolve_studio_palette(preset, custom, overrides, true);
    let css = css_for_studio_palettes(&light_pal, &dark_pal);
    let mode = if dark {
        UiThemeMode::Dark
    } else {
        UiThemeMode::Light
    };
    UiTheme::from_shadcn_css(&css, mode).unwrap_or_else(|_| build_ui_theme(preset, dark))
}

pub fn install_ui_theme_with_overrides(
    cx: &mut App,
    preset: &str,
    custom: Option<&ExportedPieTheme>,
    overrides: &ThemeOverrides,
    dark: bool,
    name: SharedString,
    ui_theme: UiTheme,
) {
    let derived =
        Theme::from_ui_theme_with_overrides(preset, custom, overrides, dark, name, &ui_theme);
    UiTheme::set(cx, ui_theme);
    cx.set_global(derived);
}

pub fn themes_directory() -> Option<PathBuf> {
    crate::sessions::app_data_directory().map(|dir| dir.join("themes"))
}

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut hash = 0x811c_9dc5_u32;
    for &b in bytes {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

pub fn slugify_theme_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut slug = String::new();
    let mut prev_dash = true;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    let mut out = slug.trim_matches('-').to_string();
    if out.len() > 64 {
        out.truncate(64);
        while out.ends_with('-') {
            out.pop();
        }
    }
    if out.is_empty() {
        // Pure non-ASCII (e.g. CJK) theme names get a deterministic ASCII slug
        // so Save never rejects them and distinct Imports never collide.
        format!("theme-{:08x}", fnv1a_32(trimmed.as_bytes()))
    } else {
        out
    }
}

fn validate_theme_slug(slug: &str) -> Result<String, String> {
    let clean = slug.trim();
    if clean.is_empty()
        || clean.len() > 64
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("invalid custom theme slug '{slug}'"));
    }
    Ok(clean.to_string())
}

fn custom_theme_path(slug: &str) -> Result<PathBuf, String> {
    let valid = validate_theme_slug(slug)?;
    let dir = themes_directory().ok_or_else(|| "app data directory unavailable".to_string())?;
    Ok(dir.join(format!("{valid}.pie-theme.json")))
}

pub fn list_custom_themes() -> Vec<(String, ExportedPieTheme)> {
    let Some(dir) = themes_directory() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(slug) = file_name.strip_suffix(".pie-theme.json") else {
            continue;
        };
        if validate_theme_slug(slug).is_err() {
            continue;
        }
        if let Ok(theme) = load_custom_theme_from_path(&path) {
            out.push((slug.to_string(), theme));
        }
    }
    out.sort_by(|a, b| {
        a.1.name
            .to_ascii_lowercase()
            .cmp(&b.1.name.to_ascii_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    out
}

pub fn load_custom_theme(slug: &str) -> Option<ExportedPieTheme> {
    let path = custom_theme_path(slug).ok()?;
    load_custom_theme_from_path(&path).ok()
}

pub fn save_custom_theme(slug: &str, theme: &ExportedPieTheme) -> Result<PathBuf, String> {
    let path = custom_theme_path(slug)?;
    export_custom_theme_to_path(&path, theme)?;
    Ok(path)
}

pub fn delete_custom_theme(slug: &str) -> Result<(), String> {
    let path = custom_theme_path(slug)?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("delete {}: {err}", path.display())),
    }
}

pub fn load_custom_theme_from_path(path: &Path) -> Result<ExportedPieTheme, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|err| format!("read {}: {err}", path.display()))?;
    let clean = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let value: Value = serde_json::from_str(clean)
        .map_err(|err| format!("parse {}: {err}", path.display()))?;
    ExportedPieTheme::from_json(&value)
}

pub fn export_custom_theme_to_path(path: &Path, theme: &ExportedPieTheme) -> Result<(), String> {
    let Value::Object(map) = theme.to_json() else {
        return Err("exported theme must serialize to a JSON object".to_string());
    };
    crate::pi_config::lock::overwrite_json_object_file(path, &map)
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
    pub terminal_background: Hsla,
    pub terminal_foreground: Hsla,
    pub terminal_cursor: Hsla,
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
        let custom_spec = (!is_pie)
            .then(|| pie_preset_spec(preset))
            .flatten()
            .map(|spec| if dark { &spec.dark } else { &spec.light });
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
        } else if let Some(spec) = custom_spec {
            rgb(spec.surface)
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
        } else if let Some(spec) = custom_spec {
            rgb(spec.user_bubble)
        } else {
            editor_background.blend(accent.opacity(if dark { 0.20 } else { 0.11 }))
        };
        let markdown = if is_pie {
            if dark {
                MarkdownColors::pie_dark()
            } else {
                MarkdownColors::pie_light()
            }
        } else if let Some(spec) = custom_spec {
            MarkdownColors {
                heading: rgb(spec.heading),
                link: rgb(spec.link),
                inline_code: rgb(spec.inline_code),
                inline_code_bg: rgb(spec.inline_code_bg),
                quote: rgb(spec.quote),
                quote_border: rgb(spec.quote_border),
                hr: rgb(spec.hr),
                list_bullet: rgb(spec.list_bullet),
                code_header_bg: if dark {
                    hex(0xffffffff).opacity(0.04)
                } else {
                    hex(0x000000ff).opacity(0.032)
                },
                selection_bg: rgb(spec.selection_bg).opacity(if dark { 0.72 } else { 0.55 }),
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
        } else if let Some(spec) = custom_spec {
            SyntaxColors::from_palette(SyntaxColors::palette(
                spec.comment,
                spec.keyword,
                spec.string,
                spec.number,
                spec.function,
                spec.r#type,
                spec.number,
                spec.keyword,
                None,
                spec.attribute,
                spec.r#type,
                spec.attribute,
            ))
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
            terminal_background: editor_background,
            terminal_foreground: fg,
            terminal_cursor: accent,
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

    pub fn from_ui_theme_with_overrides(
        preset: &str,
        custom: Option<&ExportedPieTheme>,
        overrides: &ThemeOverrides,
        dark: bool,
        name: SharedString,
        ui: &UiTheme,
    ) -> Self {
        let mut derived = Self::from_ui_theme_for_preset(preset, name, ui);
        if custom.is_none() && overrides.track(dark).is_empty() {
            return derived;
        }
        let pal = resolve_studio_palette(preset, custom, overrides, dark);
        derived.colors.code_block_background = rgb(pal.surface);
        derived.colors.user_bubble = rgb(pal.user_bubble);
        derived.colors.terminal_background = rgb(pal.terminal_background);
        derived.colors.terminal_foreground = rgb(pal.terminal_foreground);
        derived.colors.terminal_cursor = rgb(pal.terminal_cursor);
        derived.colors.markdown = MarkdownColors {
            heading: rgb(pal.md_heading),
            link: rgb(pal.md_link),
            inline_code: rgb(pal.md_code),
            inline_code_bg: rgb(pal.md_code_bg),
            quote: rgb(pal.md_quote),
            quote_border: rgb(pal.md_quote_border),
            hr: rgb(pal.md_hr),
            list_bullet: rgb(pal.md_list_bullet),
            code_header_bg: if dark {
                hex(0xffffffff).opacity(0.04)
            } else {
                hex(0x000000ff).opacity(0.032)
            },
            selection_bg: rgb(pal.selection_bg).opacity(if dark { 0.72 } else { 0.55 }),
        };
        let variable_overridden = custom
            .and_then(|c| if dark { c.dark.syntax_variable } else { c.light.syntax_variable })
            .or_else(|| overrides.track(dark).syntax_variable)
            .is_some();
        let property_color = if variable_overridden {
            pal.syntax_variable
        } else {
            pal.syntax_attribute
        };
        derived.colors.syntax = SyntaxColors::from_palette(SyntaxColors::palette(
            pal.syntax_comment,
            pal.syntax_keyword,
            pal.syntax_string,
            pal.syntax_number,
            pal.syntax_function,
            pal.syntax_type,
            pal.syntax_number,
            pal.syntax_keyword,
            None,
            property_color,
            pal.syntax_type,
            pal.syntax_attribute,
        ));
        derived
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

fn rgb(value: u32) -> Hsla {
    hex((value << 8) | 0xff)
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

    #[test]
    fn all_eleven_pie_presets_build_light_and_dark_themes() {
        let metas = preset_metas();
        assert_eq!(metas.len(), 11);
        let ids: Vec<&str> = metas.iter().map(|m| m.id).collect();
        assert_eq!(
            ids,
            vec![
                "pie",
                "pure-black",
                "vesper",
                "forge",
                "rust",
                "ink",
                "geist",
                "ayu",
                "tokyo-night",
                "catppuccin",
                "emerald",
            ]
        );
        for meta in metas {
            assert_eq!(preset_id(meta.id), Some(meta.id));
            assert_eq!(preset_id(meta.label), Some(meta.id));
            assert_eq!(preset_label(meta.id), meta.label);
            assert!(
                !(meta.subtitle)().trim().is_empty(),
                "{} subtitle should not be empty",
                meta.id
            );
            let light_ui = build_ui_theme(meta.id, false);
            assert_eq!(light_ui.mode, UiThemeMode::Light);
            let light = Theme::from_ui_theme_for_preset(meta.id, meta.label.into(), &light_ui);
            assert!(!light.is_dark());
            assert_eq!(
                light.user_bubble(),
                hex((meta.light.user_bubble << 8) | 0xff),
                "{} light user_bubble",
                meta.id
            );

            let dark_ui = build_ui_theme(meta.id, true);
            assert_eq!(dark_ui.mode, UiThemeMode::Dark);
            let dark = Theme::from_ui_theme_for_preset(meta.id, meta.label.into(), &dark_ui);
            assert!(dark.is_dark());
            assert_eq!(
                dark.user_bubble(),
                hex((meta.dark.user_bubble << 8) | 0xff),
                "{} dark user_bubble",
                meta.id
            );
        }

        let pure_black_meta = metas.iter().find(|m| m.id == "pure-black").unwrap();
        assert_eq!(pure_black_meta.dark.background, 0x000000);
        let pure_black_dark_ui = build_ui_theme("pure-black", true);
        let pure_black_dark =
            Theme::from_ui_theme_for_preset("pure-black", "Pure Black Dark".into(), &pure_black_dark_ui);
        assert_eq!(pure_black_dark.colors.editor_background, hex(0x000000ff));

        for legacy in ["neutral", "zinc", "slate", "stone"] {
            assert_eq!(preset_id(legacy), Some(legacy));
            assert_eq!(build_ui_theme(legacy, false).mode, UiThemeMode::Light);
            assert_eq!(build_ui_theme(legacy, true).mode, UiThemeMode::Dark);
        }
    }

    #[test]
    fn wcag_contrast_and_polarity_diagnostics_match_spec() {
        assert!((wcag_contrast_ratio(0x000000, 0xFFFFFF) - 21.0).abs() < 0.01);
        assert!((wcag_contrast_ratio(0x3B9EFF, 0x3B9EFF) - 1.0).abs() < 0.01);

        let mut bad_dark = resolve_studio_palette("pie", None, &ThemeOverrides::default(), true);
        bad_dark.background = 0xFFFFFF; // inverted on dark track
        bad_dark.foreground = 0xDDDDDD; // low contrast < 4.5
        let diag = diagnose_palette_accessibility(&bad_dark, true);
        assert!(!diag.fg_passes_aa);
        assert!(diag.polarity_inverted);

        let good_light = resolve_studio_palette("pie", None, &ThemeOverrides::default(), false);
        let good_diag = diagnose_palette_accessibility(&good_light, false);
        assert!(good_diag.fg_passes_aa);
        assert!(!good_diag.polarity_inverted);
    }

    #[test]
    fn exported_pie_theme_round_trips_all_26_camel_case_tokens_and_overrides_apply() {
        let full_track = ThemeModeOverrides {
            background: Some(0x111111),
            surface: Some(0x222222),
            accent: Some(0x3366FF),
            foreground: Some(0xEEEEEE),
            user_bubble: Some(0x1A2B3C),
            diff_added: Some(0x22AA44),
            diff_removed: Some(0xCC3344),
            md_heading: Some(0xFFFFFF),
            md_link: Some(0x4488FF),
            md_code: Some(0xFFAA44),
            md_code_bg: Some(0x181818),
            md_quote: Some(0x999999),
            md_quote_border: Some(0x444444),
            md_hr: Some(0x333333),
            md_list_bullet: Some(0xBBBBBB),
            syntax_keyword: Some(0xFF55AA),
            syntax_type: Some(0x55FFCC),
            syntax_string: Some(0xAAEE66),
            syntax_number: Some(0xFFCC44),
            syntax_comment: Some(0x778899),
            syntax_function: Some(0x66BBFF),
            syntax_attribute: Some(0xBB88FF),
            syntax_variable: Some(0xEE9977),
            terminal_background: Some(0x0D0D0D),
            terminal_foreground: Some(0xF0F0F0),
            terminal_cursor: Some(0x3366FF),
        };

        let exported = ExportedPieTheme {
            name: "Studio Test".into(),
            light: ThemeModeOverrides {
                accent: Some(0x0055CC),
                ..ThemeModeOverrides::default()
            },
            dark: full_track.clone(),
        };

        let json = exported.to_json();
        let dark_obj = json["dark"].as_object().expect("dark object");
        for key in [
            "background",
            "surface",
            "accent",
            "foreground",
            "userBubble",
            "diffAdded",
            "diffRemoved",
            "mdHeading",
            "mdLink",
            "mdCode",
            "mdCodeBg",
            "mdQuote",
            "mdQuoteBorder",
            "mdHr",
            "mdListBullet",
            "syntaxKeyword",
            "syntaxType",
            "syntaxString",
            "syntaxNumber",
            "syntaxComment",
            "syntaxFunction",
            "syntaxAttribute",
            "syntaxVariable",
            "terminalBackground",
            "terminalForeground",
            "terminalCursor",
        ] {
            assert!(
                dark_obj.contains_key(key),
                "missing Pie camelCase key {key}"
            );
        }

        let parsed = ExportedPieTheme::from_json(&json).unwrap();
        assert_eq!(parsed, exported);

        let overrides = ThemeOverrides {
            light: ThemeModeOverrides::default(),
            dark: ThemeModeOverrides {
                accent: Some(0xFF0077),
                ..ThemeModeOverrides::default()
            },
        };
        let resolved = resolve_studio_palette("pie", Some(&parsed), &overrides, true);
        assert_eq!(resolved.background, 0x111111);
        assert_eq!(resolved.accent, 0xFF0077); // override wins over custom theme
        assert_eq!(resolved.terminal_cursor, 0x3366FF);
    }

    #[test]
    fn slugify_theme_name_handles_pure_cjk_names_deterministically_without_collision() {
        assert_eq!(slugify_theme_name("Midnight Slate"), "midnight-slate");
        let s1 = slugify_theme_name("深海主题");
        let s2 = slugify_theme_name("深海主题");
        let s3 = slugify_theme_name("森林主题");
        assert!(!s1.is_empty(), "pure CJK name must produce a valid non-empty slug");
        assert_eq!(s1, s2, "CJK slug must be deterministic");
        assert_ne!(s1, s3, "distinct CJK names must not collide on the same slug");
        assert!(validate_theme_slug(&s1).is_ok());
        assert!(slugify_theme_name("   ").is_empty());
    }

    #[test]
    fn theme_colors_apply_terminal_token_overrides() {
        let overrides = ThemeOverrides {
            light: ThemeModeOverrides::default(),
            dark: ThemeModeOverrides {
                terminal_background: Some(0x101820),
                terminal_foreground: Some(0xE0F0FF),
                terminal_cursor: Some(0xFF44AA),
                ..ThemeModeOverrides::default()
            },
        };
        let ui = build_ui_theme_with_overrides("pie", None, &overrides, true);
        let derived = Theme::from_ui_theme_with_overrides("pie", None, &overrides, true, "Test".into(), &ui);
        assert_eq!(derived.colors.terminal_background, rgb(0x101820));
        assert_eq!(derived.colors.terminal_foreground, rgb(0xE0F0FF));
        assert_eq!(derived.colors.terminal_cursor, rgb(0xFF44AA));
        // Unrelated override must preserve built-in preset syntax.property == syntax.attribute
        assert_eq!(derived.colors.syntax.property, derived.colors.syntax.attribute);
    }
}
