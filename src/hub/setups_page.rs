//! pi setups in the interface: the menu of a project that picks its setup,
//! and the list of setups on the Settings page. See `crate::setups`.

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, App, Context, ElementId, Pixels, Point, SharedString, anchored, deferred, div, px,
};

use super::HubView;
use crate::settings::{self, Settings};
use crate::setups::{self, PiSetup, SetupKey};
use crate::ui::prelude::*;

/// The name of a setup in a small frame, as the sidebar and its footer show
/// a setup that is not the default one.
pub(super) fn setup_tag(name: SharedString, cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .h(ui_px(16., cx))
        .px(px(5.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(cx.theme().colors.border_variant)
        .child(
            Label::new(name)
                .size(LabelSize::XSmall)
                .color(Color::Muted)
                .truncate(),
        )
}

/// The menu of a project in the sidebar.
pub(super) struct ProjectMenu {
    pub project: PathBuf,
    pub position: Point<Pixels>,
}

impl HubView {
    /// Writes `pi_setups`. The settings observer then checks the pi of what
    /// changed and moves the open sessions over (`setups_changed`).
    fn write_setups(&mut self, setups: &[PiSetup], cx: &mut Context<Self>) {
        settings::set(cx, "pi_setups", setups::to_json(setups));
    }

    /// The name of a setup as the interface shows it.
    pub(super) fn setup_label(key: &SetupKey) -> SharedString {
        key.clone().unwrap_or_else(|| t!("setups-default").into())
    }

    pub(super) fn open_project_menu(
        &mut self,
        project: PathBuf,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        // It offers the setups of this computer.
        if crate::remote_path::is_remote(&project) {
            return;
        }
        self.project_menu = Some(ProjectMenu { project, position });
        cx.notify();
    }

    /// After the name of a project that is not on the default setup: the
    /// name of its setup. A click opens the project menu.
    pub(super) fn render_setup_tag(
        &self,
        project: &Path,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let name = self.setup_key(project, cx)?;
        let hover = cx.theme().colors.element_hover;
        let project = project.to_path_buf();
        Some(
            setup_tag(name, cx)
                .id(ElementId::Name(
                    format!("setup-tag:{}", project.display()).into(),
                ))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    // The row under the tag would fold the project.
                    cx.stop_propagation();
                    this.open_project_menu(project.clone(), window.mouse_position(), cx);
                }))
                .into_any_element(),
        )
    }

    fn assign_setup(&mut self, project: &Path, key: SetupKey, cx: &mut Context<Self>) {
        let current = Settings::get(cx).pi_setups.clone();
        if setups::of_project(&current, project).map(|setup| setup.name.clone()) == key {
            return;
        }
        self.write_setups(&setups::assign(&current, project, &key), cx);
    }

    /// Right-click on a project: which pi it runs on.
    pub(super) fn render_project_menu(
        &self,
        menu: &ProjectMenu,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let current = self.setup_key(&menu.project, cx);
        let mut keys: Vec<SetupKey> = vec![None];
        keys.extend(
            Settings::get(cx)
                .pi_setups
                .iter()
                .map(|setup| Some(setup.name.clone())),
        );
        let items = keys.into_iter().enumerate().map(|(index, key)| {
            let selected = key == current;
            let project = menu.project.clone();
            h_flex()
                .id(("project-setup", index))
                .h(ui_px(28., cx))
                .px(px(8.))
                .gap(px(8.))
                .rounded(px(5.))
                .cursor_pointer()
                .hover(|style| style.bg(colors.element_hover))
                .child(
                    // Keeps the names in one column: as wide as the check mark.
                    div().w(ui_px(12., cx)).when(selected, |this| {
                        this.child(Icon::new(IconName::Check).size(IconSize::XSmall))
                    }),
                )
                .child(
                    Label::new(Self::setup_label(&key))
                        .size(LabelSize::Small)
                        .truncate(),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.project_menu = None;
                    this.assign_setup(&project, key.clone(), cx);
                    cx.notify();
                }))
        });
        deferred(
            anchored()
                .position(menu.position)
                .snap_to_window_with_margin(px(8.))
                .child(
                    gpuicn::theme::primitives::surface::menu(
                        v_flex().id("project-menu").w(px(220.)).occlude(),
                        cx.ui_theme(),
                    )
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.project_menu = None;
                        cx.notify();
                    }))
                    .child(
                        div().px(px(8.)).py(px(4.)).child(
                            Label::new(t!("setups-menu-title"))
                                .size(LabelSize::XSmall)
                                .color(Color::Placeholder),
                        ),
                    )
                    .children(items)
                    .child(div().my(px(4.)).h(px(1.)).bg(colors.border_variant))
                    .child(
                        h_flex()
                            .id("project-setups-manage")
                            .h(ui_px(28., cx))
                            .px(px(8.))
                            .gap(px(8.))
                            .rounded(px(5.))
                            .cursor_pointer()
                            .hover(|style| style.bg(colors.element_hover))
                            .child(Icon::new(IconName::Settings).size(IconSize::XSmall))
                            .child(Label::new(t!("setups-manage")).size(LabelSize::Small))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.project_menu = None;
                                this.open_settings_tab(
                                    crate::app_bridge::SettingsTab::PiSetups,
                                    cx,
                                );
                            })),
                    ),
            ),
        )
        .with_priority(1)
        .into_any_element()
    }

    /// Which setup the Model providers section is about.
    pub(super) fn show_providers_of(&mut self, key: SetupKey, cx: &mut Context<Self>) {
        if self.providers_setup == key {
            return;
        }
        self.providers_setup = key;
        self.providers = None;
        self.ensure_providers(cx);
        cx.notify();
    }

    /// Above the providers: which setup's accounts they are, when there is
    /// more than the default one.
    pub(super) fn render_providers_setup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let colors = cx.theme().colors.clone();
        let setups: Vec<PiSetup> = Settings::get(cx).all_setups().cloned().collect();
        if setups.is_empty() {
            return None;
        }
        let mut keys: Vec<SetupKey> = vec![None];
        keys.extend(setups.iter().map(|setup| Some(setup.name.clone())));
        Some(
            h_flex()
                .pt(px(12.))
                .gap(px(10.))
                .child(
                    Label::new(t!("setups-providers-of"))
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                )
                .child(
                    h_flex()
                        .flex_wrap()
                        .p(px(2.))
                        .gap(px(2.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.element_background)
                        .children(keys.into_iter().enumerate().map(|(index, key)| {
                            let selected = key == self.providers_setup;
                            div()
                                .id(("providers-setup", index))
                                .h(ui_px(24., cx))
                                .px(px(10.))
                                .flex()
                                .items_center()
                                .rounded(px(5.))
                                .border_1()
                                .cursor_pointer()
                                .when(selected, |this| {
                                    this.bg(colors.elevated_surface_background)
                                        .border_color(colors.border)
                                })
                                .when(!selected, |this| {
                                    this.border_color(gpui::transparent_black())
                                        .hover(|style| style.bg(colors.ghost_element_hover))
                                })
                                .child(
                                    Label::new(Self::setup_label(&key))
                                        .size(LabelSize::Small)
                                        .color(if selected {
                                            Color::Default
                                        } else {
                                            Color::Muted
                                        }),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.show_providers_of(key.clone(), cx)
                                }))
                        })),
                )
                .into_any_element(),
        )
    }
}
