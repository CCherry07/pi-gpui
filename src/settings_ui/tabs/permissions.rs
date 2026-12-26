//! Permissions tab: global `defaultMode`, live active-session permission mode
//! (with `Legacy Pi` fallback), and declarative `Deny > Ask > Allow` rules.

use gpui::{AnyElement, Context, ElementId, FontWeight, SharedString, Window, div, prelude::*, px};

use crate::chat::permissions::PermissionMode;
use crate::pi_config::permissions::{PermissionRuleBucket, PermissionRuleSet, StoredPermissionsConfig};
use crate::settings::Settings;
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::settings_section;
use crate::ui::prelude::*;

const QUICK_RULE_PRESETS: &[(PermissionRuleBucket, &str)] = &[
    (PermissionRuleBucket::Deny, "Bash(rm -rf *)"),
    (PermissionRuleBucket::Deny, "Bash(git push --force *)"),
    (PermissionRuleBucket::Ask, "Write(.env*)"),
    (PermissionRuleBucket::Allow, "Bash(git status)"),
];

/// Returns true only when `chat_workspace` is a local workspace owned by `selected_setup`.
pub fn live_chat_matches_selected_setup(
    chat_workspace: &std::path::Path,
    selected_setup: &crate::setups::SetupKey,
    settings: &Settings,
) -> bool {
    !crate::remote_path::is_remote(chat_workspace)
        && settings.setup_key(chat_workspace) == *selected_setup
}

/// Prefers the live connected session's rules (even when empty!) over stored disk rules.
pub fn effective_rules(
    live: Option<&PermissionRuleSet>,
    stored: &PermissionRuleSet,
) -> PermissionRuleSet {
    live.cloned().unwrap_or_else(|| stored.clone())
}

/// Validates and trims a declarative permission rule entered by the user.
pub fn normalize_rule_input(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(t!("settings-perm-rule-empty"));
    }
    Ok(trimmed.to_string())
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let settings = Settings::get(cx).clone();
    let agent_dir = this.selected_agent_dir(cx);
    let stored = this
        .permissions_ok()
        .cloned()
        .unwrap_or_else(StoredPermissionsConfig::default);
    let load_err = this.permissions_err().map(str::to_string);

    let active_chat = this
        .runtime
        .read(cx)
        .active_chat
        .as_ref()
        .and_then(|weak| weak.upgrade())
        .filter(|chat| {
            live_chat_matches_selected_setup(
                chat.read(cx).workspace_path(),
                &this.selected_setup,
                &settings,
            )
        });
    let live_info = active_chat.as_ref().map(|chat| {
        let view = chat.read(cx);
        (
            view.is_ready(),
            view.supports_permissions(),
            view.permission_mode(),
            view.permission_rules().clone(),
            view.workspace_path().to_path_buf(),
            view.workspace_preset_name().map(str::to_string),
        )
    });

    // Scope Extension Header (Global active, Project marked P1)
    let scope_header = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .child(
            gpuicn::badge::Badge::new(t!("settings-perm-scope-global"))
                .variant(gpuicn::badge::BadgeVariant::Default),
        )
        .child(
            gpuicn::badge::Badge::new(t!("settings-perm-scope-project-p1"))
                .variant(gpuicn::badge::BadgeVariant::Outline),
        )
        .when_some(agent_dir.as_ref(), |bar, dir| {
            bar.child(
                div().flex_1().min_w(px(0.)).child(
                    Label::new(crate::sessions::display_path(
                        &crate::pi_config::settings_file(dir),
                    ))
                    .size(LabelSize::XSmall)
                    .color(Color::Muted)
                    .truncate(),
                ),
            )
        });

    let err_banner = load_err.map(|error| {
        gpuicn::alert::Alert::new("permissions-load-err")
            .variant(gpuicn::alert::AlertVariant::Destructive)
            .description(error)
    });

    // 1. Global defaultMode section (`pi_config::permissions`)
    let current_default_mode = stored
        .default_mode
        .as_deref()
        .and_then(PermissionMode::from_wire);
    let global_mode_grid = v_flex().w_full().gap(px(8.)).children(
        PermissionMode::POPOVER_ORDER.into_iter().map(|mode| {
            let selected = current_default_mode == Some(mode);
            let tint = mode.tint(&colors);
            h_flex()
                .id(ElementId::Name(
                    format!("perm-default-mode-{}", mode.as_wire()).into(),
                ))
                .w_full()
                .px(px(10.))
                .py(px(8.))
                .gap(px(10.))
                .rounded(px(8.))
                .border_1()
                .border_color(if selected {
                    tint
                } else {
                    colors.border_variant
                })
                .bg(if selected {
                    colors.element_selected
                } else {
                    colors.element_background
                })
                .cursor_pointer()
                .hover(|s| s.bg(colors.element_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_default_permission_mode(Some(mode.as_wire().to_string()), cx);
                }))
                .child(
                    div()
                        .w(ui_px(8., cx))
                        .h(ui_px(8., cx))
                        .rounded_full()
                        .bg(tint),
                )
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
                                    Label::new(mode.title())
                                        .size(LabelSize::Small)
                                        .weight(FontWeight::MEDIUM),
                                )
                                .child(
                                    Label::new(mode.as_wire())
                                        .size(LabelSize::XSmall)
                                        .color(Color::Placeholder),
                                )
                                .when(mode.risk_level() >= 3, |bar| {
                                    bar.child(
                                        gpuicn::badge::Badge::new(t!("settings-perm-high-risk"))
                                            .variant(gpuicn::badge::BadgeVariant::Destructive),
                                    )
                                }),
                        )
                        .child(
                            Label::new(mode.description())
                                .size(LabelSize::XSmall)
                                .color(Color::Muted),
                        ),
                )
                .when(selected, |row| {
                    row.child(
                        Icon::new(IconName::Check)
                            .size(IconSize::Small)
                            .color(Color::Accent),
                    )
                })
        }),
    );

    let clear_default_btn = h_flex()
        .w_full()
        .justify_between()
        .items_center()
        .child(
            Label::new(match current_default_mode {
                Some(m) => t!("settings-perm-default-active", mode = m.title()),
                None => t!("settings-perm-default-unset"),
            })
            .size(LabelSize::XSmall)
            .color(Color::Muted),
        )
        .when(stored.default_mode.is_some(), |bar| {
            bar.child(
                Button::new("perm-default-clear", t!("settings-pi-default-clear"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Subtle)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_default_permission_mode(None, cx);
                    })),
            )
        });

    let global_mode_section = settings_section(
        "permissions-mode",
        t!("settings-perm-default-section"),
        Some(t!("settings-perm-default-section-about")),
        this.is_section_highlighted("permissions-mode"),
        vec![
            global_mode_grid.into_any_element(),
            clear_default_btn.into_any_element(),
        ],
        cx,
    );

    // 2. Active Session Live Mode (with Legacy Pi fallback)
    let live_section = {
        let rows: Vec<AnyElement> = match (&active_chat, &live_info) {
            (Some(chat), Some((ready, supports_perms, live_mode, _, ws, preset))) => {
                let ws_label = crate::sessions::display_path(ws);
                let subtitle_text = match preset {
                    Some(name) => format!("{ws_label} · {name}"),
                    None => ws_label,
                };
                if !*ready {
                    vec![
                        Label::new(t!("settings-perm-live-starting", workspace = subtitle_text))
                            .size(LabelSize::Small)
                            .color(Color::Muted)
                            .into_any_element(),
                    ]
                } else if !*supports_perms {
                    vec![
                        h_flex()
                            .w_full()
                            .gap(px(10.))
                            .items_center()
                            .child(
                                gpuicn::badge::Badge::new(t!("settings-perm-legacy-badge"))
                                    .variant(gpuicn::badge::BadgeVariant::Secondary),
                            )
                            .child(
                                div().flex_1().min_w(px(0.)).child(
                                    Label::new(t!("settings-perm-legacy-fallback"))
                                        .size(LabelSize::Small)
                                        .color(Color::Muted),
                                ),
                            )
                            .into_any_element(),
                    ]
                } else {
                    let chat_for_refresh = chat.clone();
                    let pills = h_flex().flex_wrap().gap(px(6.)).children(
                        PermissionMode::POPOVER_ORDER.into_iter().map(|mode| {
                            let active = *live_mode == mode;
                            let chat = chat.clone();
                            Button::new(
                                ElementId::Name(format!("live-perm-{}", mode.as_wire()).into()),
                                mode.short_label(),
                            )
                            .size(ButtonSize::Compact)
                            .style(if active {
                                ButtonStyle::Tinted(TintColor::Accent)
                            } else {
                                ButtonStyle::Outlined
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let res = chat.update(cx, |c, cx| c.apply_permission_mode(mode, cx));
                                if let Err(err) = res {
                                    this.notice = Some((err, Color::Warning));
                                    cx.notify();
                                }
                            }))
                        }),
                    );
                    vec![
                        h_flex()
                            .w_full()
                            .gap(px(8.))
                            .items_center()
                            .child(
                                div().flex_1().min_w(px(0.)).child(
                                    Label::new(subtitle_text)
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted)
                                        .truncate(),
                                ),
                            )
                            .child(
                                Button::new("live-perm-refresh", t!("settings-providers-refresh"))
                                    .size(ButtonSize::Compact)
                                    .style(ButtonStyle::Subtle)
                                    .on_click(move |_, _, cx| {
                                        chat_for_refresh
                                            .update(cx, |c, cx| c.refresh_permission_rules(cx));
                                    }),
                            )
                            .into_any_element(),
                        pills.into_any_element(),
                    ]
                }
            }
            _ => vec![
                Label::new(t!("settings-perm-live-offline"))
                    .size(LabelSize::Small)
                    .color(Color::Muted)
                    .into_any_element(),
            ],
        };
        settings_section(
            "permissions-live",
            t!("settings-perm-live-section"),
            Some(t!("settings-perm-live-section-about")),
            false,
            rows,
            cx,
        )
    };

    // 3. Declarative Rules (`Deny > Ask > Allow`)
    let live_rules_opt = active_chat
        .as_ref()
        .zip(live_info.as_ref())
        .filter(|(_, (ready, supports, _, _, _, _))| *ready && *supports)
        .map(|(_, (_, _, _, rules, _, _))| rules);

    let displayed_rules: PermissionRuleSet = effective_rules(live_rules_opt, &stored.rules);

    let bucket_selector = {
        use gpuicn::toggle_group::{ToggleGroup, ToggleGroupItem};
        let entity = cx.entity().downgrade();
        ToggleGroup::new("perm-rule-bucket")
            .segmented(true)
            .value([this.permission_rule_bucket.key().to_string()])
            .item(
                ToggleGroupItem::new("bucket-deny", "deny")
                    .aria_label(t!("settings-perm-bucket-deny"))
                    .child(t!("settings-perm-bucket-deny")),
            )
            .item(
                ToggleGroupItem::new("bucket-ask", "ask")
                    .aria_label(t!("settings-perm-bucket-ask"))
                    .child(t!("settings-perm-bucket-ask")),
            )
            .item(
                ToggleGroupItem::new("bucket-allow", "allow")
                    .aria_label(t!("settings-perm-bucket-allow"))
                    .child(t!("settings-perm-bucket-allow")),
            )
            .on_change(move |picked: &[SharedString], _, cx| {
                if let Some(first) = picked.first() {
                    let next = match first.as_ref() {
                        "ask" => PermissionRuleBucket::Ask,
                        "allow" => PermissionRuleBucket::Allow,
                        _ => PermissionRuleBucket::Deny,
                    };
                    let _ = entity.update(cx, |this, cx| {
                        this.permission_rule_bucket = next;
                        cx.notify();
                    });
                }
            })
    };

    let add_bar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .child(bucket_selector)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .rounded(px(6.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.editor_background)
                .on_action(cx.listener(|this, _: &crate::chat::Submit, _, cx| {
                    this.submit_permission_rule(cx);
                }))
                .child(this.permission_rule_input.clone()),
        )
        .child(
            Button::new("perm-add-rule", t!("settings-perm-add-rule"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Filled)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.submit_permission_rule(cx);
                })),
        );

    let presets_bar = h_flex()
        .w_full()
        .flex_wrap()
        .gap(px(6.))
        .items_center()
        .child(
            Label::new(t!("settings-perm-quick-presets"))
                .size(LabelSize::XSmall)
                .color(Color::Muted),
        )
        .children(QUICK_RULE_PRESETS.iter().enumerate().map(|(idx, (bucket, rule))| {
            let bucket = *bucket;
            let rule = (*rule).to_string();
            Button::new(
                ElementId::Name(format!("perm-preset-{idx}").into()),
                format!("+ {}: {rule}", bucket.key()),
            )
            .size(ButtonSize::Compact)
            .style(ButtonStyle::Subtle)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.mutate_permission_rule(true, bucket, &rule, cx);
            }))
        }));

    let mut rule_rows: Vec<AnyElement> = vec![
        v_flex()
            .w_full()
            .gap(px(8.))
            .child(add_bar)
            .child(presets_bar)
            .into_any_element(),
    ];

    for (bucket, label, variant, items) in [
        (
            PermissionRuleBucket::Deny,
            t!("settings-perm-bucket-deny"),
            gpuicn::badge::BadgeVariant::Destructive,
            &displayed_rules.deny,
        ),
        (
            PermissionRuleBucket::Ask,
            t!("settings-perm-bucket-ask"),
            gpuicn::badge::BadgeVariant::Secondary,
            &displayed_rules.ask,
        ),
        (
            PermissionRuleBucket::Allow,
            t!("settings-perm-bucket-allow"),
            gpuicn::badge::BadgeVariant::Outline,
            &displayed_rules.allow,
        ),
    ] {
        let mut bucket_block = v_flex().w_full().gap(px(6.)).child(
            h_flex()
                .gap(px(6.))
                .items_center()
                .child(gpuicn::badge::Badge::new(label).variant(variant))
                .child(
                    Label::new(items.len().to_string())
                        .size(LabelSize::XSmall)
                        .color(Color::Muted),
                ),
        );
        if items.is_empty() {
            bucket_block = bucket_block.child(
                Label::new(t!("settings-perm-bucket-empty"))
                    .size(LabelSize::XSmall)
                    .color(Color::Placeholder),
            );
        } else {
            for (idx, rule) in items.iter().enumerate() {
                let rule_str = rule.clone();
                bucket_block = bucket_block.child(
                    h_flex()
                        .w_full()
                        .px(px(8.))
                        .py(px(5.))
                        .gap(px(8.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.element_background)
                        .child(
                            div().flex_1().min_w(px(0.)).child(
                                Label::new(rule.clone())
                                    .size(LabelSize::Small)
                                    .truncate(),
                            ),
                        )
                        .child(
                            IconButton::new(
                                ElementId::Name(
                                    format!("perm-rm-{}-{idx}", bucket.key()).into(),
                                ),
                                IconName::Close,
                            )
                            .size(ButtonSize::Compact)
                            .icon_size(IconSize::XSmall)
                            .tooltip(Tooltip::text(t!("settings-remove")))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mutate_permission_rule(false, bucket, &rule_str, cx);
                            })),
                        ),
                );
            }
        }
        rule_rows.push(bucket_block.into_any_element());
    }

    let rules_section = settings_section(
        "permissions-rules",
        t!("settings-perm-rules-section"),
        Some(t!("settings-perm-rules-section-about")),
        this.is_section_highlighted("permissions-rules"),
        rule_rows,
        cx,
    );

    v_flex()
        .w_full()
        .gap(px(16.))
        .child(scope_header)
        .children(err_banner)
        .child(global_mode_section)
        .child(live_section)
        .child(rules_section)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_input_validation_trims_and_rejects_empty() {
        assert_eq!(
            normalize_rule_input("  Bash(rm -rf *)  ").unwrap(),
            "Bash(rm -rf *)"
        );
        assert!(normalize_rule_input("").is_err());
        assert!(normalize_rule_input("   \t\n  ").is_err());
    }

    #[test]
    fn live_chat_gating_rejects_remote_and_mismatched_setups() {
        let mut settings = crate::settings::Settings::default();
        settings.pi_setups.push(crate::setups::PiSetup {
            name: "work".into(),
            projects: vec![std::path::PathBuf::from("/tmp/work-repo")],
            ..crate::setups::PiSetup::default()
        });
        assert!(live_chat_matches_selected_setup(
            std::path::Path::new("/tmp/default-repo"),
            &None,
            &settings,
        ));
        assert!(!live_chat_matches_selected_setup(
            std::path::Path::new("/tmp/work-repo"),
            &None,
            &settings,
        ));
        assert!(live_chat_matches_selected_setup(
            std::path::Path::new("/tmp/work-repo"),
            &Some("work".into()),
            &settings,
        ));
        assert!(!live_chat_matches_selected_setup(
            std::path::Path::new("/ssh:devbox:/srv/app"),
            &None,
            &settings,
        ));
    }

    #[test]
    fn effective_rules_keep_empty_live_set_over_stale_stored() {
        let stored = PermissionRuleSet {
            deny: vec!["Bash(rm -rf *)".into()],
            ask: Vec::new(),
            allow: Vec::new(),
        };
        let empty_live = PermissionRuleSet::default();
        assert_eq!(effective_rules(Some(&empty_live), &stored), empty_live);
        assert_eq!(effective_rules(None, &stored), stored);
    }
}
