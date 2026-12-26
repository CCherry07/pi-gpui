//! Nova-styled floating vertical scrollbar powered by `gpuicn::scroll_area`
//! (`gpui_kit::base::Scrollbar`), respecting the app's `scrollbar` setting.

use gpui::{App, ElementId, Empty, IntoElement, RenderOnce, Window};
use gpui_kit::base::{ScrollbarHandle, ScrollbarMode};
use gpuicn::scroll_area::scroll_area_scrollbar_for;

use crate::settings::{ScrollbarShow, Settings};

fn scrollbar_mode_for(setting: ScrollbarShow, platform_overlay: bool) -> Option<ScrollbarMode> {
    match setting {
        ScrollbarShow::Never => None,
        ScrollbarShow::Always => Some(ScrollbarMode::Always),
        ScrollbarShow::System => Some(if platform_overlay {
            ScrollbarMode::Scrolling
        } else {
            ScrollbarMode::Always
        }),
    }
}

/// Floating vertical scrollbar overlaid on a `relative()` scrolling container.
#[derive(IntoElement)]
pub struct Scrollbar<H: ScrollbarHandle + Clone> {
    id: ElementId,
    source: H,
}

impl<H: ScrollbarHandle + Clone> Scrollbar<H> {
    pub fn new(id: impl Into<ElementId>, source: H) -> Self {
        Self {
            id: id.into(),
            source,
        }
    }
}

/// Whether macOS is set to overlay scrollbars ("When scrolling" / trackpad).
fn system_overlays() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2::{class, msg_send};
        // NSScrollerStyleOverlay == 1.
        // SAFETY: standard AppKit class method with no arguments.
        let style: isize = unsafe { msg_send![class!(NSScroller), preferredScrollerStyle] };
        style == 1
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

impl<H: ScrollbarHandle + Clone> RenderOnce for Scrollbar<H> {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(mode) = scrollbar_mode_for(Settings::get(cx).scrollbar, system_overlays()) else {
            return Empty.into_any_element();
        };
        scroll_area_scrollbar_for(self.id, &self.source, cx)
            .mode(mode)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollbar_mode_follows_setting_and_platform() {
        assert_eq!(scrollbar_mode_for(ScrollbarShow::Never, false), None);
        assert_eq!(scrollbar_mode_for(ScrollbarShow::Never, true), None);
        assert_eq!(
            scrollbar_mode_for(ScrollbarShow::Always, true),
            Some(ScrollbarMode::Always)
        );
        assert_eq!(
            scrollbar_mode_for(ScrollbarShow::System, true),
            Some(ScrollbarMode::Scrolling)
        );
        assert_eq!(
            scrollbar_mode_for(ScrollbarShow::System, false),
            Some(ScrollbarMode::Always)
        );
    }
}
