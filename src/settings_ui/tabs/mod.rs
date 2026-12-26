//! Tab content dispatcher for `SettingsWindow`.

pub mod appearance;
pub mod composer;
pub mod general;
pub mod pi_setups;
pub mod plugins;
pub mod providers;
pub mod remote_setups_section;
pub mod shortcuts;

use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use super::SettingsWindow;
use super::components::{SettingsLayoutTier, settings_placeholder_page, settings_section};
use crate::app_bridge::SettingsTab;
use crate::ui::prelude::*;

pub fn render_tab(
    this: &mut SettingsWindow,
    tab: SettingsTab,
    tier: SettingsLayoutTier,
    window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    match tab {
        SettingsTab::General => general::render(this, window, cx),
        SettingsTab::Appearance => appearance::render(this, tier, window, cx),
        SettingsTab::Composer => composer::render(this, window, cx),
        SettingsTab::Shortcuts => shortcuts::render(this, window, cx),
        SettingsTab::Plugins => plugins::render(this, window, cx),
        SettingsTab::PiSetups => pi_setups::render(this, window, cx),
        SettingsTab::Providers => providers::render(this, window, cx),
        SettingsTab::Features => settings_placeholder_page(
            tab,
            "P1",
            t!("settings-tab-features"),
            t!("settings-placeholder-features-summary"),
            vec![
                t!("settings-placeholder-features-b1"),
                t!("settings-placeholder-features-b2"),
                t!("settings-placeholder-features-b3"),
            ],
            cx,
        ),
        SettingsTab::Mcp => settings_placeholder_page(
            tab,
            "P1",
            t!("settings-tab-mcp"),
            t!("settings-placeholder-mcp-summary"),
            vec![
                t!("settings-placeholder-mcp-b1"),
                t!("settings-placeholder-mcp-b2"),
                t!("settings-placeholder-mcp-b3"),
            ],
            cx,
        ),
        SettingsTab::Skills => settings_placeholder_page(
            tab,
            "P1",
            t!("settings-tab-skills"),
            t!("settings-placeholder-skills-summary"),
            vec![
                t!("settings-placeholder-skills-b1"),
                t!("settings-placeholder-skills-b2"),
                t!("settings-placeholder-skills-b3"),
            ],
            cx,
        ),
        SettingsTab::UsageBudget => settings_placeholder_page(
            tab,
            "P2",
            t!("settings-tab-usage-budget"),
            t!("settings-placeholder-usage-summary"),
            vec![
                t!("settings-placeholder-usage-b1"),
                t!("settings-placeholder-usage-b2"),
            ],
            cx,
        ),
        SettingsTab::Projects => settings_placeholder_page(
            tab,
            "P2",
            t!("settings-tab-projects"),
            t!("settings-placeholder-projects-summary"),
            vec![
                t!("settings-placeholder-projects-b1"),
                t!("settings-placeholder-projects-b2"),
            ],
            cx,
        ),
        other => {
            let meta = super::nav::tab_meta(other);
            let highlighted = this.highlight_section.is_some();
            v_flex()
                .w_full()
                .gap(px(12.))
                .child(settings_section(
                    "settings-tab-stub",
                    (meta.title)(),
                    Some((meta.subtitle)()),
                    highlighted,
                    vec![
                        div()
                            .child(
                                Label::new((meta.subtitle)())
                                    .size(LabelSize::Small)
                                    .color(Color::Muted),
                            )
                            .into_any_element(),
                    ],
                    cx,
                ))
                .into_any_element()
        }
    }
}
