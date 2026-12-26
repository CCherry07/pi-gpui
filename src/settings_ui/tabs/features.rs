//! Features tab: 7 first-party `pi-rs` feature flags with scoped precedence
//! (`Global` / `Project` / active `Workspace`), trust gating, and `UpstreamJs` downgrade.

use gpui::{AnyElement, Context, ElementId, FontWeight, Window, div, prelude::*, px};
use gpuicn::badge::{Badge, BadgeVariant};
use gpuicn::switch::Switch;

use crate::pi::PiFlavor;
use crate::pi_config::features::{EffectiveFeature, FeatureScope, FeatureSource};
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::{
    settings_pi_rs_only_banner, settings_section, settings_untrusted_project_banner,
};
use crate::trust::TrustState;
use crate::ui::prelude::*;

pub fn is_pi_rs_only_blocked(flavor: Option<PiFlavor>) -> bool {
    matches!(flavor, Some(PiFlavor::UpstreamJs))
}

pub fn features_cache_key(
    agent_dir: &std::path::Path,
    project: Option<&std::path::Path>,
    workspace_preset: Option<&str>,
) -> std::path::PathBuf {
    let proj_part = project
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let ws_part = workspace_preset.unwrap_or_default();
    agent_dir.join(format!("__feat__{proj_part}__ws__{ws_part}"))
}

pub fn resolve_active_workspace_preset(
    chat_workspace: &std::path::Path,
    active_project: Option<&std::path::Path>,
    selected_setup: &crate::setups::SetupKey,
    settings: &crate::settings::Settings,
    chat_preset: Option<&str>,
) -> Option<String> {
    if active_project != Some(chat_workspace) {
        return None;
    }
    if !crate::settings_ui::tabs::permissions::live_chat_matches_selected_setup(
        chat_workspace,
        selected_setup,
        settings,
    ) {
        return None;
    }
    chat_preset
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn feature_copy(key: &str) -> (String, String, IconName) {
    match key {
        "skills" => (
            t!("settings-feature-skills"),
            t!("settings-feature-skills-desc"),
            IconName::Tool,
        ),
        "promptTemplates" => (
            t!("settings-feature-prompt-templates"),
            t!("settings-feature-prompt-templates-desc"),
            IconName::File,
        ),
        "sessionTransfer" => (
            t!("settings-feature-session-transfer"),
            t!("settings-feature-session-transfer-desc"),
            IconName::Fork,
        ),
        "memory" => (
            t!("settings-feature-memory"),
            t!("settings-feature-memory-desc"),
            IconName::Thought,
        ),
        "subagents" => (
            t!("settings-feature-subagents"),
            t!("settings-feature-subagents-desc"),
            IconName::Sparkle,
        ),
        "schedule" => (
            t!("settings-feature-schedule"),
            t!("settings-feature-schedule-desc"),
            IconName::Refresh,
        ),
        "hashline" => (
            t!("settings-feature-hashline"),
            t!("settings-feature-hashline-desc"),
            IconName::Pencil,
        ),
        _ => (key.to_string(), String::new(), IconName::Settings),
    }
}

fn source_badge(feature: &EffectiveFeature, viewing_scope: &FeatureScope) -> (String, BadgeVariant) {
    match viewing_scope {
        FeatureScope::Global => match feature.global_override {
            Some(_) => (t!("settings-feature-source-global"), BadgeVariant::Default),
            None => (
                if feature.default_enabled {
                    t!("settings-feature-default-on")
                } else {
                    t!("settings-feature-default-off")
                },
                BadgeVariant::Secondary,
            ),
        },
        FeatureScope::Project => match feature.second_layer_override {
            Some(_) => (t!("settings-feature-source-project"), BadgeVariant::Default),
            None => (
                match feature.source {
                    FeatureSource::Global => t!("settings-feature-inherited-global"),
                    _ => t!("settings-feature-inherited"),
                },
                BadgeVariant::Secondary,
            ),
        },
        FeatureScope::Workspace(_) => match feature.second_layer_override {
            Some(_) => (
                t!("settings-feature-source-workspace"),
                BadgeVariant::Default,
            ),
            None => (
                match feature.source {
                    FeatureSource::Global => t!("settings-feature-inherited-global"),
                    _ => t!("settings-feature-inherited"),
                },
                BadgeVariant::Secondary,
            ),
        },
    }
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    if is_pi_rs_only_blocked(this.selected_flavor(cx)) {
        return settings_pi_rs_only_banner(
            "features-pi-rs-only",
            t!("settings-tab-features"),
            cx,
        );
    }

    let snapshot = match this.features_slot.value.as_ref() {
        Some(Ok(snap)) => snap.clone(),
        Some(Err(err)) => {
            return gpuicn::alert::Alert::new("features-load-error")
                .variant(gpuicn::alert::AlertVariant::Destructive)
                .description(err.clone())
                .into_any_element();
        }
        None => {
            return div()
                .py(px(24.))
                .child(
                    Label::new(t!("settings-loading"))
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                )
                .into_any_element();
        }
    };

    // Keep selected scope valid if second scope changed or disappeared.
    let active_scope = match (&this.feature_scope, &snapshot.second_scope) {
        (FeatureScope::Global, _) => FeatureScope::Global,
        (FeatureScope::Project, Some(FeatureScope::Project)) => FeatureScope::Project,
        (FeatureScope::Workspace(_), Some(FeatureScope::Workspace(ws))) => {
            FeatureScope::Workspace(ws.clone())
        }
        _ => FeatureScope::Global,
    };

    let untrusted_banner = (matches!(
        snapshot.project_trust,
        TrustState::Asked | TrustState::Untrusted
    ) && matches!(snapshot.second_scope, Some(FeatureScope::Project)))
    .then(|| {
        let project_display = this
            .active_local_project(cx)
            .map(|p| crate::sessions::display_path(&p))
            .unwrap_or_default();
        let entity = cx.entity().downgrade();
        settings_untrusted_project_banner(
            "features-untrusted-project",
            project_display,
            move |_, cx| {
                let _ = entity.update(cx, |this, cx| this.trust_active_project(cx));
            },
            cx,
        )
    });

    let project_write_blocked = active_scope == FeatureScope::Project
        && matches!(
            snapshot.project_trust,
            TrustState::Asked | TrustState::Untrusted
        );

    let preview_path = match &active_scope {
        FeatureScope::Global => snapshot.global_path.clone(),
        FeatureScope::Project | FeatureScope::Workspace(_) => snapshot
            .second_path
            .clone()
            .unwrap_or_else(|| snapshot.global_path.clone()),
    };
    let preview_title = preview_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "settings.json".to_string());

    let scope_bar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .flex_wrap()
        .child(
            Button::new("features-scope-global", t!("settings-scope-global"))
                .size(ButtonSize::Compact)
                .style(if active_scope == FeatureScope::Global {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.feature_scope = FeatureScope::Global;
                    cx.notify();
                })),
        )
        .when_some(snapshot.second_scope.clone(), |this_el, second| {
            let label = match &second {
                FeatureScope::Project => t!("settings-scope-project"),
                FeatureScope::Workspace(ws) => {
                    t!("settings-scope-workspace", name = ws.clone())
                }
                FeatureScope::Global => t!("settings-scope-global"),
            };
            let is_active = active_scope == second;
            let scope_for_click = second.clone();
            this_el.child(
                Button::new("features-scope-second", label)
                    .size(ButtonSize::Compact)
                    .style(if is_active {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Outlined
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.feature_scope = scope_for_click.clone();
                        cx.notify();
                    })),
            )
        })
        .child(div().flex_1())
        .child(
            Button::new("features-reset-scope", t!("settings-features-reset-scope"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .disabled(project_write_blocked)
                .on_click({
                    let scope = active_scope.clone();
                    cx.listener(move |this, _, _, cx| {
                        this.reset_feature_scope(scope.clone(), cx);
                    })
                }),
        )
        .child(
            Button::new("features-preview-file", t!("settings-preview"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_file_preview(preview_title.clone(), preview_path.clone(), window, cx);
                })),
        );

    let rows: Vec<AnyElement> = snapshot
        .features
        .iter()
        .map(|feature| {
            let (title, desc, icon) = feature_copy(feature.key);
            let (badge_text, badge_variant) = source_badge(feature, &active_scope);
            let checked = match &active_scope {
                FeatureScope::Global => feature
                    .global_override
                    .unwrap_or(feature.default_enabled),
                FeatureScope::Project | FeatureScope::Workspace(_) => feature.effective,
            };
            let has_override_in_scope = match &active_scope {
                FeatureScope::Global => feature.global_override.is_some(),
                FeatureScope::Project | FeatureScope::Workspace(_) => {
                    feature.second_layer_override.is_some()
                }
            };
            let show_higher_override_hint =
                active_scope == FeatureScope::Global && feature.overridden_by_higher_scope;

            let key_str = feature.key;
            let scope_for_toggle = active_scope.clone();
            let scope_for_reset = active_scope.clone();
            let entity = cx.entity().downgrade();

            h_flex()
                .w_full()
                .gap(px(12.))
                .items_center()
                .child(Icon::new(icon).size(IconSize::Small).color(Color::Muted))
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
                                    Label::new(title)
                                        .size(LabelSize::Small)
                                        .weight(FontWeight::MEDIUM),
                                )
                                .child(
                                    div()
                                        .px(px(6.))
                                        .py(px(1.))
                                        .rounded(px(4.))
                                        .bg(colors.element_background)
                                        .child(
                                            Label::new(format!("features.{}", feature.key))
                                                .size(LabelSize::XSmall)
                                                .color(Color::Muted),
                                        ),
                                )
                                .child(Badge::new(badge_text).variant(badge_variant))
                                .when(show_higher_override_hint, |this_el| {
                                    let hint = match &snapshot.second_scope {
                                        Some(FeatureScope::Workspace(_)) => {
                                            t!("settings-feature-overridden-workspace")
                                        }
                                        _ => t!("settings-feature-overridden-project"),
                                    };
                                    this_el.child(
                                        Label::new(hint)
                                            .size(LabelSize::XSmall)
                                            .color(Color::Warning),
                                    )
                                }),
                        )
                        .child(
                            Label::new(desc)
                                .size(LabelSize::XSmall)
                                .color(Color::Muted),
                        ),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .gap(px(8.))
                        .items_center()
                        .when(has_override_in_scope && !project_write_blocked, |this_el| {
                            this_el.child(
                                Button::new(
                                    ElementId::Name(format!("feature-reset-{key_str}").into()),
                                    t!("settings-feature-inherit"),
                                )
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.set_feature_flag(scope_for_reset.clone(), key_str, None, cx);
                                })),
                            )
                        })
                        .child(
                            Switch::new(ElementId::Name(format!("feature-switch-{key_str}").into()))
                                .checked(checked)
                                .disabled(project_write_blocked)
                                .on_change(move |next, _, cx| {
                                    let _ = entity.update(cx, |this, cx| {
                                        this.set_feature_flag(
                                            scope_for_toggle.clone(),
                                            key_str,
                                            Some(*next),
                                            cx,
                                        );
                                    });
                                }),
                        ),
                )
                .into_any_element()
        })
        .collect();

    let mut section_rows = vec![scope_bar.into_any_element()];
    section_rows.extend(rows);

    v_flex()
        .w_full()
        .gap(px(12.))
        .children(untrusted_banner)
        .child(settings_section(
            "features-flags",
            t!("settings-features-section"),
            Some(t!("settings-features-section-about")),
            this.is_section_highlighted("features-flags"),
            section_rows,
            cx,
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_js_flavor_triggers_pi_rs_downgrade_while_pi_rs_allows_editing() {
        assert!(is_pi_rs_only_blocked(Some(PiFlavor::UpstreamJs)));
        assert!(!is_pi_rs_only_blocked(Some(PiFlavor::PiRs)));
        assert!(!is_pi_rs_only_blocked(None));
    }

    #[test]
    fn active_workspace_preset_resolves_for_matching_setup_and_busts_cache_key() {
        let settings = crate::settings::Settings::default();
        let proj = std::path::PathBuf::from("/tmp/my-repo");
        let agent = std::path::PathBuf::from("/tmp/agent");

        assert_eq!(
            resolve_active_workspace_preset(&proj, Some(&proj), &None, &settings, Some("fast"))
                .as_deref(),
            Some("fast")
        );
        assert_eq!(
            resolve_active_workspace_preset(
                std::path::Path::new("/tmp/other-repo"),
                Some(&proj),
                &None,
                &settings,
                Some("fast")
            ),
            None
        );
        assert_eq!(
            resolve_active_workspace_preset(
                &proj,
                Some(&proj),
                &Some("other-setup".into()),
                &settings,
                Some("fast")
            ),
            None
        );
        assert_ne!(
            features_cache_key(&agent, Some(&proj), None),
            features_cache_key(&agent, Some(&proj), Some("fast"))
        );
    }
}
