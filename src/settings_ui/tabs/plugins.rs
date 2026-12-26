//! Plugins & Packages tab: 3-track switcher (`App Plugins` fully functional in
//! P0; `Pi Native Plugins` & `Pi JS Packages` honest P1 placeholders).

use gpui::{AnyElement, Context, ElementId, FontWeight, Window, div, prelude::*, px};
use serde_json::{Value, json};

use crate::app_bridge::SettingsTab;
use crate::plugins::{PluginRegistry, PluginSetting, SettingKind};
use crate::settings::{self, Settings};
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::{settings_row, settings_section};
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
        PluginTrack::PiNativePlugins => render_pi_native_placeholder(cx),
        PluginTrack::PiJsPackages => render_pi_js_packages_placeholder(cx),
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
        (PluginTrack::AppPlugins, t!("settings-plugins-track-app"), None),
        (
            PluginTrack::PiNativePlugins,
            t!("settings-plugins-track-native"),
            Some("P1"),
        ),
        (
            PluginTrack::PiJsPackages,
            t!("settings-plugins-track-js"),
            Some("P1"),
        ),
    ];

    h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(8.))
        .children(tracks.into_iter().enumerate().map(|(idx, (track, label, badge))| {
            let selected = active == track;
            let text = match badge {
                Some(phase) => format!("{label} ({phase})"),
                None => label,
            };
            Button::new(ElementId::Name(format!("plugin-track-{idx}").into()), text)
                .size(ButtonSize::Compact)
                .style(if selected {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.plugin_track = track;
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

fn render_pi_native_placeholder(cx: &mut Context<SettingsWindow>) -> AnyElement {
    let colors = cx.theme().colors.clone();
    v_flex()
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
                    gpuicn::badge::Badge::new("P1")
                        .variant(gpuicn::badge::BadgeVariant::Secondary),
                )
                .child(
                    Label::new(t!("settings-plugins-track-native"))
                        .size(LabelSize::Default)
                        .weight(FontWeight::SEMIBOLD),
                ),
        )
        .child(
            Label::new(t!("settings-plugins-native-p1-summary"))
                .size(LabelSize::Small)
                .color(Color::Muted),
        )
        .child(
            h_flex().pt(px(4.)).child(
                Button::new("plugins-jump-setups", t!("settings-plugins-jump-setups"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.select_tab(SettingsTab::PiSetups, None, cx);
                    })),
            ),
        )
        .into_any_element()
}

fn render_pi_js_packages_placeholder(cx: &mut Context<SettingsWindow>) -> AnyElement {
    let colors = cx.theme().colors.clone();
    v_flex()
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
                    gpuicn::badge::Badge::new("P1")
                        .variant(gpuicn::badge::BadgeVariant::Secondary),
                )
                .child(
                    Label::new(t!("settings-plugins-track-js"))
                        .size(LabelSize::Default)
                        .weight(FontWeight::SEMIBOLD),
                ),
        )
        .child(
            Label::new(t!("settings-plugins-js-p1-summary"))
                .size(LabelSize::Small)
                .color(Color::Muted),
        )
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
}
