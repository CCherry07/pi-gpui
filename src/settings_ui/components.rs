//! Shared Settings Center primitives: adaptive layout tiers, sections, rows,
//! banners, P1/P2 placeholders, and `FilePreviewModal` wrapping `FileView`.

use std::path::PathBuf;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FontWeight, MouseButton, SharedString, Window,
    div, prelude::*, px,
};

use crate::app_bridge::{AppBridge, HubCommand, SettingsTab};
use crate::file_view::FileView;
use crate::ui::prelude::*;

pub const FILE_PREVIEW_MODAL_CONTEXT: &str = "FilePreviewModal";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsLayoutTier {
    Compact,
    Regular,
    Wide,
}

impl SettingsLayoutTier {
    pub fn from_width(width: f32) -> Self {
        if width < 580. {
            Self::Compact
        } else if width < 860. {
            Self::Regular
        } else {
            Self::Wide
        }
    }
}

/// Embedded read-only `FileView` preview modal.
pub struct FilePreviewModal {
    pub title: SharedString,
    pub path: PathBuf,
    pub view: Entity<FileView>,
}

impl FilePreviewModal {
    pub fn open(title: impl Into<SharedString>, path: PathBuf, cx: &mut App) -> Self {
        let view = cx.new(|cx| FileView::new(path.clone(), cx));
        Self {
            title: title.into(),
            path,
            view,
        }
    }
}

/// Renders a settings section card with optional subtitle and search-jump highlight.
pub fn settings_section(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    subtitle: Option<String>,
    highlighted: bool,
    rows: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let mut card = v_flex()
        .id(id)
        .w_full()
        .rounded(px(10.))
        .border_1()
        .border_color(if highlighted {
            colors.text_accent
        } else {
            colors.border_variant
        })
        .bg(if highlighted {
            colors.info_background.opacity(0.35)
        } else {
            colors.elevated_surface_background
        })
        .overflow_hidden();

    for (index, row) in rows.into_iter().enumerate() {
        let mut slot = div().w_full().px(px(14.)).py(px(10.)).child(row);
        if index > 0 {
            slot = slot.border_t_1().border_color(colors.border_variant);
        }
        card = card.child(slot);
    }

    v_flex()
        .w_full()
        .gap(px(6.))
        .child(
            v_flex()
                .gap(px(2.))
                .px(px(2.))
                .child(
                    Label::new(title.into())
                        .size(LabelSize::Small)
                        .weight(FontWeight::SEMIBOLD),
                )
                .when_some(subtitle.filter(|s| !s.is_empty()), |this, sub| {
                    this.child(
                        Label::new(sub)
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    )
                }),
        )
        .child(card)
        .into_any_element()
}

/// Standard settings row: left title + description, right interactive control.
pub fn settings_row(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    control: AnyElement,
) -> AnyElement {
    let description: SharedString = description.into();
    h_flex()
        .w_full()
        .gap(px(16.))
        .items_center()
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(Label::new(title.into()).size(LabelSize::Small))
                .when(!description.is_empty(), |this| {
                    this.child(
                        Label::new(description)
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    )
                }),
        )
        .child(div().flex_none().child(control))
        .into_any_element()
}

/// Banner prompting the user to reload active sessions after saving Pi config changes.
pub fn settings_reload_banner(
    id: impl Into<ElementId>,
    message: String,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    h_flex()
        .id(id)
        .w_full()
        .px(px(12.))
        .py(px(8.))
        .gap(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(colors.info.opacity(0.4))
        .bg(colors.info_background)
        .child(Icon::new(IconName::Info).size(IconSize::Small).color(Color::Accent))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(Label::new(message).size(LabelSize::Small)),
        )
        .child(
            Button::new("settings-reload-all-sessions", t!("settings-reload-sessions"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Tinted(TintColor::Accent))
                .on_click(|_, _, cx| AppBridge::dispatch(HubCommand::ReloadAllSessions, cx)),
        )
        .into_any_element()
}

/// Banner shown when the active project is on a remote SSH host and the current
/// tab only manages local `<agent_dir>` files.
pub fn settings_remote_fallback_banner(
    host: &str,
    on_manage: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    h_flex()
        .id("settings-remote-fallback-banner")
        .w_full()
        .px(px(12.))
        .py(px(8.))
        .gap(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(colors.warning.opacity(0.4))
        .bg(colors.warning_background)
        .child(
            Icon::new(IconName::Server)
                .size(IconSize::Small)
                .color(Color::Warning),
        )
        .child(
            div().flex_1().min_w(px(0.)).child(
                Label::new(t!("settings-remote-local-only-banner", host = host))
                    .size(LabelSize::XSmall)
                    .color(Color::Default),
            ),
        )
        .child(
            Button::new("settings-jump-pi-setups", t!("settings-tab-pi-setups"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(move |_, window, cx| on_manage(window, cx)),
        )
        .into_any_element()
}

/// Banner shown on project-scoped tabs when the active project has `.pi/` resources
/// that have not been trusted yet, offering a one-click Trust action.
pub fn settings_untrusted_project_banner(
    id: impl Into<ElementId>,
    project_display: String,
    on_trust: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    h_flex()
        .id(id)
        .w_full()
        .px(px(12.))
        .py(px(8.))
        .gap(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(colors.warning.opacity(0.45))
        .bg(colors.warning_background)
        .child(
            Icon::new(IconName::Warning)
                .size(IconSize::Small)
                .color(Color::Warning),
        )
        .child(
            div().flex_1().min_w(px(0.)).child(
                Label::new(t!("settings-untrusted-project-banner", path = project_display))
                    .size(LabelSize::XSmall)
                    .color(Color::Default),
            ),
        )
        .child(
            Button::new("settings-trust-project-now", t!("settings-trust-project-btn"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Tinted(TintColor::Accent))
                .on_click(move |_, window, cx| on_trust(window, cx)),
        )
        .into_any_element()
}

/// Non-destructive downgrade banner shown when the selected setup runs `UpstreamJs`
/// rather than `pi-rs` for `pi-rs`-only features (`Features`, `MCP`, `Pi Native Plugins`).
pub fn settings_pi_rs_only_banner(
    id: impl Into<ElementId>,
    feature_name: String,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    v_flex()
        .id(id)
        .w_full()
        .p(px(16.))
        .gap(px(8.))
        .rounded(px(10.))
        .border_1()
        .border_color(colors.warning.opacity(0.45))
        .bg(colors.warning_background)
        .child(
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(
                    Icon::new(IconName::Warning)
                        .size(IconSize::Small)
                        .color(Color::Warning),
                )
                .child(
                    Label::new(t!("settings-pi-rs-only-title", feature = feature_name.clone()))
                        .size(LabelSize::Small)
                        .weight(FontWeight::SEMIBOLD),
                ),
        )
        .child(
            Label::new(t!("settings-pi-rs-only-desc", feature = feature_name))
                .size(LabelSize::XSmall)
                .color(Color::Muted),
        )
        .into_any_element()
}

/// Honest placeholder card for P1 / P2 roadmap tabs.
pub fn settings_placeholder_page(
    tab: SettingsTab,
    phase_badge: &'static str,
    title: String,
    summary: String,
    bullets: Vec<String>,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let bullet_rows = bullets.into_iter().map(|item| {
        h_flex()
            .gap(px(8.))
            .items_start()
            .child(
                Icon::new(IconName::ChevronRight)
                    .size(IconSize::XSmall)
                    .color(Color::Muted),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(Label::new(item).size(LabelSize::Small).color(Color::Muted)),
            )
            .into_any_element()
    });

    v_flex()
        .id(ElementId::Name(format!("placeholder-{}", tab.slug()).into()))
        .w_full()
        .p(px(20.))
        .gap(px(12.))
        .rounded(px(10.))
        .border_1()
        .border_color(colors.border_variant)
        .bg(colors.elevated_surface_background)
        .child(
            h_flex()
                .gap(px(8.))
                .items_center()
                .child(
                    gpuicn::badge::Badge::new(phase_badge)
                        .variant(gpuicn::badge::BadgeVariant::Secondary),
                )
                .child(
                    Label::new(title)
                        .size(LabelSize::Default)
                        .weight(FontWeight::SEMIBOLD),
                ),
        )
        .child(Label::new(summary).size(LabelSize::Small).color(Color::Muted))
        .child(v_flex().gap(px(6.)).pt(px(4.)).children(bullet_rows))
        .into_any_element()
}

/// Renders the overlaid `FilePreviewModal` with explicit `FilePreviewModal`
/// key_context (nesting `FileView`'s `FileView` and `FileFind` contexts inside).
pub fn render_file_preview_modal<V: 'static>(
    modal: &FilePreviewModal,
    on_close: impl Fn(&mut V, &mut Window, &mut Context<V>) + Copy + 'static,
    cx: &mut Context<V>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let path_display = crate::sessions::display_path(&modal.path);
    let path_for_copy = modal.path.display().to_string();
    let path_for_open = modal.path.clone();
    let path_for_reveal = modal.path.clone();
    let close_listener = cx.listener(move |this, _, window, cx| on_close(this, window, cx));
    let close_find_listener =
        cx.listener(move |this, _: &crate::chat::CloseFind, window, cx| on_close(this, window, cx));

    div()
        .id("settings-file-preview-backdrop")
        .key_context(FILE_PREVIEW_MODAL_CONTEXT)
        .on_action(close_find_listener)
        .absolute()
        .inset_0()
        .bg(colors.editor_background.opacity(0.76))
        .flex()
        .items_center()
        .justify_center()
        .p(px(28.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            v_flex()
                .id("settings-file-preview-card")
                .w_full()
                .h_full()
                .max_w(px(900.))
                .rounded(px(12.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.panel_background)
                .shadow_lg()
                .overflow_hidden()
                .child(
                    h_flex()
                        .flex_none()
                        .h(ui_px(40., cx))
                        .px(px(12.))
                        .gap(px(8.))
                        .border_b_1()
                        .border_color(colors.border_variant)
                        .bg(colors.elevated_surface_background)
                        .child(
                            Icon::new(IconName::File)
                                .size(IconSize::Small)
                                .color(Color::Accent),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w(px(0.))
                                .child(
                                    Label::new(modal.title.clone())
                                        .size(LabelSize::Small)
                                        .weight(FontWeight::MEDIUM)
                                        .truncate(),
                                )
                                .child(
                                    Label::new(path_display)
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted)
                                        .truncate(),
                                ),
                        )
                        .child(
                            IconButton::new("preview-copy-path", IconName::Copy)
                                .size(ButtonSize::Compact)
                                .icon_size(IconSize::XSmall)
                                .tooltip(Tooltip::text(t!("settings-copy-path")))
                                .on_click(move |_, _, cx| {
                                    crate::platform::write_clipboard(cx, path_for_copy.clone());
                                }),
                        )
                        .child(
                            Button::new("preview-open-inspector", t!("settings-open-in-editor"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(move |_, _, cx| {
                                    AppBridge::dispatch(
                                        HubCommand::OpenFileInInspector {
                                            path: path_for_open.clone(),
                                            line: None,
                                        },
                                        cx,
                                    );
                                }),
                        )
                        .child(
                            IconButton::new("preview-reveal", IconName::FolderOpen)
                                .size(ButtonSize::Compact)
                                .icon_size(IconSize::XSmall)
                                .tooltip(Tooltip::text(t!("inspector-open-in-finder")))
                                .on_click(move |_, _, _| {
                                    crate::platform::reveal_in_file_manager(&path_for_reveal);
                                }),
                        )
                        .child(
                            IconButton::new("preview-close", IconName::Close)
                                .size(ButtonSize::Compact)
                                .icon_size(IconSize::XSmall)
                                .tooltip(Tooltip::with_keys(t!("settings-close-preview"), "Esc"))
                                .on_click(close_listener),
                        ),
                )
                .child(div().flex_1().min_h_0().child(modal.view.clone())),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_tier_breakpoints() {
        assert_eq!(SettingsLayoutTier::from_width(579.), SettingsLayoutTier::Compact);
        assert_eq!(SettingsLayoutTier::from_width(580.), SettingsLayoutTier::Regular);
        assert_eq!(SettingsLayoutTier::from_width(859.), SettingsLayoutTier::Regular);
        assert_eq!(SettingsLayoutTier::from_width(860.), SettingsLayoutTier::Wide);
    }
}
