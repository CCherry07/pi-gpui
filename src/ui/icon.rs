use std::borrow::Cow;
use std::time::Duration;

use gpui::{
    App, AssetSource, Pixels, SharedString, Transformation, Window, percentage, prelude::*, svg,
};
use gpui_icons::{LucideAssetSource, LucideIcon};

use super::animation::phase;
use super::theme::Color;
use crate::settings::Settings;

const SPINNER_PERIOD: Duration = Duration::from_millis(900);

/// Every icon in `pi-code` maps directly onto `gpui-icons`'s embedded Lucide
/// 1.89.0 set so strokes, caps, and proportions match `gpuicn` everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconName {
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    Archive,
    Check,
    ChevronDown,
    ChevronRight,
    Close,
    CloseAll,
    Compact,
    Copy,
    Dash,
    Diff,
    Ellipsis,
    Eye,
    EyeOff,
    File,
    Folder,
    Fork,
    Rewind,
    FolderOpen,
    Info,
    Lightbulb,
    LoadCircle,
    Maximize,
    ListTree,
    Message,
    Microphone,
    PanelLeft,
    PanelRight,
    Pause,
    Pencil,
    Play,
    Plus,
    Refresh,
    Restore,
    Search,
    Server,
    Settings,
    Sparkle,
    Stop,
    Terminal,
    Thought,
    Tool,
    Trash,
    Warning,
}

impl IconName {
    pub const fn lucide(self) -> LucideIcon {
        match self {
            IconName::ArrowDown => LucideIcon::ArrowDown,
            IconName::ArrowLeft => LucideIcon::ArrowLeft,
            IconName::ArrowRight => LucideIcon::ArrowRight,
            IconName::ArrowUp => LucideIcon::ArrowUp,
            IconName::Archive => LucideIcon::Archive,
            IconName::Check => LucideIcon::Check,
            IconName::ChevronDown => LucideIcon::ChevronDown,
            IconName::ChevronRight => LucideIcon::ChevronRight,
            IconName::Close => LucideIcon::X,
            IconName::CloseAll => LucideIcon::ListX,
            IconName::Compact => LucideIcon::FoldVertical,
            IconName::Copy => LucideIcon::Copy,
            IconName::Dash => LucideIcon::Minus,
            IconName::Diff => LucideIcon::FileDiff,
            IconName::Ellipsis => LucideIcon::Ellipsis,
            IconName::Eye => LucideIcon::Eye,
            IconName::EyeOff => LucideIcon::EyeOff,
            IconName::File => LucideIcon::File,
            IconName::Folder => LucideIcon::Folder,
            IconName::Fork => LucideIcon::GitFork,
            IconName::Rewind => LucideIcon::Undo2,
            IconName::FolderOpen => LucideIcon::FolderOpen,
            IconName::Info => LucideIcon::Info,
            IconName::Lightbulb => LucideIcon::Lightbulb,
            IconName::LoadCircle => LucideIcon::LoaderCircle,
            IconName::Maximize => LucideIcon::Maximize2,
            IconName::ListTree => LucideIcon::ListTree,
            IconName::Message => LucideIcon::MessageSquare,
            IconName::Microphone => LucideIcon::Mic,
            IconName::PanelLeft => LucideIcon::PanelLeft,
            IconName::PanelRight => LucideIcon::PanelRight,
            IconName::Pause => LucideIcon::Pause,
            IconName::Pencil => LucideIcon::Pencil,
            IconName::Play => LucideIcon::Play,
            IconName::Plus => LucideIcon::Plus,
            IconName::Refresh => LucideIcon::RefreshCw,
            IconName::Restore => LucideIcon::RotateCcw,
            IconName::Search => LucideIcon::Search,
            IconName::Server => LucideIcon::Server,
            IconName::Settings => LucideIcon::Settings,
            IconName::Sparkle => LucideIcon::Sparkles,
            IconName::Stop => LucideIcon::Square,
            IconName::Terminal => LucideIcon::Terminal,
            IconName::Thought => LucideIcon::Cpu,
            IconName::Tool => LucideIcon::Wrench,
            IconName::Trash => LucideIcon::Trash2,
            IconName::Warning => LucideIcon::TriangleAlert,
        }
    }

    pub const fn path(self) -> &'static str {
        self.lucide().asset_path()
    }

    /// Names plugins may use in their manifests (see docs/PLUGINS.md).
    pub fn from_plugin_name(name: &str) -> Option<Self> {
        Some(match name {
            "microphone" => IconName::Microphone,
            "terminal" => IconName::Terminal,
            "file" => IconName::File,
            "sparkle" => IconName::Sparkle,
            "message" => IconName::Message,
            "tool" => IconName::Tool,
            "folder" => IconName::Folder,
            "refresh" => IconName::Refresh,
            "check" => IconName::Check,
            "info" => IconName::Info,
            "warning" => IconName::Warning,
            _ => return None,
        })
    }
}

/// Embedded Lucide SVG asset source shared with `gpuicn`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        LucideAssetSource.load(path)
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        LucideAssetSource.list(path)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconSize {
    XSmall,
    #[default]
    Small,
    Medium,
    Large,
}

impl IconSize {
    /// Width and height at scale 1.
    fn base(self) -> f32 {
        match self {
            IconSize::XSmall => 12.,
            IconSize::Small => 14.,
            IconSize::Medium => 16.,
            IconSize::Large => 24.,
        }
    }

    /// Width and height in pixels. Icons sit next to interface text, so they
    /// follow `ui_font_scale` with it.
    pub(crate) fn pixels(self, settings: &Settings) -> Pixels {
        settings.ui_px(self.base())
    }
}

#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: IconSize,
    color: Color,
}

impl Icon {
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: IconSize::default(),
            color: Color::default(),
        }
    }

    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        svg()
            .path(self.name.path())
            .flex_none()
            .size(self.size.pixels(Settings::get(cx)))
            .text_color(self.color.icon(cx))
    }
}

/// A rotating loader. Its angle comes from wall time, so the owning view only
/// needs an active [`super::AnimationTicker`] to keep it turning.
#[derive(IntoElement)]
pub struct Spinner {
    size: IconSize,
    color: Color,
}

impl Spinner {
    pub fn new() -> Self {
        Self {
            size: IconSize::Small,
            color: Color::Muted,
        }
    }

    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        svg()
            .path(IconName::LoadCircle.path())
            .flex_none()
            .size(self.size.pixels(Settings::get(cx)))
            .text_color(self.color.icon(cx))
            .with_transformation(Transformation::rotate(percentage(phase(SPINNER_PERIOD))))
    }
}
