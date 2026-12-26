//! Standalone Settings Center window (expanded in Task 9+).

use gpui::{Context, FocusHandle, Focusable, Render, SharedString, Subscription, Window, div, prelude::*};

use crate::app_bridge::SettingsTab;
use crate::ui::prelude::*;

pub struct SettingsWindow {
    pub active_tab: SettingsTab,
    pub focus_key: Option<SharedString>,
    focus_handle: FocusHandle,
    _appearance_sub: Subscription,
}

impl SettingsWindow {
    pub fn new(
        initial_tab: SettingsTab,
        focus_key: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        // X11-safe: always pass `window.appearance()` inside observe_window_appearance.
        let appearance_sub = cx.observe_window_appearance(window, |_, window, cx| {
            crate::settings::apply_theme_for(window.appearance(), cx);
        });
        Self {
            active_tab: initial_tab,
            focus_key,
            focus_handle,
            _appearance_sub: appearance_sub,
        }
    }

    pub fn select_tab(
        &mut self,
        tab: SettingsTab,
        focus_key: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.active_tab = tab;
        self.focus_key = focus_key;
        cx.notify();
    }
}

impl Focusable for SettingsWindow {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors.clone();
        div()
            .size_full()
            .bg(colors.editor_background)
            .text_color(colors.text)
            .p(ui_px(16., cx))
            .child(Label::new(t!("settings-title")).size(LabelSize::Large))
    }
}
