//! Shortcuts catalog tab with OS-aware badges, live filter, custom keybinding
//! overrides, instant runtime rebinding, and conflict detection.

use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px};

use super::super::SettingsWindow;
use super::super::components::settings_section;
use crate::keys::{
    PluginShortcutRef, detect_shortcut_conflicts, effective_binding, format_binding_label,
    normalize_binding_input, shortcut_catalog,
};
use crate::settings::Settings;
use crate::ui::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayShortcut {
    pub id: Option<&'static str>,
    pub category: String,
    pub title: String,
    pub shortcut: String,
    pub raw_binding: String,
    pub default_label: String,
    pub is_custom: bool,
    pub conflicts: Vec<String>,
}

pub fn filter_shortcuts(items: &[DisplayShortcut], query: &str) -> Vec<DisplayShortcut> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return items.to_vec();
    }
    items
        .iter()
        .filter(|item| {
            let id_match = item
                .id
                .is_some_and(|id| id.to_lowercase().contains(&q));
            let conflict_match = !item.conflicts.is_empty()
                && ("conflict".contains(&q)
                    || q.contains("conflict")
                    || q.contains("冲突")
                    || item
                        .conflicts
                        .iter()
                        .any(|c| c.to_lowercase().contains(&q)));
            let custom_match = item.is_custom
                && ("custom".contains(&q) || q.contains("custom") || q.contains("自定义"));
            item.title.to_lowercase().contains(&q)
                || item.shortcut.to_lowercase().contains(&q)
                || item.raw_binding.to_lowercase().contains(&q)
                || item.category.to_lowercase().contains(&q)
                || id_match
                || conflict_match
                || custom_match
        })
        .cloned()
        .collect()
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let colors = cx.theme().colors.clone();
    let overrides = Settings::get(cx).keybindings.clone();

    let plugin_refs: Vec<PluginShortcutRef> = this
        .runtime
        .read(cx)
        .plugins
        .as_ref()
        .and_then(|w| w.upgrade())
        .map(|plugins| plugins.read(cx).shortcut_refs())
        .unwrap_or_default();

    let conflicts_map = detect_shortcut_conflicts(&overrides, &plugin_refs);
    let total_conflicting_rows = conflicts_map.len();

    let mut all: Vec<DisplayShortcut> = shortcut_catalog()
        .iter()
        .map(|entry| {
            let eff = effective_binding(entry.id, entry.default_binding, &overrides);
            let is_custom = overrides.contains_key(entry.id);
            let conflicts = conflicts_map.get(entry.id).cloned().unwrap_or_default();
            DisplayShortcut {
                id: Some(entry.id),
                category: (entry.category)(),
                title: (entry.title)(),
                shortcut: format_binding_label(&eff),
                raw_binding: eff,
                default_label: format_binding_label(entry.default_binding),
                is_custom,
                conflicts,
            }
        })
        .collect();

    if !plugin_refs.is_empty() {
        let plugin_cat = t!("shortcuts-cat-plugins");
        for plugin in &plugin_refs {
            let conflict_key = format!("plugin:{}", plugin.id);
            let conflicts = conflicts_map
                .get(&conflict_key)
                .cloned()
                .unwrap_or_default();
            all.push(DisplayShortcut {
                id: None,
                category: plugin_cat.clone(),
                title: plugin.title.clone(),
                shortcut: format_binding_label(&plugin.binding),
                raw_binding: plugin.binding.clone(),
                default_label: format_binding_label(&plugin.binding),
                is_custom: false,
                conflicts,
            });
        }
    }

    let query = this.shortcuts_filter_input.read(cx).text().to_string();
    let filtered = filter_shortcuts(&all, &query);

    // Preserve natural category order (General -> Chat -> Inspector -> Plugins).
    let mut grouped: Vec<(String, Vec<DisplayShortcut>)> = Vec::new();
    for item in filtered {
        if let Some((_, list)) = grouped.iter_mut().find(|(cat, _)| *cat == item.category) {
            list.push(item);
        } else {
            grouped.push((item.category.clone(), vec![item]));
        }
    }

    let conflict_pill = (total_conflicting_rows > 0).then(|| {
        h_flex()
            .id("shortcuts-filter-conflicts")
            .px(px(8.))
            .py(px(4.))
            .gap(px(5.))
            .rounded(px(6.))
            .border_1()
            .border_color(colors.warning)
            .bg(colors.warning_background)
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.shortcuts_filter_input.update(cx, |input, cx| {
                    input.set_text("conflict".to_string(), cx);
                });
                cx.notify();
            }))
            .child(
                Icon::new(IconName::Warning)
                    .size(IconSize::XSmall)
                    .color(Color::Warning),
            )
            .child(
                Label::new(t!(
                    "settings-shortcuts-conflicts-count",
                    count = total_conflicting_rows
                ))
                .size(LabelSize::XSmall)
                .color(Color::Warning)
                .weight(FontWeight::MEDIUM),
            )
    });

    let reset_all_btn = (!overrides.is_empty()).then(|| {
        Button::new("shortcuts-reset-all", t!("settings-shortcuts-reset-all"))
            .style(ButtonStyle::Subtle)
            .size(ButtonSize::Compact)
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_all_shortcut_bindings(cx);
            }))
    });

    let filter_bar = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .child(
            h_flex()
                .flex_1()
                .min_w(px(0.))
                .px(px(10.))
                .py(px(4.))
                .gap(px(8.))
                .rounded(px(8.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.elevated_surface_background)
                .child(
                    Icon::new(IconName::Search)
                        .size(IconSize::Small)
                        .color(Color::Muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(this.shortcuts_filter_input.clone()),
                ),
        )
        .children(conflict_pill)
        .children(reset_all_btn);

    let syntax_hint = Label::new(t!("settings-shortcuts-syntax-hint"))
        .size(LabelSize::XSmall)
        .color(Color::Muted);

    let editing_id = this.shortcuts_editing_id;
    let draft_raw = if editing_id.is_some() {
        this.shortcuts_edit_input.read(cx).text().to_string()
    } else {
        String::new()
    };

    let mut sections: Vec<AnyElement> = Vec::new();
    for (category, items) in grouped {
        let rows: Vec<AnyElement> = items
            .into_iter()
            .enumerate()
            .map(|(idx, item)| {
                let is_editing = item.id.is_some() && editing_id == item.id;
                let row_key = item
                    .id
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("plugin-{idx}-{}", item.title));

                let mut title_line = h_flex()
                    .gap(px(6.))
                    .items_center()
                    .flex_wrap()
                    .child(Label::new(item.title.clone()).size(LabelSize::Small));

                if item.is_custom {
                    title_line = title_line.child(
                        div()
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(colors.info_background)
                            .child(
                                Label::new(t!("settings-shortcuts-custom-badge"))
                                    .size(LabelSize::XSmall)
                                    .color(Color::Accent)
                                    .weight(FontWeight::MEDIUM),
                            ),
                    );
                }

                let mut left_col = v_flex().flex_1().min_w(px(0.)).gap(px(2.)).child(title_line);

                if item.id.is_none() {
                    left_col = left_col.child(
                        Label::new(t!("settings-shortcuts-plugin-readonly"))
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    );
                } else if item.is_custom {
                    left_col = left_col.child(
                        Label::new(t!(
                            "settings-shortcuts-default-hint",
                            default = item.default_label.clone()
                        ))
                        .size(LabelSize::XSmall)
                        .color(Color::Muted),
                    );
                }

                if !item.conflicts.is_empty() && !is_editing {
                    left_col = left_col.child(
                        h_flex()
                            .gap(px(4.))
                            .items_center()
                            .child(
                                Icon::new(IconName::Warning)
                                    .size(IconSize::XSmall)
                                    .color(Color::Warning),
                            )
                            .child(
                                Label::new(t!(
                                    "settings-shortcuts-conflict-with",
                                    others = item.conflicts.join(", ")
                                ))
                                .size(LabelSize::XSmall)
                                .color(Color::Warning),
                            ),
                    );
                }

                if is_editing && let Some(action_id) = item.id {
                    let default_binding = shortcut_catalog()
                        .iter()
                        .find(|e| e.id == action_id)
                        .map(|e| e.default_binding)
                        .unwrap_or("");
                    let parsed = normalize_binding_input(&draft_raw);
                    let can_save = parsed.is_ok();

                    // Compute live preview conflicts for the typed draft.
                    let (preview_badge, draft_feedback): (Option<AnyElement>, Option<AnyElement>) =
                        match &parsed {
                            Ok(norm) => {
                                let mut preview_overrides = overrides.clone();
                                let canonical_def = normalize_binding_input(default_binding)
                                    .unwrap_or_else(|_| default_binding.to_string());
                                if norm == &canonical_def {
                                    preview_overrides.remove(action_id);
                                } else {
                                    preview_overrides.insert(action_id.to_string(), norm.clone());
                                }
                                let preview_conflicts =
                                    detect_shortcut_conflicts(&preview_overrides, &plugin_refs);
                                let badge = Some(
                                    gpuicn::kbd::Kbd::new(format_binding_label(norm))
                                        .into_any_element(),
                                );
                                let feedback = preview_conflicts.get(action_id).map(|others| {
                                    h_flex()
                                        .gap(px(4.))
                                        .items_center()
                                        .child(
                                            Icon::new(IconName::Warning)
                                                .size(IconSize::XSmall)
                                                .color(Color::Warning),
                                        )
                                        .child(
                                            Label::new(t!(
                                                "settings-shortcuts-conflict-with",
                                                others = others.join(", ")
                                            ))
                                            .size(LabelSize::XSmall)
                                            .color(Color::Warning),
                                        )
                                        .into_any_element()
                                });
                                (badge, feedback)
                            }
                            Err(err) => (
                                None,
                                Some(
                                    Label::new(err.message())
                                        .size(LabelSize::XSmall)
                                        .color(Color::Error)
                                        .into_any_element(),
                                ),
                            ),
                        };

                    let edit_controls = v_flex()
                        .items_end()
                        .gap(px(4.))
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .items_center()
                                .child(
                                    div()
                                        .w(px(164.))
                                        .px(px(8.))
                                        .py(px(3.))
                                        .rounded(px(6.))
                                        .border_1()
                                        .border_color(if can_save {
                                            colors.text_accent
                                        } else {
                                            colors.error
                                        })
                                        .bg(colors.editor_background)
                                        .on_key_down(cx.listener(
                                            move |this, event: &gpui::KeyDownEvent, window, cx| {
                                                if event.keystroke.key == "enter"
                                                    && !event.keystroke.modifiers.modified()
                                                {
                                                    this.save_shortcut_edit(
                                                        action_id,
                                                        default_binding,
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            },
                                        ))
                                        .child(this.shortcuts_edit_input.clone()),
                                )
                                .children(preview_badge)
                                .child(
                                    Button::new(
                                        gpui::ElementId::Name(
                                            format!("shortcut-save-{row_key}").into(),
                                        ),
                                        t!("settings-save"),
                                    )
                                    .style(ButtonStyle::Filled)
                                    .size(ButtonSize::Compact)
                                    .disabled(!can_save)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.save_shortcut_edit(
                                            action_id,
                                            default_binding,
                                            window,
                                            cx,
                                        );
                                    })),
                                )
                                .child(
                                    Button::new(
                                        gpui::ElementId::Name(
                                            format!("shortcut-cancel-{row_key}").into(),
                                        ),
                                        t!("settings-cancel"),
                                    )
                                    .style(ButtonStyle::Subtle)
                                    .size(ButtonSize::Compact)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.cancel_shortcut_edit(window, cx);
                                    })),
                                ),
                        )
                        .children(draft_feedback);

                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_start()
                        .gap(px(12.))
                        .child(left_col)
                        .child(edit_controls)
                        .into_any_element()
                } else {
                    let mut right_col = h_flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.))
                        .child(gpuicn::kbd::Kbd::new(item.shortcut.clone()));

                    if let Some(action_id) = item.id {
                        let current_binding = item.raw_binding.clone();
                        right_col = right_col.child(
                            Button::new(
                                gpui::ElementId::Name(format!("shortcut-edit-{row_key}").into()),
                                t!("settings-edit"),
                            )
                            .style(ButtonStyle::Subtle)
                            .size(ButtonSize::Compact)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.begin_shortcut_edit(action_id, &current_binding, window, cx);
                            })),
                        );
                        if item.is_custom {
                            right_col = right_col.child(
                                Button::new(
                                    gpui::ElementId::Name(
                                        format!("shortcut-reset-{row_key}").into(),
                                    ),
                                    t!("settings-shortcuts-reset"),
                                )
                                .style(ButtonStyle::Subtle)
                                .size(ButtonSize::Compact)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.reset_shortcut_binding(action_id, cx);
                                })),
                            );
                        }
                    }

                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap(px(12.))
                        .child(left_col)
                        .child(right_col)
                        .into_any_element()
                }
            })
            .collect();

        sections.push(settings_section(
            gpui::ElementId::Name(format!("shortcuts-cat-{category}").into()),
            category,
            None,
            this.is_section_highlighted("shortcuts-catalog"),
            rows,
            cx,
        ));
    }

    if sections.is_empty() {
        sections.push(
            div()
                .py(px(24.))
                .child(
                    Label::new(t!("settings-search-no-results"))
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                )
                .into_any_element(),
        );
    }

    v_flex()
        .w_full()
        .gap(px(12.))
        .child(filter_bar)
        .child(syntax_hint)
        .children(sections)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_matches_title_and_shortcut_hint() {
        let items = vec![
            DisplayShortcut {
                id: Some("change_model"),
                category: "Chat".into(),
                title: "Change Model".into(),
                shortcut: "⌘⇧M".into(),
                raw_binding: "cmd-shift-m".into(),
                default_label: "⌘⇧M".into(),
                is_custom: false,
                conflicts: vec!["New Session".into()],
            },
            DisplayShortcut {
                id: Some("open_settings"),
                category: "General".into(),
                title: "Settings".into(),
                shortcut: "⌘,".into(),
                raw_binding: "cmd-,".into(),
                default_label: "⌘,".into(),
                is_custom: true,
                conflicts: Vec::new(),
            },
        ];
        assert_eq!(filter_shortcuts(&items, "").len(), 2);
        assert_eq!(filter_shortcuts(&items, "model").len(), 1);
        assert_eq!(filter_shortcuts(&items, "⌘,").len(), 1);
        assert_eq!(filter_shortcuts(&items, "cmd-shift-m").len(), 1);
        assert_eq!(filter_shortcuts(&items, "open_settings").len(), 1);
        assert_eq!(filter_shortcuts(&items, "conflict").len(), 1);
        assert_eq!(filter_shortcuts(&items, "custom").len(), 1);
        assert_eq!(filter_shortcuts(&items, "chat").len(), 1);
        assert!(filter_shortcuts(&items, "nonexistent").is_empty());
    }
}
