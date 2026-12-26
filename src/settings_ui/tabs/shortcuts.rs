//! Shortcuts catalog tab with OS-aware badges, live filter, and plugin commands.

use std::collections::BTreeMap;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use super::super::SettingsWindow;
use super::super::components::{settings_row, settings_section};
use crate::ui::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayShortcut {
    pub category: String,
    pub title: String,
    pub shortcut: String,
}

pub fn filter_shortcuts(items: &[DisplayShortcut], query: &str) -> Vec<DisplayShortcut> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return items.to_vec();
    }
    items
        .iter()
        .filter(|item| {
            item.title.to_lowercase().contains(&q)
                || item.shortcut.to_lowercase().contains(&q)
                || item.category.to_lowercase().contains(&q)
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
    let mut all: Vec<DisplayShortcut> = crate::keys::shortcut_catalog()
        .iter()
        .map(|entry| DisplayShortcut {
            category: (entry.category)(),
            title: (entry.title)(),
            shortcut: crate::keys::label(entry.mac_label),
        })
        .collect();

    if let Some(plugins) = this
        .runtime
        .read(cx)
        .plugins
        .as_ref()
        .and_then(|w| w.upgrade())
    {
        let plugin_cat = t!("shortcuts-cat-plugins");
        for cmd in plugins.read(cx).composer_commands() {
            if let Some(keys) = &cmd.keybinding {
                all.push(DisplayShortcut {
                    category: plugin_cat.clone(),
                    title: cmd.title.to_string(),
                    shortcut: crate::plugins::display_keys(keys),
                });
            }
        }
    }

    let query = this.shortcuts_filter_input.read(cx).text().to_string();
    let filtered = filter_shortcuts(&all, &query);

    let mut by_category: BTreeMap<String, Vec<DisplayShortcut>> = BTreeMap::new();
    for item in filtered {
        by_category
            .entry(item.category.clone())
            .or_default()
            .push(item);
    }

    let filter_bar = h_flex()
        .w_full()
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
        );

    let mut sections: Vec<AnyElement> = Vec::new();
    for (category, items) in by_category {
        let rows: Vec<AnyElement> = items
            .into_iter()
            .map(|item| {
                let badge = gpuicn::kbd::Kbd::new(item.shortcut).into_any_element();
                settings_row(item.title, "", badge)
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
        .gap(px(14.))
        .child(filter_bar)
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
                category: "Chat".into(),
                title: "Change Model".into(),
                shortcut: "⌘⇧M".into(),
            },
            DisplayShortcut {
                category: "General".into(),
                title: "Settings".into(),
                shortcut: "⌘,".into(),
            },
        ];
        assert_eq!(filter_shortcuts(&items, "").len(), 2);
        assert_eq!(filter_shortcuts(&items, "model").len(), 1);
        assert_eq!(filter_shortcuts(&items, "⌘,").len(), 1);
        assert_eq!(filter_shortcuts(&items, "chat").len(), 1);
        assert!(filter_shortcuts(&items, "nonexistent").is_empty());
    }
}
