//! Composer tab: send key, post-turn action bar, default model/thinking, and dictation plugin slot.

use gpui::{AnyElement, Context, ElementId, Window, prelude::*, px};
use serde_json::json;

use super::super::SettingsWindow;
use super::super::components::{settings_row, settings_section};
use crate::app_bridge::SettingsTab;
use crate::pi_config::defaults::{self, THINKING_LEVELS};
use crate::settings::{self, PostTurnActionBar, SendKey, Settings};
use crate::ui::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelChoice {
    /// `None` clears `defaultProvider`/`defaultModel` back to Pi default.
    pub value: Option<(String, String)>,
    pub label: String,
    pub saved_only: bool,
}

/// Builds model choices for the Composer defaults picker, ALWAYS placing
/// "Pi Default (clear override)" first even when no live session is connected.
pub fn build_model_choices(
    available: &[(String, String, String)],
    saved_provider: Option<&str>,
    saved_model: Option<&str>,
) -> Vec<ModelChoice> {
    let mut choices = vec![ModelChoice {
        value: None,
        label: t!("settings-pi-default-clear"),
        saved_only: false,
    }];
    let mut seen_saved = false;
    for (provider, id, display) in available {
        let is_saved = saved_provider == Some(provider.as_str())
            && saved_model == Some(id.as_str());
        if is_saved {
            seen_saved = true;
        }
        let label = if display.is_empty() || display == id {
            format!("{provider}/{id}")
        } else {
            format!("{display} ({provider})")
        };
        choices.push(ModelChoice {
            value: Some((provider.clone(), id.clone())),
            label,
            saved_only: false,
        });
    }
    if !seen_saved
        && let (Some(provider), Some(model)) = (saved_provider, saved_model)
        && !provider.trim().is_empty()
        && !model.trim().is_empty()
    {
        choices.push(ModelChoice {
            value: Some((provider.to_string(), model.to_string())),
            label: format!("{provider}/{model}"),
            saved_only: true,
        });
    }
    choices
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let settings = Settings::get(cx).clone();
    this.ensure_agent_defaults_loaded(cx);

    // 1. Sending
    let send_key_control = h_flex().gap(px(4.)).children(SendKey::OPTIONS.into_iter().map(|opt| {
        let active = settings.send_key == opt;
        let label = match opt {
            SendKey::Return => t!("settings-send-key-return"),
            SendKey::ModReturn => crate::keys::in_text(&t!("settings-send-key-mod-return")),
        };
        Button::new(
            ElementId::Name(format!("send-key-{}", opt.setting()).into()),
            label,
        )
        .size(ButtonSize::Compact)
        .style(if active {
            ButtonStyle::Tinted(TintColor::Accent)
        } else {
            ButtonStyle::Subtle
        })
        .on_click(move |_, _, cx| {
            settings::set(cx, "send_key", json!(opt.setting()));
        })
    }));

    let sending_section = settings_section(
        "composer-sending",
        t!("settings-search-send-key"),
        None,
        this.is_section_highlighted("composer-sending"),
        vec![settings_row(
            t!("settings-send-key-title"),
            t!("settings-send-key-about"),
            send_key_control.into_any_element(),
        )],
        cx,
    );

    // 2. Post-Turn Action Bar
    let bar = settings.post_turn_action_bar;
    let save_bar = |next: PostTurnActionBar, cx: &mut gpui::App| {
        settings::set(cx, "post_turn_action_bar", next.to_json());
    };
    let post_turn_section = settings_section(
        "composer-post-turn",
        t!("settings-search-post-turn"),
        None,
        this.is_section_highlighted("composer-post-turn"),
        vec![
            settings_row(
                t!("settings-post-turn-enabled"),
                t!("settings-post-turn-enabled-about"),
                Button::new(
                    "post-turn-master",
                    if bar.enabled {
                        t!("settings-enabled")
                    } else {
                        t!("settings-disabled")
                    },
                )
                .size(ButtonSize::Compact)
                .style(if bar.enabled {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(move |_, _, cx| {
                    save_bar(
                        PostTurnActionBar {
                            enabled: !bar.enabled,
                            ..bar
                        },
                        cx,
                    );
                })
                .into_any_element(),
            ),
            settings_row(
                t!("chat-post-turn-review"),
                t!("settings-post-turn-review-about"),
                Button::new(
                    "post-turn-review-switch",
                    if bar.review_changes {
                        t!("settings-enabled")
                    } else {
                        t!("settings-disabled")
                    },
                )
                .size(ButtonSize::Compact)
                .disabled(!bar.enabled)
                .style(if bar.enabled && bar.review_changes {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(move |_, _, cx| {
                    save_bar(
                        PostTurnActionBar {
                            review_changes: !bar.review_changes,
                            ..bar
                        },
                        cx,
                    );
                })
                .into_any_element(),
            ),
            settings_row(
                t!("panel-terminal"),
                t!("settings-post-turn-terminal-about"),
                Button::new(
                    "post-turn-terminal-switch",
                    if bar.terminal {
                        t!("settings-enabled")
                    } else {
                        t!("settings-disabled")
                    },
                )
                .size(ButtonSize::Compact)
                .disabled(!bar.enabled)
                .style(if bar.enabled && bar.terminal {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(move |_, _, cx| {
                    save_bar(
                        PostTurnActionBar {
                            terminal: !bar.terminal,
                            ..bar
                        },
                        cx,
                    );
                })
                .into_any_element(),
            ),
        ],
        cx,
    );

    // 3. Defaults for New Sessions (<agent_dir>/settings.json)
    let agent_dir = this.selected_agent_dir(cx);
    let current_defaults = this.agent_defaults_ok().cloned().unwrap_or_default();
    let defaults_err = this.agent_defaults_err().map(str::to_string);
    let available_models = this
        .runtime
        .read(cx)
        .active_chat
        .as_ref()
        .and_then(|weak| weak.upgrade())
        .map(|chat| chat.read(cx).available_models_snapshot())
        .unwrap_or_default();
    let model_choices = build_model_choices(
        &available_models,
        current_defaults.default_provider.as_deref(),
        current_defaults.default_model.as_deref(),
    );

    let thinking_pills = h_flex()
        .flex_wrap()
        .gap(px(4.))
        .child(
            Button::new("default-thinking-pi", t!("settings-pi-default-clear"))
                .size(ButtonSize::Compact)
                .style(if current_defaults.default_thinking_level.is_none() {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(dir) = this.selected_agent_dir(cx) {
                        this.apply_agent_defaults_result(defaults::set_thinking_level(&dir, None), cx);
                    }
                })),
        )
        .children(THINKING_LEVELS.iter().copied().map(|level| {
            let active = current_defaults.default_thinking_level.as_deref() == Some(level);
            Button::new(ElementId::Name(format!("default-thinking-{level}").into()), level)
                .size(ButtonSize::Compact)
                .style(if active {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(dir) = this.selected_agent_dir(cx) {
                        this.apply_agent_defaults_result(
                            defaults::set_thinking_level(&dir, Some(level)),
                            cx,
                        );
                    }
                }))
        }));

    let model_pills = h_flex().flex_wrap().gap(px(4.)).children(
        model_choices.into_iter().enumerate().map(|(ix, choice)| {
            let active = match (&choice.value, &current_defaults.default_provider, &current_defaults.default_model) {
                (None, None, None) => true,
                (Some((p, m)), Some(sp), Some(sm)) => p == sp && m == sm,
                _ => false,
            };
            let target = choice.value.clone();
            Button::new(ElementId::Name(format!("default-model-{ix}").into()), choice.label)
                .size(ButtonSize::Compact)
                .style(if active {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(dir) = this.selected_agent_dir(cx) {
                        let pair = target
                            .as_ref()
                            .map(|(p, m)| (p.as_str(), m.as_str()));
                        this.apply_agent_defaults_result(
                            defaults::set_default_model(&dir, pair),
                            cx,
                        );
                    }
                }))
        }),
    );

    let mut default_rows = Vec::new();
    if let Some(err) = defaults_err {
        default_rows.push(
            gpuicn::alert::Alert::new("composer-defaults-error")
                .variant(gpuicn::alert::AlertVariant::Destructive)
                .description(err)
                .into_any_element(),
        );
    }
    default_rows.push(settings_row(
        t!("settings-default-thinking"),
        t!("settings-default-thinking-about"),
        thinking_pills.into_any_element(),
    ));
    default_rows.push(settings_row(
        t!("settings-default-model"),
        if available_models.is_empty() {
            t!("settings-default-model-offline-about")
        } else {
            t!("settings-default-model-about")
        },
        model_pills.into_any_element(),
    ));
    if let Some(dir) = agent_dir {
        let cfg_path = crate::pi_config::settings_file(&dir);
        default_rows.push(settings_row(
            t!("settings-agent-settings-file"),
            crate::sessions::display_path(&cfg_path),
            Button::new("composer-preview-agent-settings", t!("settings-preview-json"))
                .icon(IconName::File)
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_file_preview("settings.json", cfg_path.clone(), window, cx);
                }))
                .into_any_element(),
        ));
    }

    let defaults_section = settings_section(
        "composer-defaults",
        t!("settings-search-agent-defaults"),
        None,
        this.is_section_highlighted("composer-defaults"),
        default_rows,
        cx,
    );

    // 4. Voice Dictation (App Plugin Slot)
    let dictation_plugin = this
        .runtime
        .read(cx)
        .plugins
        .as_ref()
        .and_then(|w| w.upgrade())
        .and_then(|registry| {
            registry
                .read(cx)
                .composer_commands()
                .find(|cmd| cmd.icon == IconName::Microphone)
                .map(|cmd| cmd.title.to_string())
        });
    let dictation_section = settings_section(
        "composer-dictation",
        t!("settings-dictation-title"),
        None,
        false,
        vec![settings_row(
            dictation_plugin
                .clone()
                .unwrap_or_else(|| t!("settings-dictation-none")),
            t!("settings-dictation-about"),
            Button::new("composer-open-plugins", t!("settings-tab-plugins"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.select_tab(SettingsTab::Plugins, None, cx);
                }))
                .into_any_element(),
        )],
        cx,
    );

    v_flex()
        .w_full()
        .gap(px(16.))
        .child(sending_section)
        .child(post_turn_section)
        .child(defaults_section)
        .child(dictation_section)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_options_always_include_pi_default_reset_even_when_offline() {
        let choices = build_model_choices(&[], Some("openai"), Some("bad-model"));
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0].value, None);
        assert!(!choices[0].label.trim().is_empty());
        assert_eq!(
            choices[1].value,
            Some(("openai".to_string(), "bad-model".to_string()))
        );
        assert!(choices[1].saved_only);
    }
}
