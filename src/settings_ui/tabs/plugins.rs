//! Plugins & Packages tab: 3-track switcher (`App Plugins`, `Pi Native Plugins`,
//! and `Pi JS Packages` + npm `pi-package` gallery).

use gpui::{AnyElement, Context, ElementId, FontWeight, Window, div, prelude::*, px};
use gpuicn::badge::{Badge, BadgeVariant};
use serde_json::{Value, json};

use crate::pi::PiFlavor;
use crate::pi_config::plugins::{
    JsPackageAction, JsPackageEntry, NativePluginAction, NpmGalleryItem, PiPluginScope,
};
use crate::plugins::{PluginRegistry, PluginSetting, SettingKind};
use crate::settings::{self, Settings};
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::{
    settings_pi_rs_only_banner, settings_row, settings_section, settings_untrusted_project_banner,
};
use crate::settings_ui::tabs::features::is_pi_rs_only_blocked;
use crate::trust::TrustState;
use crate::ui::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PluginTrack {
    #[default]
    AppPlugins,
    PiNativePlugins,
    PiJsPackages,
}

/// Outcome of validating and committing a plugin text/number setting field.
#[derive(Clone, Debug, PartialEq)]
pub enum PluginFieldCommit {
    Save(Value),
    Unchanged,
    Revert { revert_to: String, bad_text: String },
}

/// Pure validation helper for committing a plugin setting text/number input.
pub fn evaluate_plugin_field_commit(
    setting: &PluginSetting,
    current: &Value,
    input_text: &str,
) -> PluginFieldCommit {
    match setting.parse_text(input_text) {
        Some(value) if value != *current => PluginFieldCommit::Save(value),
        Some(_) => PluginFieldCommit::Unchanged,
        None => PluginFieldCommit::Revert {
            revert_to: setting.text(current),
            bad_text: input_text.to_string(),
        },
    }
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    this.ensure_plugin_fields(cx);

    let track_switcher = render_track_switcher(this.plugin_track, cx);
    let body = match this.plugin_track {
        PluginTrack::AppPlugins => render_app_plugins(this, cx),
        PluginTrack::PiNativePlugins => render_pi_native_plugins(this, cx),
        PluginTrack::PiJsPackages => render_pi_js_packages(this, cx),
    };

    v_flex()
        .w_full()
        .gap(px(16.))
        .child(track_switcher)
        .child(body)
        .into_any_element()
}

fn render_track_switcher(
    active: PluginTrack,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let tracks = [
        (PluginTrack::AppPlugins, t!("settings-plugins-track-app")),
        (
            PluginTrack::PiNativePlugins,
            t!("settings-plugins-track-native"),
        ),
        (PluginTrack::PiJsPackages, t!("settings-plugins-track-js")),
    ];

    h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(8.))
        .children(tracks.into_iter().enumerate().map(|(idx, (track, label))| {
            let selected = active == track;
            Button::new(ElementId::Name(format!("plugin-track-{idx}").into()), label)
                .size(ButtonSize::Compact)
                .style(if selected {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.plugin_track = track;
                    match track {
                        PluginTrack::PiNativePlugins => this.load_native_plugins_async(false, cx),
                        PluginTrack::PiJsPackages => {
                            this.load_js_packages_async(false, cx);
                            if this.npm_gallery_results.is_none() && !this.npm_gallery_loading {
                                this.run_npm_gallery_search_now(cx);
                            }
                        }
                        PluginTrack::AppPlugins => {}
                    }
                    cx.notify();
                }))
        }))
        .into_any_element()
}

fn render_app_plugins(
    this: &SettingsWindow,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let plugins_entity = this
        .runtime
        .read(cx)
        .plugins
        .as_ref()
        .and_then(|weak| weak.upgrade());
    let loaded = plugins_entity
        .as_ref()
        .map(|entity| entity.read(cx).loaded_plugins())
        .unwrap_or_default();
    let sections = plugins_entity
        .as_ref()
        .map(|entity| entity.read(cx).settings_sections())
        .unwrap_or_default();
    let user_dir = PluginRegistry::user_plugins_directory();
    let user_dir_label = user_dir
        .as_ref()
        .map(|p| crate::sessions::display_path(p))
        .unwrap_or_else(|| "plugins".to_string());

    let toolbar_controls = h_flex()
        .gap(px(6.))
        .when_some(user_dir.clone(), |bar, dir| {
            bar.child(
                Button::new("plugins-open-folder", t!("settings-plugins-open-folder"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Outlined)
                    .icon(IconName::FolderOpen)
                    .on_click(move |_, _, _| {
                        let _ = std::fs::create_dir_all(&dir);
                        crate::platform::reveal_in_file_manager(&dir);
                    }),
            )
        })
        .when_some(plugins_entity.clone(), |bar, entity| {
            bar.child(
                Button::new("plugins-reload", t!("settings-plugins-reload"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Tinted(TintColor::Accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        entity.update(cx, |reg, cx| reg.reload(cx));
                        this.notice = Some((t!("settings-plugins-reloaded"), Color::Success));
                        cx.notify();
                    })),
            )
        });

    let mut installed_rows: Vec<AnyElement> = vec![
        settings_row(
            t!("settings-plugins-folder-title"),
            t!("settings-plugins-folder-about", folder = user_dir_label),
            toolbar_controls.into_any_element(),
        ),
    ];

    if loaded.is_empty() {
        installed_rows.push(
            Label::new(t!("settings-plugins-empty"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        );
    } else {
        for (idx, plugin) in loaded.iter().enumerate() {
            let status_badge = if plugin.running {
                gpuicn::badge::Badge::new(t!("settings-plugins-running"))
                    .variant(gpuicn::badge::BadgeVariant::Default)
            } else if plugin.starting {
                gpuicn::badge::Badge::new(t!("settings-checking"))
                    .variant(gpuicn::badge::BadgeVariant::Secondary)
            } else {
                gpuicn::badge::Badge::new(t!("settings-plugins-on-demand"))
                    .variant(gpuicn::badge::BadgeVariant::Outline)
            };
            let dir = plugin.dir.clone();
            let detail = format!(
                "{} · {}",
                plugin.id,
                t!(
                    "settings-plugins-counts",
                    commands = plugin.command_count,
                    settings = plugin.setting_count
                )
            );
            installed_rows.push(
                h_flex()
                    .w_full()
                    .gap(px(10.))
                    .items_center()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(2.))
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .items_center()
                                    .child(
                                        Label::new(plugin.name.clone())
                                            .size(LabelSize::Small)
                                            .weight(FontWeight::MEDIUM),
                                    )
                                    .child(status_badge),
                            )
                            .child(
                                Label::new(detail)
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted)
                                    .truncate(),
                            ),
                    )
                    .child(
                        IconButton::new(
                            ElementId::Name(format!("plugin-reveal-{idx}").into()),
                            IconName::FolderOpen,
                        )
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .tooltip(Tooltip::text(t!("inspector-open-in-finder")))
                        .on_click(move |_, _, _| crate::platform::reveal_in_file_manager(&dir)),
                    )
                    .into_any_element(),
            );
        }
    }

    let current = Settings::get(cx).clone();
    let highlighted = this.is_section_highlighted("plugins-app");

    let mut stack = v_flex().w_full().gap(px(16.)).child(settings_section(
        "plugins-app",
        t!("settings-plugins-track-app"),
        Some(t!("settings-plugins-app-about")),
        highlighted,
        installed_rows,
        cx,
    ));

    for (plugin_name, plugin_settings) in sections {
        let rows: Vec<AnyElement> = plugin_settings
            .iter()
            .map(|setting| {
                let desc = match &setting.kind {
                    SettingKind::Number { min, max } => {
                        let base = setting.description.clone().unwrap_or_default();
                        let range = match (min, max) {
                            (Some(lo), Some(hi)) => format!("[{lo}..{hi}]"),
                            (Some(lo), None) => format!("≥ {lo}"),
                            (None, Some(hi)) => format!("≤ {hi}"),
                            (None, None) => String::new(),
                        };
                        if range.is_empty() {
                            base.to_string()
                        } else if base.is_empty() {
                            range
                        } else {
                            format!("{base} ({range})")
                        }
                    }
                    _ => setting.description.clone().unwrap_or_default().to_string(),
                };
                let control = render_plugin_setting_control(this, setting, &current, cx);
                settings_row(setting.title.clone(), desc, control)
            })
            .collect();
        stack = stack.child(settings_section(
            ElementId::Name(format!("plugin-settings-{plugin_name}").into()),
            plugin_name,
            None,
            false,
            rows,
            cx,
        ));
    }

    stack.into_any_element()
}

fn render_plugin_setting_control(
    this: &SettingsWindow,
    setting: &PluginSetting,
    current: &Settings,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let key = setting.full_key();
    let value = setting.value(current);
    match &setting.kind {
        SettingKind::Boolean => {
            let on = value.as_bool().unwrap_or(false);
            gpuicn::switch::Switch::new(ElementId::Name(format!("plugin-setting:{key}").into()))
                .checked(on)
                .aria_label(setting.title.clone())
                .on_change(move |checked, _, cx| {
                    settings::set(cx, &key, json!(*checked));
                })
                .into_any_element()
        }
        SettingKind::Select(options) => {
            if options.len() <= 5 {
                use gpuicn::toggle_group::{ToggleGroup, ToggleGroupItem};
                let selected_idx = options
                    .iter()
                    .position(|(option, _)| *option == value)
                    .map(|idx| idx.to_string());
                let values: Vec<Value> = options.iter().map(|(v, _)| v.clone()).collect();
                let mut group =
                    ToggleGroup::new(ElementId::Name(format!("plugin-setting:{key}").into()))
                        .segmented(true);
                if let Some(sel) = selected_idx {
                    group = group.value([sel]);
                }
                for (index, (_, label)) in options.iter().enumerate() {
                    group = group.item(
                        ToggleGroupItem::new(
                            ElementId::Name(format!("plugin-setting:{key}:{index}").into()),
                            index.to_string(),
                        )
                        .aria_label(label.clone())
                        .child(label.clone()),
                    );
                }
                group
                    .on_change(move |picked, _, cx| {
                        if let Some(first) = picked.first()
                            && let Ok(idx) = first.parse::<usize>()
                            && let Some(option) = values.get(idx)
                        {
                            settings::set(cx, &key, option.clone());
                        }
                    })
                    .into_any_element()
            } else {
                h_flex()
                    .flex_wrap()
                    .max_w(px(300.))
                    .gap(px(4.))
                    .children(options.iter().enumerate().map(|(idx, (opt_val, label))| {
                        let active = *opt_val == value;
                        let key = key.clone();
                        let opt_val = opt_val.clone();
                        Button::new(
                            ElementId::Name(format!("plugin-setting:{key}:{idx}").into()),
                            label.clone(),
                        )
                        .size(ButtonSize::Compact)
                        .style(if active {
                            ButtonStyle::Tinted(TintColor::Accent)
                        } else {
                            ButtonStyle::Outlined
                        })
                        .on_click(move |_, _, cx| {
                            settings::set(cx, &key, opt_val.clone());
                        })
                    }))
                    .into_any_element()
            }
        }
        SettingKind::Text { .. } | SettingKind::Number { .. } => {
            let Some(input) = this.plugin_fields.get(&key) else {
                return div().into_any_element();
            };
            let width = if matches!(setting.kind, SettingKind::Number { .. }) {
                px(110.)
            } else {
                px(220.)
            };
            let submit_key = key.clone();
            div()
                .w(width)
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.editor_background)
                .on_action(cx.listener(move |this, _: &crate::chat::Submit, _, cx| {
                    this.commit_plugin_field(&submit_key, cx)
                }))
                .on_mouse_down_out(
                    cx.listener(move |this, _, _, cx| this.commit_plugin_field(&key, cx)),
                )
                .child(input.clone())
                .into_any_element()
        }
    }
}

pub fn is_gallery_item_installed(
    item: &NpmGalleryItem,
    installed: &[JsPackageEntry],
) -> bool {
    let prefix_at = format!("{}@", item.name);
    installed.iter().any(|entry| {
        let stripped = entry
            .source
            .trim()
            .strip_prefix("npm:")
            .unwrap_or(entry.source.trim());
        stripped == item.name || stripped.starts_with(&prefix_at)
    })
}

fn render_pi_native_plugins(
    this: &SettingsWindow,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    if is_pi_rs_only_blocked(this.selected_flavor(cx)) {
        return settings_pi_rs_only_banner(
            "plugins-native-pi-rs-only",
            t!("settings-plugins-track-native"),
            cx,
        );
    }

    let project = this.active_local_project(cx);
    let agent_dir = this.selected_agent_dir(cx);
    let project_trust = project
        .as_deref()
        .map(|p| crate::trust::evaluate(p, agent_dir.as_deref(), None))
        .unwrap_or(TrustState::NotRequired);
    let project_untrusted = matches!(project_trust, TrustState::Asked | TrustState::Untrusted);

    let untrusted_banner = (this.native_plugins_scope == PiPluginScope::Project && project_untrusted)
        .then(|| {
            let display = project
                .as_deref()
                .map(crate::sessions::display_path)
                .unwrap_or_default();
            let entity = cx.entity().downgrade();
            settings_untrusted_project_banner(
                "plugins-native-untrusted",
                display,
                move |_, cx| {
                    let _ = entity.update(cx, |this, cx| this.trust_active_project(cx));
                },
                cx,
            )
        });

    let security_note = h_flex()
        .w_full()
        .px(px(10.))
        .py(px(8.))
        .gap(px(8.))
        .rounded(px(6.))
        .bg(colors.warning_background)
        .child(
            Icon::new(IconName::Warning)
                .size(IconSize::Small)
                .color(Color::Warning),
        )
        .child(
            div().flex_1().min_w(px(0.)).child(
                Label::new(t!("settings-plugins-native-security"))
                    .size(LabelSize::XSmall)
                    .color(Color::Default),
            ),
        );

    let scope = this.native_plugins_scope;
    let blocked = scope == PiPluginScope::Project && project_untrusted;

    let toolbar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .flex_wrap()
        .child(
            Button::new("native-scope-global", t!("settings-scope-global"))
                .size(ButtonSize::Compact)
                .style(if scope == PiPluginScope::Global {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.native_plugins_scope = PiPluginScope::Global;
                    this.load_native_plugins_async(true, cx);
                    cx.notify();
                })),
        )
        .when(project.is_some(), |el| {
            el.child(
                Button::new("native-scope-project", t!("settings-scope-project"))
                    .size(ButtonSize::Compact)
                    .style(if scope == PiPluginScope::Project {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Outlined
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.native_plugins_scope = PiPluginScope::Project;
                        this.load_native_plugins_async(true, cx);
                        cx.notify();
                    })),
            )
        })
        .child(div().flex_1())
        .child(
            Button::new("native-sync", t!("settings-plugins-native-sync"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .disabled(this.native_plugins_busy || blocked)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.run_native_plugin_action(NativePluginAction::Sync { scope }, cx);
                })),
        )
        .child(
            Button::new("native-refresh", t!("settings-refresh"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .disabled(this.native_plugins_busy)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.load_native_plugins_async(true, cx);
                })),
        );

    let install_bar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .min_h(ui_px(28., cx))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.editor_background)
                .child(this.native_plugin_install_input.clone()),
        )
        .child(
            Button::new("native-install-btn", t!("settings-plugins-install"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Tinted(TintColor::Accent))
                .disabled(this.native_plugins_busy || blocked)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let source = this
                        .native_plugin_install_input
                        .read(cx)
                        .text()
                        .trim()
                        .to_string();
                    if !source.is_empty() {
                        this.run_native_plugin_action(
                            NativePluginAction::Install { source, scope },
                            cx,
                        );
                    }
                })),
        );

    let mut rows: Vec<AnyElement> = vec![
        security_note.into_any_element(),
        toolbar.into_any_element(),
        install_bar.into_any_element(),
    ];

    match this.native_plugins_slot.value.as_ref() {
        None => rows.push(
            Label::new(t!("settings-loading"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        ),
        Some(Err(err)) => rows.push(
            Label::new(err.clone())
                .size(LabelSize::XSmall)
                .color(Color::Warning)
                .into_any_element(),
        ),
        Some(Ok(list)) if list.is_empty() => rows.push(
            Label::new(t!("settings-plugins-native-empty"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        ),
        Some(Ok(list)) => {
            for (idx, entry) in list.iter().enumerate() {
                let id_rm = entry.id.clone();
                let entry_scope = entry.scope;
                rows.push(
                    h_flex()
                        .w_full()
                        .gap(px(10.))
                        .items_center()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(2.))
                                .child(
                                    h_flex()
                                        .gap(px(6.))
                                        .items_center()
                                        .flex_wrap()
                                        .child(
                                            Label::new(entry.id.clone())
                                                .size(LabelSize::Small)
                                                .weight(FontWeight::SEMIBOLD),
                                        )
                                        .child(
                                            Badge::new(entry.version.clone())
                                                .variant(BadgeVariant::Secondary),
                                        )
                                        .child(
                                            Badge::new(entry.kind.clone())
                                                .variant(BadgeVariant::Outline),
                                        ),
                                )
                                .child(
                                    Label::new(entry.source.clone())
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted)
                                        .truncate(),
                                ),
                        )
                        .child(
                            Button::new(
                                ElementId::Name(format!("native-remove-{idx}").into()),
                                t!("settings-delete"),
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Subtle)
                            .disabled(this.native_plugins_busy || blocked)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.run_native_plugin_action(
                                    NativePluginAction::Remove {
                                        id: id_rm.clone(),
                                        scope: entry_scope,
                                    },
                                    cx,
                                );
                            })),
                        )
                        .into_any_element(),
                );
            }
        }
    }

    v_flex()
        .w_full()
        .gap(px(12.))
        .children(untrusted_banner)
        .child(settings_section(
            "plugins-native",
            t!("settings-plugins-track-native"),
            Some(t!("settings-plugins-native-about")),
            this.is_section_highlighted("plugins-native"),
            rows,
            cx,
        ))
        .into_any_element()
}

fn render_pi_js_packages(
    this: &SettingsWindow,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let project = this.active_local_project(cx);
    let agent_dir = this.selected_agent_dir(cx);
    let project_trust = project
        .as_deref()
        .map(|p| crate::trust::evaluate(p, agent_dir.as_deref(), None))
        .unwrap_or(TrustState::NotRequired);
    let project_untrusted = matches!(project_trust, TrustState::Asked | TrustState::Untrusted);

    let untrusted_banner = project_untrusted.then(|| {
        let display = project
            .as_deref()
            .map(crate::sessions::display_path)
            .unwrap_or_default();
        let entity = cx.entity().downgrade();
        settings_untrusted_project_banner(
            "plugins-js-untrusted",
            display,
            move |_, cx| {
                let _ = entity.update(cx, |this, cx| this.trust_active_project(cx));
            },
            cx,
        )
    });

    let node_host_banner = (this.selected_flavor(cx) == Some(PiFlavor::PiRs)).then(|| {
        h_flex()
            .w_full()
            .px(px(12.))
            .py(px(8.))
            .gap(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(colors.info.opacity(0.4))
            .bg(colors.info_background)
            .child(
                Icon::new(IconName::Info)
                    .size(IconSize::Small)
                    .color(Color::Accent),
            )
            .child(
                div().flex_1().min_w(px(0.)).child(
                    Label::new(t!("settings-plugins-js-node-notice"))
                        .size(LabelSize::XSmall)
                        .color(Color::Default),
                ),
            )
    });

    let scope = this.js_packages_scope;
    let project_install_blocked = scope == PiPluginScope::Project && project_untrusted;
    let installed_list: Vec<JsPackageEntry> = this
        .js_packages_slot
        .value
        .as_ref()
        .and_then(|res| res.as_ref().ok())
        .cloned()
        .unwrap_or_default();

    let install_bar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .flex_wrap()
        .child(
            div()
                .flex_1()
                .min_w(px(200.))
                .min_h(ui_px(28., cx))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.editor_background)
                .child(this.js_package_install_input.clone()),
        )
        .child(
            Button::new("js-pkg-scope-global", t!("settings-scope-global"))
                .size(ButtonSize::Compact)
                .style(if scope == PiPluginScope::Global {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.js_packages_scope = PiPluginScope::Global;
                    cx.notify();
                })),
        )
        .when(project.is_some(), |el| {
            el.child(
                Button::new("js-pkg-scope-project", t!("settings-scope-project"))
                    .size(ButtonSize::Compact)
                    .style(if scope == PiPluginScope::Project {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Outlined
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.js_packages_scope = PiPluginScope::Project;
                        cx.notify();
                    })),
            )
        })
        .child(
            Button::new("js-pkg-install", t!("settings-plugins-install"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Tinted(TintColor::Accent))
                .disabled(this.js_packages_busy || project_install_blocked)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let source = this
                        .js_package_install_input
                        .read(cx)
                        .text()
                        .trim()
                        .to_string();
                    if !source.is_empty() {
                        this.run_js_package_action(JsPackageAction::Install { source, scope }, cx);
                    }
                })),
        )
        .child(
            Button::new("js-pkg-update-all", t!("settings-plugins-update-all"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .disabled(this.js_packages_busy)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.run_js_package_action(JsPackageAction::UpdateAll, cx);
                })),
        )
        .child(
            Button::new("js-pkg-refresh", t!("settings-refresh"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .disabled(this.js_packages_busy)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.load_js_packages_async(true, cx);
                })),
        );

    let mut installed_rows: Vec<AnyElement> = vec![install_bar.into_any_element()];

    match this.js_packages_slot.value.as_ref() {
        None => installed_rows.push(
            Label::new(t!("settings-loading"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        ),
        Some(Err(err)) => installed_rows.push(
            Label::new(err.clone())
                .size(LabelSize::XSmall)
                .color(Color::Warning)
                .into_any_element(),
        ),
        Some(Ok(list)) if list.is_empty() => installed_rows.push(
            Label::new(t!("settings-plugins-js-empty"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        ),
        Some(Ok(list)) => {
            for (idx, pkg) in list.iter().enumerate() {
                let src_upd = pkg.source.clone();
                let src_rm = pkg.source.clone();
                let pkg_scope = pkg.scope;
                let has_update = pkg.latest_version.is_some();
                let scope_label = match pkg.scope {
                    PiPluginScope::Global => t!("settings-scope-global"),
                    PiPluginScope::Project => t!("settings-scope-project"),
                };
                installed_rows.push(
                    h_flex()
                        .w_full()
                        .gap(px(10.))
                        .items_center()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(3.))
                                .child(
                                    h_flex()
                                        .gap(px(6.))
                                        .items_center()
                                        .flex_wrap()
                                        .child(
                                            Label::new(pkg.source.clone())
                                                .size(LabelSize::Small)
                                                .weight(FontWeight::MEDIUM),
                                        )
                                        .child(
                                            Badge::new(scope_label)
                                                .variant(BadgeVariant::Secondary),
                                        )
                                        .when(pkg.is_object_form, |el| {
                                            el.child(
                                                Badge::new(t!("settings-plugins-js-object-badge"))
                                                    .variant(BadgeVariant::Outline),
                                            )
                                        })
                                        .when(pkg.autoload == Some(false), |el| {
                                            el.child(
                                                Badge::new("autoload: false")
                                                    .variant(BadgeVariant::Outline),
                                            )
                                        })
                                        .when_some(pkg.latest_version.clone(), |el, latest| {
                                            let cur = pkg
                                                .installed_version
                                                .as_deref()
                                                .unwrap_or("?");
                                            el.child(
                                                Badge::new(format!("{cur} → {latest}"))
                                                    .variant(BadgeVariant::Default),
                                            )
                                        }),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .gap(px(6.))
                                .when(has_update, |el| {
                                    el.child(
                                        Button::new(
                                            ElementId::Name(format!("js-pkg-upd-{idx}").into()),
                                            t!("settings-plugins-update"),
                                        )
                                        .size(ButtonSize::Compact)
                                        .style(ButtonStyle::Tinted(TintColor::Accent))
                                        .disabled(this.js_packages_busy)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.run_js_package_action(
                                                JsPackageAction::UpdateSingle {
                                                    source: src_upd.clone(),
                                                },
                                                cx,
                                            );
                                        })),
                                    )
                                })
                                .child(
                                    Button::new(
                                        ElementId::Name(format!("js-pkg-rm-{idx}").into()),
                                        t!("settings-delete"),
                                    )
                                    .size(ButtonSize::Compact)
                                    .style(ButtonStyle::Subtle)
                                    .disabled(this.js_packages_busy)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_js_package(pkg_scope, src_rm.clone(), cx);
                                    })),
                                ),
                        )
                        .into_any_element(),
                );
            }
        }
    }

    let installed_section = settings_section(
        "plugins-packages",
        t!("settings-plugins-track-js"),
        Some(t!("settings-plugins-js-about")),
        this.is_section_highlighted("plugins-packages"),
        installed_rows,
        cx,
    );

    // npm pi-package Gallery section
    let gallery_bar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .child(
            h_flex()
                .flex_1()
                .min_w(px(0.))
                .min_h(ui_px(28., cx))
                .px(px(8.))
                .gap(px(6.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.editor_background)
                .child(
                    Icon::new(IconName::Search)
                        .size(IconSize::XSmall)
                        .color(Color::Muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(this.npm_gallery_search_input.clone()),
                ),
        )
        .child(
            Button::new("npm-gallery-search-btn", t!("settings-plugins-gallery-search"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .disabled(this.npm_gallery_loading)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.run_npm_gallery_search_now(cx);
                })),
        );

    let mut gallery_rows: Vec<AnyElement> = vec![gallery_bar.into_any_element()];

    if this.npm_gallery_loading {
        gallery_rows.push(
            Label::new(t!("settings-loading"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        );
    } else if let Some(res) = &this.npm_gallery_results {
        match res {
            Err(err) => gallery_rows.push(
                Label::new(err.clone())
                    .size(LabelSize::XSmall)
                    .color(Color::Warning)
                    .into_any_element(),
            ),
            Ok(items) if items.is_empty() => gallery_rows.push(
                Label::new(t!("settings-plugins-gallery-empty"))
                    .size(LabelSize::Small)
                    .color(Color::Muted)
                    .into_any_element(),
            ),
            Ok(items) => {
                for (idx, item) in items.iter().enumerate() {
                    let already = is_gallery_item_installed(item, &installed_list);
                    let src_install = item.source.clone();
                    gallery_rows.push(
                        h_flex()
                            .w_full()
                            .gap(px(10.))
                            .items_center()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .gap(px(2.))
                                    .child(
                                        h_flex()
                                            .gap(px(6.))
                                            .items_center()
                                            .child(
                                                Label::new(item.name.clone())
                                                    .size(LabelSize::Small)
                                                    .weight(FontWeight::MEDIUM),
                                            )
                                            .child(
                                                Badge::new(item.version.clone())
                                                    .variant(BadgeVariant::Secondary),
                                            ),
                                    )
                                    .when(!item.description.is_empty(), |el| {
                                        el.child(
                                            Label::new(item.description.clone())
                                                .size(LabelSize::XSmall)
                                                .color(Color::Muted),
                                        )
                                    }),
                            )
                            .child(if already {
                                Badge::new(t!("settings-plugins-installed"))
                                    .variant(BadgeVariant::Outline)
                                    .into_any_element()
                            } else {
                                Button::new(
                                    ElementId::Name(format!("npm-gallery-inst-{idx}").into()),
                                    t!("settings-plugins-install"),
                                )
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Tinted(TintColor::Accent))
                                .disabled(this.js_packages_busy || project_install_blocked)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.run_js_package_action(
                                        JsPackageAction::Install {
                                            source: src_install.clone(),
                                            scope,
                                        },
                                        cx,
                                    );
                                }))
                                .into_any_element()
                            })
                            .into_any_element(),
                    );
                }
            }
        }
    }

    let gallery_section = settings_section(
        "plugins-npm-gallery",
        t!("settings-plugins-gallery-title"),
        Some(t!("settings-plugins-gallery-about")),
        false,
        gallery_rows,
        cx,
    );

    v_flex()
        .w_full()
        .gap(px(14.))
        .children(untrusted_banner)
        .children(node_host_banner)
        .child(installed_section)
        .child(gallery_section)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn app_plugin_setting_validation_reverts_out_of_range_numbers() {
        let setting = PluginSetting {
            plugin_id: "demo".into(),
            key: "port".into(),
            title: "Port".into(),
            description: None,
            kind: SettingKind::Number {
                min: Some(1.0),
                max: Some(65535.0),
            },
            default: json!(7319),
        };
        let current = json!(7319);

        assert_eq!(
            evaluate_plugin_field_commit(&setting, &current, "99999"),
            PluginFieldCommit::Revert {
                revert_to: "7319".into(),
                bad_text: "99999".into(),
            }
        );
        assert_eq!(
            evaluate_plugin_field_commit(&setting, &current, "0"),
            PluginFieldCommit::Revert {
                revert_to: "7319".into(),
                bad_text: "0".into(),
            }
        );
        assert_eq!(
            evaluate_plugin_field_commit(&setting, &current, "not-a-number"),
            PluginFieldCommit::Revert {
                revert_to: "7319".into(),
                bad_text: "not-a-number".into(),
            }
        );
        assert_eq!(
            evaluate_plugin_field_commit(&setting, &current, "8080"),
            PluginFieldCommit::Save(json!(8080))
        );
        assert_eq!(
            evaluate_plugin_field_commit(&setting, &current, "7319"),
            PluginFieldCommit::Unchanged
        );
    }

    #[test]
    fn marks_npm_gallery_items_already_installed() {
        use crate::pi_config::plugins::{JsPackageEntry, NpmGalleryItem, PiPluginScope};

        let item = NpmGalleryItem {
            name: "@pi/subagents".into(),
            version: "2.0.0".into(),
            description: "Subagents".into(),
            source: "npm:@pi/subagents".into(),
            homepage: None,
        };
        let exact = vec![JsPackageEntry {
            source: "npm:@pi/subagents".into(),
            scope: PiPluginScope::Global,
            is_object_form: false,
            autoload: None,
            installed_version: None,
            latest_version: None,
        }];
        let pinned = vec![JsPackageEntry {
            source: "npm:@pi/subagents@1.0.0".into(),
            scope: PiPluginScope::Global,
            is_object_form: false,
            autoload: None,
            installed_version: None,
            latest_version: None,
        }];
        let other = vec![JsPackageEntry {
            source: "npm:@pi/subagents-extra".into(),
            scope: PiPluginScope::Global,
            is_object_form: false,
            autoload: None,
            installed_version: None,
            latest_version: None,
        }];

        assert!(is_gallery_item_installed(&item, &exact));
        assert!(is_gallery_item_installed(&item, &pinned));
        assert!(!is_gallery_item_installed(&item, &other));
    }
}
