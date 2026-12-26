//! `Projects` tab: multi-repo & single-repo startup context observability,
//! live `ChatView` ContextBudget comparison, sessions inventory, skills audit,
//! and MCP summary.

use std::path::PathBuf;

use gpui::{
    AnyElement, App, Context, ElementId, FontWeight, SharedString, Window, div, prelude::*, px,
    relative,
};
use gpuicn::badge::{Badge, BadgeVariant};

use crate::app_bridge::{AppBridge, HubCommand, SettingsTab};
use crate::pi_config::project_insights::{
    ContextContributorKind, SessionInsightRow, skill_catalog_tokens,
};
use crate::pi_config::skills::{SkillEntry, SkillScope};
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::{settings_section, settings_untrusted_project_banner};
use crate::trust::TrustState;
use crate::ui::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProjectSessionSort {
    #[default]
    Recent,
    Largest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProjectSkillFilter {
    #[default]
    All,
    Project,
    Global,
    ModelVisible,
    Issues,
}

pub fn visible_project_skills_count(total: usize, show_all: bool) -> usize {
    if show_all { total } else { total.min(20) }
}

pub fn sort_sessions(
    sessions: &[SessionInsightRow],
    sort: ProjectSessionSort,
) -> Vec<SessionInsightRow> {
    let mut out = sessions.to_vec();
    match sort {
        ProjectSessionSort::Recent => {
            out.sort_by(|a, b| {
                b.modified
                    .cmp(&a.modified)
                    .then_with(|| b.size_bytes.cmp(&a.size_bytes))
                    .then_with(|| a.title.cmp(&b.title))
            });
        }
        ProjectSessionSort::Largest => {
            out.sort_by(|a, b| {
                b.size_bytes
                    .cmp(&a.size_bytes)
                    .then_with(|| b.modified.cmp(&a.modified))
                    .then_with(|| a.title.cmp(&b.title))
            });
        }
    }
    out
}

pub fn filter_project_skills<'a>(
    skills: &'a [SkillEntry],
    filter: ProjectSkillFilter,
    query: &str,
) -> Vec<&'a SkillEntry> {
    let needle = query.trim().to_ascii_lowercase();
    skills
        .iter()
        .filter(|skill| match filter {
            ProjectSkillFilter::All => true,
            ProjectSkillFilter::Project => skill.scope == SkillScope::Project,
            ProjectSkillFilter::Global => skill.scope == SkillScope::Global,
            ProjectSkillFilter::ModelVisible => {
                !skill.manual_only && !skill.shadowed && !skill.untrusted
            }
            ProjectSkillFilter::Issues => {
                skill.shadowed || skill.untrusted || !skill.diagnostics.is_empty()
            }
        })
        .filter(|skill| {
            needle.is_empty()
                || skill.name.to_ascii_lowercase().contains(&needle)
                || skill.description.to_ascii_lowercase().contains(&needle)
                || skill.source_label.to_ascii_lowercase().contains(&needle)
        })
        .collect()
}

fn format_tokens(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.2}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000 {
        format!("{:.1}K", tokens as f64 / 1_000.0)
    } else {
        tokens.to_string()
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn kpi_card(
    id: impl Into<ElementId>,
    label: String,
    value: String,
    detail: String,
    warn: bool,
    cx: &App,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    v_flex()
        .id(id)
        .flex_1()
        .min_w(px(160.))
        .p(px(12.))
        .gap(px(4.))
        .rounded(px(8.))
        .border_1()
        .border_color(if warn {
            colors.warning.opacity(0.6)
        } else {
            colors.border_variant
        })
        .bg(if warn {
            colors.warning_background.opacity(0.5)
        } else {
            colors.elevated_surface_background
        })
        .child(Label::new(label).size(LabelSize::XSmall).color(Color::Muted))
        .child(
            Label::new(value)
                .size(LabelSize::Large)
                .weight(FontWeight::SEMIBOLD)
                .color(if warn { Color::Warning } else { Color::Default }),
        )
        .child(Label::new(detail).size(LabelSize::XSmall).color(Color::Muted))
        .into_any_element()
}

fn trust_label(state: TrustState) -> String {
    match state {
        TrustState::NotRequired => t!("settings-projects-trust-not-required"),
        TrustState::Asked => t!("settings-projects-trust-asked"),
        TrustState::Trusted => t!("settings-projects-trust-trusted"),
        TrustState::Untrusted => t!("settings-projects-trust-untrusted"),
    }
}

fn localized_scope_label(raw: &str) -> String {
    match raw {
        "Global" => t!("settings-scope-global"),
        "Project" => t!("settings-scope-project"),
        "Project (.pi)" => t!("settings-projects-scope-dot-pi"),
        "Ancestor" => t!("settings-projects-scope-ancestor"),
        "Catalog" => t!("settings-projects-scope-catalog"),
        other => other.to_string(),
    }
}

fn localized_inactive_reason(raw: &str) -> String {
    if raw == "Shadowed by nested linked worktree" {
        t!("settings-projects-reason-worktree-shadow")
    } else if let Some(name) = raw.strip_prefix("Overridden by project .pi/") {
        t!("settings-projects-reason-overridden", file = name)
    } else if let Some(rest) = raw.strip_prefix("Project not trusted — .pi/") {
        let name = rest.strip_suffix(" skipped").unwrap_or(rest);
        t!("settings-projects-reason-untrusted", file = name)
    } else {
        raw.to_string()
    }
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let local_workspaces: Vec<PathBuf> = this
        .runtime
        .read(cx)
        .workspaces
        .iter()
        .filter(|path| !crate::remote_path::is_remote(path))
        .cloned()
        .collect();

    if local_workspaces.is_empty() {
        return settings_section(
            "projects-insights",
            t!("settings-tab-projects"),
            Some(t!("settings-projects-about")),
            this.highlight_section.as_deref() == Some("projects-insights"),
            vec![
                Label::new(t!("settings-projects-no-local"))
                    .size(LabelSize::Small)
                    .color(Color::Muted)
                    .into_any_element(),
            ],
            cx,
        );
    }

    let selected_project = this.effective_projects_root(cx);

    // Top project picker chips + refresh
    let project_picker = h_flex()
        .w_full()
        .gap(px(6.))
        .items_center()
        .flex_wrap()
        .children(local_workspaces.iter().enumerate().map(|(idx, path)| {
            let active = selected_project.as_ref() == Some(path);
            let label = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| crate::sessions::display_path(path));
            let target = path.clone();
            Button::new(
                ElementId::Name(format!("projects-pick-{idx}").into()),
                label,
            )
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.projects_selected_root = Some(target.clone());
                this.projects_focused_subrepo = None;
                this.projects_sessions_show_all = false;
                this.projects_skills_show_all = false;
                this.load_projects_insights_async(true, cx);
            }))
        }))
        .child(div().flex_1())
        .child(
            Button::new("projects-refresh-btn", t!("settings-refresh"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.load_projects_insights_async(true, cx);
                })),
        );

    let Some(snap) = this
        .projects_slot
        .value
        .as_ref()
        .and_then(|res| res.as_ref().ok())
        .cloned()
    else {
        let err = this
            .projects_slot
            .value
            .as_ref()
            .and_then(|res| res.as_ref().err())
            .cloned();
        let body = if let Some(err) = err {
            Label::new(err).size(LabelSize::Small).color(Color::Warning)
        } else {
            Label::new(t!("settings-loading"))
                .size(LabelSize::Small)
                .color(Color::Muted)
        };
        return v_flex()
            .w_full()
            .gap(px(14.))
            .child(project_picker)
            .child(settings_section(
                "projects-insights",
                t!("settings-tab-projects"),
                Some(t!("settings-projects-about")),
                this.highlight_section.as_deref() == Some("projects-insights"),
                vec![body.into_any_element()],
                cx,
            ))
            .into_any_element();
    };

    let mut page = v_flex().w_full().gap(px(16.)).child(project_picker);

    // Multi-repo sub-repo drilldown chips
    if snap.repos.len() > 1 {
        let whole_active = this.projects_focused_subrepo.is_none();
        let subrepo_bar = h_flex()
            .w_full()
            .gap(px(6.))
            .items_center()
            .flex_wrap()
            .child(
                Button::new(
                    "projects-subrepo-all",
                    t!("settings-projects-whole-folder", count = snap.repos.len()),
                )
                .size(ButtonSize::Compact)
                .style(if whole_active {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Outlined
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.projects_focused_subrepo = None;
                    this.load_projects_insights_async(true, cx);
                })),
            )
            .children(snap.repos.iter().enumerate().map(|(idx, repo)| {
                let active = this.projects_focused_subrepo.as_deref() == Some(repo.root.as_path());
                let chip_label = match &repo.branch {
                    Some(b) => format!("{} ({b})", repo.label),
                    None => repo.label.clone(),
                };
                let target = repo.root.clone();
                Button::new(
                    ElementId::Name(format!("projects-subrepo-{idx}").into()),
                    chip_label,
                )
                .size(ButtonSize::Compact)
                .style(if active {
                    ButtonStyle::Tinted(TintColor::Accent)
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.projects_focused_subrepo = Some(target.clone());
                    this.load_projects_insights_async(true, cx);
                }))
            }));
        page = page.child(subrepo_bar);
    }

    // 4 KPI Cards
    let init_pct = if snap.reference_window_tokens > 0 {
        (snap.init_tokens_total as f64 / snap.reference_window_tokens as f64) * 100.0
    } else {
        0.0
    };
    let fourth_kpi = if snap.repos.len() > 1 {
        kpi_card(
            "projects-kpi-repos",
            t!("settings-projects-kpi-repos"),
            snap.repos.len().to_string(),
            t!(
                "settings-projects-kpi-trust-sub",
                state = trust_label(snap.project_trust)
            ),
            false,
            cx,
        )
    } else {
        let branch_detail = snap
            .repos
            .first()
            .and_then(|r| r.branch.clone())
            .unwrap_or_else(|| crate::sessions::display_path(&snap.focused_root));
        kpi_card(
            "projects-kpi-trust",
            t!("settings-projects-kpi-trust"),
            trust_label(snap.project_trust),
            branch_detail,
            matches!(snap.project_trust, TrustState::Asked | TrustState::Untrusted),
            cx,
        )
    };

    let kpi_strip = h_flex()
        .w_full()
        .gap(px(10.))
        .flex_wrap()
        .child(kpi_card(
            "projects-kpi-init",
            t!("settings-projects-kpi-init"),
            format!("~{} tok", format_tokens(snap.init_tokens_total)),
            t!(
                "settings-projects-kpi-window-share",
                pct = format!("{init_pct:.1}%")
            ),
            snap.init_context_warn,
            cx,
        ))
        .child(kpi_card(
            "projects-kpi-sessions",
            t!("settings-projects-kpi-sessions"),
            snap.sessions.len().to_string(),
            t!(
                "settings-projects-kpi-sessions-sub",
                messages = snap.total_messages,
                size = format_bytes(snap.total_session_bytes)
            ),
            false,
            cx,
        ))
        .child(kpi_card(
            "projects-kpi-skills",
            t!("settings-projects-kpi-skills"),
            format!("{} / {}", snap.model_visible_skills, snap.skills.len()),
            t!(
                "settings-projects-kpi-skills-sub",
                tokens = format_tokens(snap.skills_catalog_tokens)
            ),
            false,
            cx,
        ))
        .child(fourth_kpi);
    page = page.child(kpi_strip);

    // Untrusted project banner (if project has untrusted resources)
    if matches!(snap.project_trust, TrustState::Asked | TrustState::Untrusted) {
        let trust_target = snap.focused_root.clone();
        let entity_trust = cx.entity().clone();
        page = page.child(settings_untrusted_project_banner(
            "projects-untrusted-banner",
            crate::sessions::display_path(&snap.focused_root),
            move |_, cx| {
                entity_trust.update(cx, |this, cx| {
                    this.trust_project_path(trust_target.clone(), cx);
                });
            },
            cx,
        ));
    }

    // Section 1: Initialization Context (stacked bar + live ChatView ContextBudget + contributors)
    let mut ctx_rows: Vec<AnyElement> = Vec::new();
    let total_f = snap.init_tokens_total.max(1) as f32;
    let mem_frac = (snap.memory_tokens as f32 / total_f).clamp(0.0, 1.0);
    let sys_frac = (snap.system_tokens as f32 / total_f).clamp(0.0, 1.0);
    let sk_frac = (snap.skills_catalog_tokens as f32 / total_f).clamp(0.0, 1.0);

    ctx_rows.push(
        v_flex()
            .w_full()
            .gap(px(8.))
            .child(
                h_flex()
                    .w_full()
                    .h(ui_px(10., cx))
                    .rounded(px(5.))
                    .bg(colors.element_background)
                    .overflow_hidden()
                    .when(snap.memory_tokens > 0, |bar| {
                        bar.child(div().h_full().w(relative(mem_frac)).bg(colors.text_accent))
                    })
                    .when(snap.system_tokens > 0, |bar| {
                        bar.child(div().h_full().w(relative(sys_frac)).bg(colors.warning))
                    })
                    .when(snap.skills_catalog_tokens > 0, |bar| {
                        bar.child(div().h_full().w(relative(sk_frac)).bg(colors.success))
                    }),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap(px(14.))
                    .flex_wrap()
                    .child(
                        Label::new(t!(
                            "settings-projects-legend-memory",
                            tokens = format_tokens(snap.memory_tokens)
                        ))
                        .size(LabelSize::XSmall)
                        .color(Color::Accent),
                    )
                    .child(
                        Label::new(t!(
                            "settings-projects-legend-system",
                            tokens = format_tokens(snap.system_tokens)
                        ))
                        .size(LabelSize::XSmall)
                        .color(Color::Warning),
                    )
                    .child(
                        Label::new(t!(
                            "settings-projects-legend-skills",
                            tokens = format_tokens(snap.skills_catalog_tokens)
                        ))
                        .size(LabelSize::XSmall)
                        .color(Color::Success),
                    ),
            )
            .into_any_element(),
    );

    // Side-by-side Live ChatView ContextBudget ONLY when active session matches the focused root
    let live_session_info = this
        .runtime
        .read(cx)
        .active_chat
        .as_ref()
        .and_then(|weak| weak.upgrade())
        .map(|chat| chat.read(cx).session_info_snapshot())
        .filter(|info| info.workspace == snap.focused_root);

    if let Some(live) = live_session_info {
        let live_summary = match (live.context_tokens, live.context_window) {
            (Some(used), Some(win)) if win > 0 => {
                let pct = (used as f64 / win as f64) * 100.0;
                format!("{} / {} ({pct:.1}%)", format_tokens(used), format_tokens(win))
            }
            (Some(used), None) => format!("{} tok", format_tokens(used)),
            _ => t!("settings-projects-live-pending"),
        };
        ctx_rows.push(
            v_flex()
                .w_full()
                .p(px(10.))
                .gap(px(6.))
                .rounded(px(8.))
                .border_1()
                .border_color(colors.info.opacity(0.35))
                .bg(colors.info_background.opacity(0.4))
                .child(
                    h_flex()
                        .w_full()
                        .gap(px(8.))
                        .items_center()
                        .child(
                            Label::new(t!("settings-projects-live-title"))
                                .size(LabelSize::Small)
                                .weight(FontWeight::SEMIBOLD),
                        )
                        .child(Badge::new(live.model_label).variant(BadgeVariant::Secondary))
                        .child(div().flex_1())
                        .child(
                            Label::new(live_summary)
                                .size(LabelSize::Small)
                                .weight(FontWeight::MEDIUM),
                        ),
                )
                .when(!live.budget_categories.is_empty(), |el| {
                    el.child(
                        h_flex().w_full().gap(px(6.)).flex_wrap().children(
                            live.budget_categories.into_iter().map(|(cat, tok)| {
                                Badge::new(format!("{cat}: {}", format_tokens(tok)))
                                    .variant(BadgeVariant::Outline)
                            }),
                        ),
                    )
                })
                .into_any_element(),
        );
    }

    if snap.contributors.is_empty() {
        ctx_rows.push(
            Label::new(t!("settings-projects-contributors-empty"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        );
    } else {
        for (idx, item) in snap.contributors.iter().enumerate() {
            let kind_badge = match item.kind {
                ContextContributorKind::MemoryFile => t!("settings-projects-kind-memory"),
                ContextContributorKind::SystemPrompt => t!("settings-projects-kind-system"),
                ContextContributorKind::SkillsCatalog => t!("settings-projects-kind-skills"),
            };
            let share_pct = if item.active && snap.init_tokens_total > 0 {
                format!(
                    "{:.0}%",
                    (item.est_tokens as f64 / snap.init_tokens_total as f64) * 100.0
                )
            } else {
                "—".to_string()
            };
            let path_preview = item.path.clone();
            let path_inspect = item.path.clone();
            let title_preview = item.label.clone();

            ctx_rows.push(
                h_flex()
                    .id(ElementId::Name(format!("projects-contrib-{idx}").into()))
                    .w_full()
                    .gap(px(8.))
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
                                        Label::new(item.label.clone())
                                            .size(LabelSize::Small)
                                            .weight(FontWeight::MEDIUM)
                                            .color(if item.active {
                                                Color::Default
                                            } else {
                                                Color::Muted
                                            }),
                                    )
                                    .child(Badge::new(kind_badge).variant(BadgeVariant::Secondary))
                                    .child(
                                        Badge::new(localized_scope_label(&item.scope_label))
                                            .variant(BadgeVariant::Outline),
                                    )
                                    .when(!item.active, |el| {
                                        el.child(
                                            Badge::new(t!("settings-projects-inactive"))
                                                .variant(BadgeVariant::Destructive),
                                        )
                                    }),
                            )
                            .when_some(item.inactive_reason.as_deref(), |el, reason| {
                                el.child(
                                    Label::new(localized_inactive_reason(reason))
                                        .size(LabelSize::XSmall)
                                        .color(Color::Warning),
                                )
                            })
                            .when_some(item.path.as_ref(), |el, p| {
                                el.child(
                                    Label::new(crate::sessions::display_path(p))
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted)
                                        .truncate(),
                                )
                            }),
                    )
                    .child(
                        v_flex()
                            .items_end()
                            .gap(px(2.))
                            .child(
                                Label::new(format!("~{} tok ({share_pct})", format_tokens(item.est_tokens)))
                                    .size(LabelSize::XSmall)
                                    .weight(FontWeight::MEDIUM),
                            )
                            .child(
                                Label::new(format!("{}L · {}", item.lines, format_bytes(item.bytes)))
                                    .size(LabelSize::XSmall)
                                    .color(Color::Muted),
                            ),
                    )
                    .when_some(path_preview, |el, p| {
                        el.child(
                            Button::new(
                                ElementId::Name(format!("projects-contrib-preview-{idx}").into()),
                                t!("settings-preview"),
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Subtle)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_file_preview(
                                    SharedString::from(title_preview.clone()),
                                    p.clone(),
                                    window,
                                    cx,
                                );
                            })),
                        )
                    })
                    .when_some(path_inspect, |el, p| {
                        el.child(
                            Button::new(
                                ElementId::Name(format!("projects-contrib-edit-{idx}").into()),
                                t!("settings-edit"),
                            )
                            .size(ButtonSize::Compact)
                            .style(ButtonStyle::Outlined)
                            .on_click(move |_, _, cx| {
                                AppBridge::dispatch(
                                    HubCommand::OpenFileInInspector {
                                        path: p.clone(),
                                        line: None,
                                    },
                                    cx,
                                );
                            }),
                        )
                    })
                    .into_any_element(),
            );
        }
    }

    let context_subtitle = if snap.focused_root != snap.project_root {
        format!(
            "{} → {}",
            crate::sessions::display_path(&snap.project_root),
            crate::sessions::display_path(&snap.focused_root)
        )
    } else {
        t!("settings-projects-about")
    };

    page = page.child(settings_section(
        "projects-insights",
        t!("settings-projects-context-title"),
        Some(context_subtitle),
        this.highlight_section.as_deref() == Some("projects-insights"),
        ctx_rows,
        cx,
    ));

    // Section 2: Repositories Comparison (only when repos.len() > 1)
    if snap.repos.len() > 1 {
        let repo_rows: Vec<AnyElement> = snap
            .repos
            .iter()
            .enumerate()
            .map(|(idx, repo)| {
                let target = repo.root.clone();
                let is_focused =
                    this.projects_focused_subrepo.as_deref() == Some(repo.root.as_path());
                h_flex()
                    .id(ElementId::Name(format!("projects-repo-row-{idx}").into()))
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
                                        Label::new(repo.label.clone())
                                            .size(LabelSize::Small)
                                            .weight(FontWeight::SEMIBOLD),
                                    )
                                    .when_some(repo.branch.clone(), |el, b| {
                                        el.child(Badge::new(b).variant(BadgeVariant::Secondary))
                                    })
                                    .when(repo.dirty_files > 0, |el| {
                                        el.child(
                                            Badge::new(t!(
                                                "settings-projects-repo-dirty",
                                                count = repo.dirty_files
                                            ))
                                            .variant(BadgeVariant::Outline),
                                        )
                                    }),
                            )
                            .child(
                                Label::new(t!(
                                    "settings-projects-repo-metrics",
                                    tokens = format_tokens(repo.init_tokens),
                                    docs = repo.instruction_files,
                                    skills = repo.project_skills
                                ))
                                .size(LabelSize::XSmall)
                                .color(Color::Muted),
                            ),
                    )
                    .child(
                        Button::new(
                            ElementId::Name(format!("projects-repo-focus-{idx}").into()),
                            if is_focused {
                                t!("settings-projects-focused")
                            } else {
                                t!("settings-projects-drilldown")
                            },
                        )
                        .size(ButtonSize::Compact)
                        .style(if is_focused {
                            ButtonStyle::Tinted(TintColor::Accent)
                        } else {
                            ButtonStyle::Outlined
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.projects_focused_subrepo = Some(target.clone());
                            this.load_projects_insights_async(true, cx);
                        })),
                    )
                    .into_any_element()
            })
            .collect();

        page = page.child(settings_section(
            "projects-repos-comparison",
            t!("settings-projects-repos-title"),
            None,
            false,
            repo_rows,
            cx,
        ));
    }

    // Section 3: Sessions inventory
    let sorted_sessions = sort_sessions(&snap.sessions, this.projects_session_sort);
    let session_limit = if this.projects_sessions_show_all {
        sorted_sessions.len()
    } else {
        10.min(sorted_sessions.len())
    };
    let mut session_rows: Vec<AnyElement> = vec![
        h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .flex_wrap()
            .child(
                Label::new(t!(
                    "settings-projects-sessions-summary",
                    total = snap.sessions.len(),
                    messages = snap.total_messages,
                    size = format_bytes(snap.total_session_bytes),
                    recent = snap.recent_7d_sessions,
                    worktrees = snap.worktree_sessions
                ))
                .size(LabelSize::XSmall)
                .color(Color::Muted),
            )
            .child(div().flex_1())
            .child(
                Button::new("projects-sess-sort-recent", t!("settings-projects-sort-recent"))
                    .size(ButtonSize::Compact)
                    .style(if this.projects_session_sort == ProjectSessionSort::Recent {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Subtle
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.projects_session_sort = ProjectSessionSort::Recent;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("projects-sess-sort-largest", t!("settings-projects-sort-largest"))
                    .size(ButtonSize::Compact)
                    .style(if this.projects_session_sort == ProjectSessionSort::Largest {
                        ButtonStyle::Tinted(TintColor::Accent)
                    } else {
                        ButtonStyle::Subtle
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.projects_session_sort = ProjectSessionSort::Largest;
                        cx.notify();
                    })),
            )
            .into_any_element(),
    ];

    if sorted_sessions.is_empty() {
        session_rows.push(
            Label::new(t!("settings-projects-sessions-empty"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        );
    } else {
        let workspace_for_open = snap.focused_root.clone();
        for (idx, sess) in sorted_sessions.iter().take(session_limit).enumerate() {
            let open_ws = workspace_for_open.clone();
            let open_path = sess.path.clone();
            let preview_path = sess.path.clone();
            let preview_title = sess.title.clone();
            session_rows.push(
                h_flex()
                    .id(ElementId::Name(format!("projects-sess-row-{idx}").into()))
                    .w_full()
                    .gap(px(8.))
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
                                        Label::new(sess.title.clone())
                                            .size(LabelSize::Small)
                                            .truncate(),
                                    )
                                    .when(sess.is_worktree, |el| {
                                        el.child(
                                            Badge::new("Worktree")
                                                .variant(BadgeVariant::Outline),
                                        )
                                    }),
                            )
                            .child(
                                Label::new(format!(
                                    "{} · {} msg · {}",
                                    crate::sessions::relative_age(sess.modified),
                                    sess.message_count,
                                    format_bytes(sess.size_bytes)
                                ))
                                .size(LabelSize::XSmall)
                                .color(Color::Muted),
                            ),
                    )
                    .child(
                        Button::new(
                            ElementId::Name(format!("projects-sess-preview-{idx}").into()),
                            t!("settings-preview"),
                        )
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Subtle)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_file_preview(
                                SharedString::from(preview_title.clone()),
                                preview_path.clone(),
                                window,
                                cx,
                            );
                        })),
                    )
                    .child(
                        Button::new(
                            ElementId::Name(format!("projects-sess-open-{idx}").into()),
                            t!("settings-projects-open-session"),
                        )
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Outlined)
                        .on_click(move |_, _, cx| {
                            AppBridge::dispatch(
                                HubCommand::OpenSession {
                                    workspace: open_ws.clone(),
                                    session_path: open_path.clone(),
                                },
                                cx,
                            );
                        }),
                    )
                    .into_any_element(),
            );
        }
        if sorted_sessions.len() > 10 {
            let show_all = this.projects_sessions_show_all;
            session_rows.push(
                Button::new(
                    "projects-sess-toggle-all",
                    if show_all {
                        t!("settings-show-less")
                    } else {
                        t!("settings-show-all", count = sorted_sessions.len())
                    },
                )
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.projects_sessions_show_all = !this.projects_sessions_show_all;
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
    }

    page = page.child(settings_section(
        "projects-sessions",
        t!("settings-projects-sessions-title"),
        None,
        false,
        session_rows,
        cx,
    ));

    // Section 4: Skills Inventory
    let skill_query = this.projects_skill_search_input.read(cx).text().to_string();
    let filtered_skills =
        filter_project_skills(&snap.skills, this.projects_skill_filter, &skill_query);
    let filter_pills = h_flex().gap(px(4.)).items_center().flex_wrap().children(
        [
            (ProjectSkillFilter::All, t!("settings-filter-all")),
            (ProjectSkillFilter::Project, t!("settings-scope-project")),
            (ProjectSkillFilter::Global, t!("settings-scope-global")),
            (
                ProjectSkillFilter::ModelVisible,
                t!("settings-projects-skills-visible"),
            ),
            (
                ProjectSkillFilter::Issues,
                t!("settings-projects-skills-issues"),
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(idx, (filter, label))| {
            let active = this.projects_skill_filter == filter;
            Button::new(
                ElementId::Name(format!("projects-skill-filter-{idx}").into()),
                label,
            )
            .size(ButtonSize::Compact)
            .style(if active {
                ButtonStyle::Tinted(TintColor::Accent)
            } else {
                ButtonStyle::Subtle
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.projects_skill_filter = filter;
                cx.notify();
            }))
        }),
    );

    let mut skill_rows: Vec<AnyElement> = vec![
        h_flex()
            .w_full()
            .gap(px(8.))
            .items_center()
            .flex_wrap()
            .child(filter_pills)
            .child(
                div()
                    .w(px(180.))
                    .min_h(ui_px(26., cx))
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.editor_background)
                    .child(this.projects_skill_search_input.clone()),
            )
            .into_any_element(),
    ];

    if filtered_skills.is_empty() {
        skill_rows.push(
            Label::new(t!("settings-skills-empty"))
                .size(LabelSize::Small)
                .color(Color::Muted)
                .into_any_element(),
        );
    } else {
        let visible_skills_limit =
            visible_project_skills_count(filtered_skills.len(), this.projects_skills_show_all);
        for (idx, skill) in filtered_skills.iter().take(visible_skills_limit).enumerate() {
            let tok = if !skill.manual_only && !skill.shadowed && !skill.untrusted {
                format!("~{} tok", format_tokens(skill_catalog_tokens(skill)))
            } else {
                "0 tok".to_string()
            };
            let preview_path = skill.path.clone();
            let preview_name = skill.name.clone();
            skill_rows.push(
                h_flex()
                    .id(ElementId::Name(format!("projects-skill-row-{idx}").into()))
                    .w_full()
                    .gap(px(8.))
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
                                        Label::new(skill.slash_command.clone())
                                            .size(LabelSize::Small)
                                            .weight(FontWeight::MEDIUM),
                                    )
                                    .child(
                                        Badge::new(match skill.scope {
                                            SkillScope::Global => t!("settings-scope-global"),
                                            SkillScope::Project => t!("settings-scope-project"),
                                        })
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
                                                .variant(BadgeVariant::Destructive),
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
                                        .color(Color::Muted)
                                        .truncate(),
                                )
                            }),
                    )
                    .child(Label::new(tok).size(LabelSize::XSmall).color(Color::Muted))
                    .child(
                        Button::new(
                            ElementId::Name(format!("projects-skill-preview-{idx}").into()),
                            t!("settings-preview"),
                        )
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Subtle)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_file_preview(
                                SharedString::from(preview_name.clone()),
                                preview_path.clone(),
                                window,
                                cx,
                            );
                        })),
                    )
                    .into_any_element(),
            );
        }
        if filtered_skills.len() > 20 {
            let show_all = this.projects_skills_show_all;
            skill_rows.push(
                Button::new(
                    "projects-skills-toggle-all",
                    if show_all {
                        t!("settings-show-less")
                    } else {
                        t!("settings-show-all", count = filtered_skills.len())
                    },
                )
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.projects_skills_show_all = !this.projects_skills_show_all;
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
    }

    page = page.child(settings_section(
        "projects-skills",
        t!("settings-projects-skills-title"),
        None,
        false,
        skill_rows,
        cx,
    ));

    // Section 5: MCP Summary chips
    let project_mcp_json = snap.focused_root.join(".pi/mcp.json");
    let mcp_chips = if snap.mcp_servers.is_empty() {
        Label::new(t!("settings-projects-mcp-empty"))
            .size(LabelSize::Small)
            .color(Color::Muted)
            .into_any_element()
    } else {
        h_flex()
            .w_full()
            .gap(px(6.))
            .flex_wrap()
            .children(snap.mcp_servers.iter().enumerate().map(|(idx, srv)| {
                let label = if srv.enabled {
                    srv.name.clone()
                } else {
                    format!("{} (off)", srv.name)
                };
                Button::new(
                    ElementId::Name(format!("projects-mcp-chip-{idx}").into()),
                    label,
                )
                .size(ButtonSize::Compact)
                .style(if srv.enabled {
                    ButtonStyle::Outlined
                } else {
                    ButtonStyle::Subtle
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.select_tab(SettingsTab::Mcp, None, cx);
                }))
            }))
            .into_any_element()
    };

    let mcp_actions = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .when(project_mcp_json.is_file(), |el| {
            let p = project_mcp_json.clone();
            el.child(
                Button::new("projects-preview-mcp-json", t!("settings-projects-preview-mcp"))
                    .size(ButtonSize::Compact)
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_file_preview(
                            SharedString::from(".pi/mcp.json"),
                            p.clone(),
                            window,
                            cx,
                        );
                    })),
            )
        })
        .child(
            Button::new("projects-manage-mcp", t!("settings-projects-manage-mcp"))
                .size(ButtonSize::Compact)
                .style(ButtonStyle::Subtle)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.select_tab(SettingsTab::Mcp, None, cx);
                })),
        )
        .into_any_element();

    page = page.child(settings_section(
        "projects-mcp",
        t!("settings-projects-mcp-title"),
        None,
        false,
        vec![mcp_chips, mcp_actions],
        cx,
    ));

    page.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pi_config::skills::SkillScope;
    use std::path::PathBuf;
    use std::time::{Duration, UNIX_EPOCH};

    fn make_session(title: &str, secs: u64, size_bytes: u64) -> SessionInsightRow {
        SessionInsightRow {
            path: PathBuf::from(format!("/tmp/{title}.jsonl")),
            title: title.into(),
            modified: UNIX_EPOCH + Duration::from_secs(secs),
            size_bytes,
            message_count: 4,
            is_worktree: false,
        }
    }

    fn make_skill(
        name: &str,
        scope: SkillScope,
        manual_only: bool,
        untrusted: bool,
        shadowed: bool,
        diag: Option<&str>,
    ) -> SkillEntry {
        SkillEntry {
            name: name.into(),
            slash_command: format!("/skill:{name}"),
            description: format!("Desc for {name}"),
            scope,
            source_label: "test".into(),
            path: PathBuf::from(format!("/tmp/{name}/SKILL.md")),
            delete_path: PathBuf::from(format!("/tmp/{name}")),
            manual_only,
            untrusted,
            shadowed,
            deletable: true,
            diagnostics: diag.into_iter().map(str::to_string).collect(),
        }
    }

    #[test]
    fn sorts_sessions_by_recent_or_largest_and_filters_skills_by_issues() {
        let rows = vec![
            make_session("older-huge", 100, 50_000),
            make_session("newest-tiny", 300, 1_000),
            make_session("mid-med", 200, 10_000),
        ];
        let by_recent = sort_sessions(&rows, ProjectSessionSort::Recent);
        assert_eq!(by_recent[0].title, "newest-tiny");
        assert_eq!(by_recent[2].title, "older-huge");

        let by_largest = sort_sessions(&rows, ProjectSessionSort::Largest);
        assert_eq!(by_largest[0].title, "older-huge");
        assert_eq!(by_largest[2].title, "newest-tiny");

        let skills = vec![
            make_skill("clean", SkillScope::Project, false, false, false, None),
            make_skill("manual", SkillScope::Global, true, false, false, None),
            make_skill("shadowed", SkillScope::Project, false, false, true, None),
            make_skill("untrusted", SkillScope::Project, false, true, false, None),
            make_skill("broken", SkillScope::Global, false, false, false, Some("missing desc")),
        ];

        let visible = filter_project_skills(&skills, ProjectSkillFilter::ModelVisible, "");
        let visible_names: Vec<&str> = visible.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(visible_names, vec!["clean", "broken"]);

        let issues = filter_project_skills(&skills, ProjectSkillFilter::Issues, "");
        let issue_names: Vec<&str> = issues.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(issue_names, vec!["shadowed", "untrusted", "broken"]);

        let searched = filter_project_skills(&skills, ProjectSkillFilter::All, "man");
        assert_eq!(searched.len(), 1);
        assert_eq!(searched[0].name, "manual");
        assert_eq!(visible_project_skills_count(25, false), 20);
        assert_eq!(visible_project_skills_count(25, true), 25);
    }
}
