//! General tab: language, notifications, external editor, annotations/Sidecar, workspace & updates.

use gpui::{AnyElement, Context, ElementId, Window, div, prelude::*, px};
use serde_json::json;

use super::super::SettingsWindow;
use super::super::components::{settings_row, settings_section};
use crate::app_bridge::SettingsTab;
use crate::settings::{self, AutoUpdate, FileTabsPlacement, Settings};
use crate::ui::prelude::*;
use crate::updater::AutoUpdater;

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let settings = Settings::get(cx).clone();
    let colors = cx.theme().colors.clone();

    // 1. Interface & Language
    let user_langs = cx.global::<crate::i18n::UserLanguages>();
    let language_problems = user_langs.problems.clone();
    let languages = user_langs.available.clone();
    let languages_dir = settings::languages_directory();
    let lang_pills = h_flex()
        .flex_wrap()
        .gap(px(4.))
        .child(
            Button::new("lang-system", t!("settings-language-system"))
                .size(ButtonSize::Compact)
                .style(if settings.language == crate::i18n::SYSTEM {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(|_, _, cx| {
                    settings::set(cx, "language", json!(crate::i18n::SYSTEM));
                }),
        )
        .children(languages.into_iter().map(|lang| {
            let active = settings.language.eq_ignore_ascii_case(&lang.code);
            let code = lang.code.clone();
            Button::new(
                ElementId::Name(format!("lang-{}", lang.code).into()),
                lang.name,
            )
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(move |_, _, cx| {
                settings::set(cx, "language", json!(code));
            })
        }));

    let mut lang_rows = vec![
        settings_row(
            t!("settings-language"),
            t!("settings-language-about"),
            lang_pills.into_any_element(),
        ),
        settings_row(
            t!("settings-language-files"),
            t!("settings-language-files-about"),
            h_flex()
                .gap(px(6.))
                .when_some(languages_dir.clone(), |row, dir| {
                    let dir_new = dir.clone();
                    let dir_open = dir;
                    row.child(
                        Button::new("general-new-lang", t!("settings-new-language"))
                            .icon(IconName::Plus)
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Outlined)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                match crate::i18n::create_language_file(&dir_new) {
                                    Ok((path, code)) => {
                                        settings::set(cx, "language", json!(code));
                                        crate::platform::open_in_configured_editor(
                                            &path,
                                            &Settings::get(cx).external_editor,
                                        );
                                    }
                                    Err(error) => {
                                        this.notice = Some((
                                            t!(
                                                "settings-could-not-create-a-language",
                                                error = error
                                            ),
                                            Color::Warning,
                                        ));
                                        cx.notify();
                                    }
                                }
                            })),
                    )
                    .child(
                        IconButton::new("general-open-lang-dir", IconName::FolderOpen)
                            .size(ButtonSize::Compact)
                            .tooltip(Tooltip::text(t!("settings-open-the-languages-folder")))
                            .on_click(move |_, _, _| {
                                let _ = std::fs::create_dir_all(&dir_open);
                                crate::platform::reveal_in_file_manager(&dir_open);
                            }),
                    )
                })
                .child(
                    Button::new("general-go-appearance", t!("settings-tab-appearance"))
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Subtle)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.select_tab(SettingsTab::Appearance, None, cx);
                        })),
                )
                .into_any_element(),
        ),
    ];
    if !language_problems.is_empty() {
        lang_rows.push(
            gpuicn::alert::Alert::new("general-language-alert")
                .variant(gpuicn::alert::AlertVariant::Warning)
                .description(language_problems.join("\n"))
                .into_any_element(),
        );
    }
    let language_section = settings_section(
        "general-language",
        t!("settings-search-language"),
        None,
        this.is_section_highlighted("general-language"),
        lang_rows,
        cx,
    );

    // 2. Notifications
    let notif_enabled = settings.notifications_enabled;
    let mut notif_controls = h_flex().gap(px(6.)).child(
        Button::new(
            "general-notif-toggle",
            if notif_enabled {
                t!("settings-enabled")
            } else {
                t!("settings-disabled")
            },
        )
        .size(ButtonSize::Compact)
        .style(if notif_enabled {
            ButtonStyle::Tinted(TintColor::Accent)
        } else {
            ButtonStyle::Outlined
        })
        .on_click(move |_, _, cx| {
            settings::set(cx, "notifications_enabled", json!(!notif_enabled));
        }),
    );
    #[cfg(target_os = "macos")]
    {
        notif_controls = notif_controls.child(
            Button::new("general-macos-notif-settings", t!("settings-system-notifications"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(|_, _, _| crate::platform::open_notification_settings()),
        );
    }
    let notifications_section = settings_section(
        "general-notifications",
        t!("settings-search-notifications"),
        None,
        this.is_section_highlighted("general-notifications"),
        vec![settings_row(
            t!("settings-notifications-title"),
            t!("settings-notifications-about"),
            notif_controls.into_any_element(),
        )],
        cx,
    );

    // 3. External Editor
    let current_editor = settings.external_editor.clone();
    let editor_pills = h_flex()
        .flex_wrap()
        .gap(px(4.))
        .child(
            Button::new("editor-auto", t!("settings-editor-auto"))
                .size(ButtonSize::Compact)
                .style(if current_editor.eq_ignore_ascii_case("auto") {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(|_, _, cx| {
                    settings::set(cx, "external_editor", json!("auto"));
                }),
        )
        .children(this.installed_editors.iter().filter(|e| e.id != "custom").map(|ed| {
            let active = current_editor.eq_ignore_ascii_case(ed.id)
                || current_editor.eq_ignore_ascii_case(ed.label);
            let id = ed.id;
            Button::new(
                ElementId::Name(format!("editor-{id}").into()),
                ed.label,
            )
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(move |_, _, cx| {
                settings::set(cx, "external_editor", json!(id));
            })
        }));

    let custom_editor_field = div()
        .w(px(240.))
        .rounded(px(6.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.editor_background)
        .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
            this.commit_custom_editor(cx);
        }))
        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
            this.commit_custom_editor(cx);
        }))
        .child(this.custom_editor_input.clone());

    let editor_section = settings_section(
        "general-editor",
        t!("settings-search-editor"),
        None,
        this.is_section_highlighted("general-editor"),
        vec![
            settings_row(
                t!("settings-editor-detected"),
                t!("settings-editor-detected-about"),
                editor_pills.into_any_element(),
            ),
            settings_row(
                t!("settings-editor-custom"),
                t!("settings-editor-custom-about"),
                custom_editor_field.into_any_element(),
            ),
        ],
        cx,
    );

    // 4. Annotations & Sidecar
    let show_pill = settings.show_selection_action_pill;
    let link_sidecar = settings.sidecar_link_main_context;
    let annotations_section = settings_section(
        "general-annotations",
        t!("settings-search-sidecar"),
        None,
        this.is_section_highlighted("general-annotations"),
        vec![
            settings_row(
                t!("settings-selection-pill"),
                t!("settings-selection-pill-about"),
                Button::new(
                    "general-selection-pill",
                    if show_pill {
                        t!("settings-enabled")
                    } else {
                        t!("settings-disabled")
                    },
                )
                .size(ButtonSize::Compact)
                .style(if show_pill {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(move |_, _, cx| {
                    settings::set(cx, "show_selection_action_pill", json!(!show_pill));
                })
                .into_any_element(),
            ),
            settings_row(
                t!("settings-sidecar-linked"),
                t!("settings-sidecar-linked-about"),
                Button::new(
                    "general-sidecar-linked",
                    if link_sidecar {
                        t!("settings-enabled")
                    } else {
                        t!("settings-disabled")
                    },
                )
                .size(ButtonSize::Compact)
                .style(if link_sidecar {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(move |_, _, cx| {
                    settings::set(cx, "sidecar_link_main_context", json!(!link_sidecar));
                })
                .into_any_element(),
            ),
        ],
        cx,
    );

    // 5. Workspace & Updates
    let file_tabs_control = h_flex().gap(px(4.)).children(FileTabsPlacement::OPTIONS.into_iter().map(
        |opt| {
            let active = settings.file_tabs == opt;
            let label = match opt {
                FileTabsPlacement::Tabs => t!("settings-file-tabs-tabs"),
                FileTabsPlacement::Pane => t!("settings-file-tabs-pane"),
            };
            Button::new(
                ElementId::Name(format!("file-tabs-{}", opt.setting()).into()),
                label,
            )
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(move |_, _, cx| {
                settings::set(cx, "file_tabs", json!(opt.setting()));
            })
        },
    ));

    let auto_update_control = h_flex().gap(px(4.)).children(AutoUpdate::OPTIONS.into_iter().map(
        |opt| {
            let active = settings.auto_update == opt;
            Button::new(
                ElementId::Name(format!("auto-update-{}", opt.setting()).into()),
                opt.label(),
            )
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(move |_, _, cx| {
                settings::set(cx, "auto_update", json!(opt.setting()));
            })
        },
    ));

    let settings_path = cx.global::<settings::SettingsFile>().path.clone();
    let settings_path_preview = settings_path.clone();
    let settings_path_reveal = settings_path.clone();
    let workspace_section = settings_section(
        "general-workspace",
        t!("settings-search-updates"),
        None,
        this.is_section_highlighted("general-workspace"),
        vec![
            settings_row(
                t!("settings-file-tabs"),
                t!("settings-file-tabs-about"),
                file_tabs_control.into_any_element(),
            ),
            settings_row(
                t!("settings-auto-update"),
                t!("settings-auto-update-about"),
                auto_update_control.into_any_element(),
            ),
            settings_row(
                format!("Pi Code v{}", env!("CARGO_PKG_VERSION")),
                crate::sessions::display_path(&settings_path),
                h_flex()
                    .gap(px(6.))
                    .child(
                        Button::new("general-check-app-update", t!("hub-check-for-updates"))
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Outlined)
                            .on_click(|_, _, cx| {
                                AutoUpdater::global(cx)
                                    .update(cx, |updater, cx| updater.check(true, cx));
                            }),
                    )
                    .child(
                        Button::new("general-preview-settings", t!("settings-preview-json"))
                            .icon(IconName::File)
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_file_preview(
                                    "settings.json",
                                    settings_path_preview.clone(),
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        IconButton::new("general-reveal-settings", IconName::FolderOpen)
                            .size(ButtonSize::Compact)
                            .tooltip(Tooltip::text(t!("inspector-open-in-finder")))
                            .on_click(move |_, _, _| {
                                crate::platform::reveal_in_file_manager(&settings_path_reveal);
                            }),
                    )
                    .into_any_element(),
            ),
        ],
        cx,
    );

    v_flex()
        .w_full()
        .gap(px(16.))
        .child(language_section)
        .child(notifications_section)
        .child(editor_section)
        .child(annotations_section)
        .child(workspace_section)
        .into_any_element()
}
