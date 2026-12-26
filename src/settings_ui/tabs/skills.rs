//! Skills tab: `enableSkillCommands`, multi-source `SKILL.md` catalog,
//! search + scope filters, `FilePreviewModal` preview, Inspector edit jump,
//! New Skill modal, Import picker, symlink-safe Trash, and Skill Directories.

use gpui::{
    AnyElement, Context, ElementId, Entity, FontWeight, MouseButton, Window, div, prelude::*, px,
};
use gpuicn::badge::{Badge, BadgeVariant};
use gpuicn::switch::Switch;

use crate::app_bridge::{AppBridge, HubCommand};
use crate::pi_config::skills::{NewSkillDraft, SkillEntry, SkillScope, slugify_skill_name};
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::{
    settings_row, settings_section, settings_untrusted_project_banner,
};
use crate::text_input::TextInput;
use crate::trust::TrustState;
use crate::ui::prelude::*;

const INITIAL_SKILLS_VISIBLE: usize = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkillScopeFilter {
    #[default]
    All,
    Global,
    Project,
}

pub struct NewSkillEditorState {
    pub scope: SkillScope,
    pub manual_only: bool,
    pub name_input: Entity<TextInput>,
    pub description_input: Entity<TextInput>,
    pub body_input: Entity<TextInput>,
    pub error: Option<String>,
}

impl NewSkillEditorState {
    pub fn new(scope: SkillScope, cx: &mut Context<SettingsWindow>) -> Self {
        Self {
            scope,
            manual_only: false,
            name_input: cx
                .new(|cx| TextInput::single_line(t!("settings-skills-new-name-placeholder"), cx)),
            description_input: cx
                .new(|cx| TextInput::single_line(t!("settings-skills-new-desc-placeholder"), cx)),
            body_input: cx.new(|cx| {
                let mut input = TextInput::new(t!("settings-skills-new-body-placeholder"), cx);
                input.set_text("# Instructions\n\nDescribe the workflow steps here.\n", cx);
                input
            }),
            error: None,
        }
    }

    pub fn build_draft(&self, cx: &gpui::App) -> NewSkillDraft {
        NewSkillDraft {
            name: self.name_input.read(cx).text().to_string(),
            scope: self.scope,
            description: self.description_input.read(cx).text().to_string(),
            manual_only: self.manual_only,
            body: self.body_input.read(cx).text().to_string(),
        }
    }
}

pub fn filter_skills<'a>(
    skills: &'a [SkillEntry],
    scope: SkillScopeFilter,
    query: &str,
) -> Vec<&'a SkillEntry> {
    let q = query.trim().to_ascii_lowercase();
    skills
        .iter()
        .filter(|skill| match scope {
            SkillScopeFilter::All => true,
            SkillScopeFilter::Global => skill.scope == SkillScope::Global,
            SkillScopeFilter::Project => skill.scope == SkillScope::Project,
        })
        .filter(|skill| {
            if q.is_empty() {
                return true;
            }
            skill.name.to_ascii_lowercase().contains(&q)
                || skill.slash_command.to_ascii_lowercase().contains(&q)
                || skill.description.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let snapshot = match this.skills_slot.value.as_ref() {
        Some(Ok(snap)) => snap.clone(),
        Some(Err(err)) => {
            return gpuicn::alert::Alert::new("skills-load-error")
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

    let untrusted_banner = matches!(
        snapshot.project_trust,
        TrustState::Asked | TrustState::Untrusted
    )
    .then(|| {
        let project_display = this
            .active_local_project(cx)
            .map(|p| crate::sessions::display_path(&p))
            .unwrap_or_default();
        let entity = cx.entity().downgrade();
        settings_untrusted_project_banner(
            "skills-untrusted-project",
            project_display,
            move |_, cx| {
                let _ = entity.update(cx, |this, cx| this.trust_active_project(cx));
            },
            cx,
        )
    });

    let entity_cmd = cx.entity().downgrade();
    let commands_section = settings_section(
        "skills-commands",
        t!("settings-skills-commands-section"),
        None,
        false,
        vec![settings_row(
            t!("settings-skills-enable-commands"),
            t!("settings-skills-enable-commands-desc"),
            Switch::new("skills-enable-commands-switch")
                .checked(snapshot.enable_skill_commands)
                .on_change(move |next, _, cx| {
                    let _ = entity_cmd.update(cx, |this, cx| {
                        this.set_enable_skill_commands(*next, cx);
                    });
                })
                .into_any_element(),
        )],
        cx,
    );

    let query = this.skills_search_input.read(cx).text().to_string();
    let filtered = filter_skills(&snapshot.skills, this.skills_scope_filter, &query);
    let total_filtered = filtered.len();
    let visible_limit = if this.skills_show_all {
        total_filtered
    } else {
        total_filtered.min(INITIAL_SKILLS_VISIBLE)
    };
    let has_project = this.active_local_project(cx).is_some();

    let toolbar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .flex_wrap()
        .child(
            h_flex()
                .w(px(200.))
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
                        .child(this.skills_search_input.clone()),
                ),
        )
        .child(
            Button::new("skills-filter-all", t!("settings-filter-all"))
                .size(ButtonSize::Compact)
                .style(if this.skills_scope_filter == SkillScopeFilter::All {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.skills_scope_filter = SkillScopeFilter::All;
                    cx.notify();
                })),
        )
        .child(
            Button::new("skills-filter-global", t!("settings-scope-global"))
                .size(ButtonSize::Compact)
                .style(if this.skills_scope_filter == SkillScopeFilter::Global {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.skills_scope_filter = SkillScopeFilter::Global;
                    cx.notify();
                })),
        )
        .when(has_project, |el| {
            el.child(
                Button::new("skills-filter-project", t!("settings-scope-project"))
                    .size(ButtonSize::Compact)
                    .style(if this.skills_scope_filter == SkillScopeFilter::Project {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Outlined
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.skills_scope_filter = SkillScopeFilter::Project;
                        cx.notify();
                    })),
            )
        })
        .child(div().flex_1())
        .child(
            Button::new("skills-refresh", t!("settings-refresh"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.load_skills_async(true, cx);
                })),
        )
        .child(
            Button::new("skills-import", t!("settings-skills-import"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(|this, _, _, cx| {
                    let scope = if this.skills_scope_filter == SkillScopeFilter::Project
                        && this.active_local_project(cx).is_some()
                    {
                        SkillScope::Project
                    } else {
                        SkillScope::Global
                    };
                    this.prompt_import_skill(scope, cx);
                })),
        )
        .child(
            Button::new("skills-new", t!("settings-skills-new"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Tinted(TintColor::Accent))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_new_skill_editor(window, cx);
                })),
        );

    let mut catalog_rows: Vec<AnyElement> = vec![toolbar.into_any_element()];

    if filtered.is_empty() {
        catalog_rows.push(
            div()
                .py(px(12.))
                .child(
                    Label::new(t!("settings-skills-empty"))
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                )
                .into_any_element(),
        );
    } else {
        for (idx, skill) in filtered.into_iter().take(visible_limit).enumerate() {
            let preview_path = skill.path.clone();
            let preview_title = skill.name.clone();
            let edit_path = skill.path.clone();
            let trash_skill = skill.clone();
            let confirm_key = skill.delete_path.clone();
            let is_confirm_trash = this
                .skill_confirm_trash
                .as_ref()
                .is_some_and(|p| p == &skill.delete_path);

            let row = v_flex()
                .w_full()
                .gap(px(4.))
                .child(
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
                                            Label::new(skill.name.clone())
                                                .size(LabelSize::Small)
                                                .weight(FontWeight::SEMIBOLD),
                                        )
                                        .child(
                                            div()
                                                .px(px(6.))
                                                .py(px(1.))
                                                .rounded(px(4.))
                                                .bg(colors.element_background)
                                                .child(
                                                    Label::new(skill.slash_command.clone())
                                                        .size(LabelSize::XSmall)
                                                        .color(Color::Accent),
                                                ),
                                        )
                                        .child(
                                            Badge::new(skill.source_label.clone())
                                                .variant(BadgeVariant::Secondary),
                                        )
                                        .when(skill.manual_only, |el| {
                                            el.child(
                                                Badge::new(t!("settings-skills-manual-only"))
                                                    .variant(BadgeVariant::Outline),
                                            )
                                        })
                                        .when(skill.shadowed, |el| {
                                            el.child(
                                                Badge::new(t!("settings-skills-shadowed"))
                                                    .variant(BadgeVariant::Outline),
                                            )
                                        })
                                        .when(skill.untrusted, |el| {
                                            el.child(
                                                Badge::new(t!("settings-skills-untrusted"))
                                                    .variant(BadgeVariant::Destructive),
                                            )
                                        }),
                                )
                                .when(!skill.description.is_empty(), |el| {
                                    el.child(
                                        Label::new(skill.description.clone())
                                            .size(LabelSize::XSmall)
                                            .color(Color::Muted),
                                    )
                                }),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .gap(px(6.))
                                .items_center()
                                .child(
                                    Button::new(
                                        ElementId::Name(format!("skill-preview-{idx}").into()),
                                        t!("settings-preview"),
                                    )
                                    .size(ButtonSize::Compact)
                                    .style(ButtonStyle::Outlined)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_file_preview(
                                            preview_title.clone(),
                                            preview_path.clone(),
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .child(
                                    Button::new(
                                        ElementId::Name(format!("skill-edit-{idx}").into()),
                                        t!("settings-edit"),
                                    )
                                    .size(ButtonSize::Compact)
                                    .style(ButtonStyle::Subtle)
                                    .on_click(move |_, _, cx| {
                                        AppBridge::dispatch(
                                            HubCommand::OpenFileInInspector {
                                                path: edit_path.clone(),
                                                line: None,
                                            },
                                            cx,
                                        );
                                    }),
                                )
                                .when(skill.deletable, |el| {
                                    if is_confirm_trash {
                                        el.child(
                                            Button::new(
                                                ElementId::Name(
                                                    format!("skill-trash-confirm-{idx}").into(),
                                                ),
                                                t!("settings-skills-confirm-trash"),
                                            )
                                            .size(ButtonSize::Compact)
                                            .style(ButtonStyle::Tinted(TintColor::Error))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.trash_skill_entry(trash_skill.clone(), cx);
                                            })),
                                        )
                                        .child(
                                            Button::new(
                                                ElementId::Name(
                                                    format!("skill-trash-cancel-{idx}").into(),
                                                ),
                                                t!("settings-cancel"),
                                            )
                                            .size(ButtonSize::Compact)
                                            .style(ButtonStyle::Subtle)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.skill_confirm_trash = None;
                                                cx.notify();
                                            })),
                                        )
                                    } else {
                                        el.child(
                                            Button::new(
                                                ElementId::Name(
                                                    format!("skill-trash-{idx}").into(),
                                                ),
                                                t!("settings-skills-trash"),
                                            )
                                            .size(ButtonSize::Compact)
                                            .style(ButtonStyle::Subtle)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.skill_confirm_trash =
                                                    Some(confirm_key.clone());
                                                cx.notify();
                                            })),
                                        )
                                    }
                                }),
                        ),
                )
                .when(!skill.diagnostics.is_empty(), |el| {
                    el.child(
                        Label::new(skill.diagnostics.join(" · "))
                            .size(LabelSize::XSmall)
                            .color(Color::Warning),
                    )
                });
            catalog_rows.push(row.into_any_element());
        }

        if total_filtered > visible_limit {
            let remaining = total_filtered - visible_limit;
            catalog_rows.push(
                Button::new(
                    "skills-show-all",
                    t!("settings-show-all-more", count = remaining),
                )
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.skills_show_all = true;
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
    }

    let catalog_section = settings_section(
        "skills-catalog",
        t!("settings-skills-section"),
        Some(t!("settings-skills-section-about")),
        this.is_section_highlighted("skills-catalog"),
        catalog_rows,
        cx,
    );

    let dir_rows: Vec<AnyElement> = snapshot
        .directories
        .into_iter()
        .enumerate()
        .map(|(idx, dir)| {
            let reveal_path = dir.path.clone();
            let exists = dir.exists;
            let action_label = if exists {
                t!("settings-reveal")
            } else {
                t!("settings-skills-create-open")
            };
            settings_row(
                dir.label,
                crate::sessions::display_path(&dir.path),
                Button::new(
                    ElementId::Name(format!("skill-dir-open-{idx}").into()),
                    action_label,
                )
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let target = reveal_path.clone();
                    if !exists {
                        if let Err(err) = std::fs::create_dir_all(&target) {
                            this.notice = Some((err.to_string(), Color::Warning));
                            cx.notify();
                            return;
                        }
                        this.load_skills_async(true, cx);
                    }
                    crate::platform::reveal_in_file_manager(&target);
                }))
                .into_any_element(),
            )
        })
        .collect();

    let dirs_section = settings_section(
        "skills-directories",
        t!("settings-skills-dirs-section"),
        None,
        false,
        dir_rows,
        cx,
    );

    v_flex()
        .w_full()
        .gap(px(14.))
        .children(untrusted_banner)
        .child(commands_section)
        .child(catalog_section)
        .child(dirs_section)
        .into_any_element()
}

pub fn render_new_skill_modal(
    editor: &NewSkillEditorState,
    has_project: bool,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let slug = slugify_skill_name(&editor.name_input.read(cx).text());
    let slash_preview = if slug.is_empty() {
        "/skill:<name>".to_string()
    } else {
        format!("/skill:{slug}")
    };
    let entity_manual = cx.entity().downgrade();

    div()
        .id("new-skill-modal-backdrop")
        .absolute()
        .inset_0()
        .bg(colors.editor_background.opacity(0.76))
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            v_flex()
                .id("new-skill-modal-card")
                .w(px(520.))
                .max_h(ui_px(540., cx))
                .rounded(px(10.))
                .border_1()
                .border_color(colors.border_variant)
                .bg(colors.elevated_surface_background)
                .p(px(18.))
                .gap(px(12.))
                .overflow_y_scroll()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .child(
                            Label::new(t!("settings-skills-new-title"))
                                .size(LabelSize::Default)
                                .weight(FontWeight::SEMIBOLD),
                        )
                        .child(div().flex_1())
                        .child(
                            IconButton::new("new-skill-modal-close", IconName::Close)
                                .size(ButtonSize::Compact)
                                .icon_size(IconSize::XSmall)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.new_skill_editor = None;
                                    cx.notify();
                                })),
                        ),
                )
                .when_some(editor.error.clone(), |el, err| {
                    el.child(
                        gpuicn::alert::Alert::new("new-skill-modal-error")
                            .variant(gpuicn::alert::AlertVariant::Destructive)
                            .description(err),
                    )
                })
                .when(has_project, |el| {
                    el.child(
                        h_flex()
                            .gap(px(8.))
                            .child(
                                Button::new("new-skill-scope-global", t!("settings-scope-global"))
                                    .size(ButtonSize::Compact)
                                    .style(if editor.scope == SkillScope::Global {
                                        ButtonStyle::Tinted(TintColor::Accent)
                                    } else {
                                        ButtonStyle::Outlined
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(ed) = &mut this.new_skill_editor {
                                            ed.scope = SkillScope::Global;
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                Button::new(
                                    "new-skill-scope-project",
                                    t!("settings-scope-project"),
                                )
                                .size(ButtonSize::Compact)
                                .style(if editor.scope == SkillScope::Project {
                                    ButtonStyle::Tinted(TintColor::Accent)
                                } else {
                                    ButtonStyle::Outlined
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(ed) = &mut this.new_skill_editor {
                                        ed.scope = SkillScope::Project;
                                        cx.notify();
                                    }
                                })),
                            ),
                    )
                })
                .child(
                    v_flex()
                        .gap(px(4.))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .items_center()
                                .child(
                                    Label::new(t!("settings-skills-new-name"))
                                        .size(LabelSize::XSmall)
                                        .weight(FontWeight::MEDIUM),
                                )
                                .child(
                                    Label::new(slash_preview)
                                        .size(LabelSize::XSmall)
                                        .color(Color::Accent),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_h(ui_px(28., cx))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(colors.border_variant)
                                .bg(colors.editor_background)
                                .child(editor.name_input.clone()),
                        ),
                )
                .child(
                    v_flex()
                        .gap(px(4.))
                        .child(
                            Label::new(t!("settings-skills-new-desc"))
                                .size(LabelSize::XSmall)
                                .weight(FontWeight::MEDIUM),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_h(ui_px(28., cx))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(colors.border_variant)
                                .bg(colors.editor_background)
                                .child(editor.description_input.clone()),
                        ),
                )
                .child(settings_row(
                    t!("settings-skills-manual-only"),
                    t!("settings-skills-manual-only-desc"),
                    Switch::new("new-skill-manual-switch")
                        .checked(editor.manual_only)
                        .on_change(move |next, _, cx| {
                            let _ = entity_manual.update(cx, |this, cx| {
                                if let Some(ed) = &mut this.new_skill_editor {
                                    ed.manual_only = *next;
                                    cx.notify();
                                }
                            });
                        })
                        .into_any_element(),
                ))
                .child(
                    v_flex()
                        .gap(px(4.))
                        .child(
                            Label::new(t!("settings-skills-new-body"))
                                .size(LabelSize::XSmall)
                                .weight(FontWeight::MEDIUM),
                        )
                        .child(
                            div()
                                .w_full()
                                .min_h(ui_px(120., cx))
                                .px(px(8.))
                                .py(px(6.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(colors.border_variant)
                                .bg(colors.editor_background)
                                .child(editor.body_input.clone()),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(8.))
                        .pt(px(4.))
                        .child(
                            Button::new("new-skill-cancel", t!("settings-cancel"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Subtle)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.new_skill_editor = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("new-skill-create", t!("settings-skills-create-btn"))
                                .size(ButtonSize::Compact)
                                .style(ButtonStyle::Tinted(TintColor::Accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.submit_new_skill(cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample(name: &str, desc: &str, scope: SkillScope) -> SkillEntry {
        SkillEntry {
            name: name.into(),
            slash_command: format!("/skill:{name}"),
            description: desc.into(),
            scope,
            source_label: "test".into(),
            path: PathBuf::from(format!("/tmp/{name}/SKILL.md")),
            delete_path: PathBuf::from(format!("/tmp/{name}")),
            manual_only: false,
            untrusted: false,
            shadowed: false,
            deletable: true,
            diagnostics: Vec::new(),
        }
    }

    #[test]
    fn filters_skills_by_scope_and_search_query() {
        let items = vec![
            sample("deploy", "Deploys builds to prod", SkillScope::Global),
            sample("lint-check", "Runs cargo clippy", SkillScope::Project),
        ];

        assert_eq!(filter_skills(&items, SkillScopeFilter::All, "").len(), 2);
        assert_eq!(filter_skills(&items, SkillScopeFilter::Global, "").len(), 1);
        assert_eq!(
            filter_skills(&items, SkillScopeFilter::Project, "")[0].name,
            "lint-check"
        );
        assert_eq!(
            filter_skills(&items, SkillScopeFilter::All, "CLIPPY")[0].name,
            "lint-check"
        );
        assert_eq!(
            filter_skills(&items, SkillScopeFilter::All, "/skill:deploy")[0].name,
            "deploy"
        );
        assert!(filter_skills(&items, SkillScopeFilter::Global, "clippy").is_empty());
    }
}
