//! Tab content dispatcher for `SettingsWindow`.

pub mod appearance;
pub mod color_studio;
pub mod composer;
pub mod features;
pub mod general;
pub mod git;
pub mod mcp;
pub mod permissions;
pub mod pi_setups;
pub mod plugins;
pub mod projects;
pub mod providers;
pub mod remote_setups_section;
pub mod sessions;
pub mod shortcuts;
pub mod skills;
pub mod usage_budget;

use gpui::{AnyElement, Context, Window};

use super::SettingsWindow;
use super::components::{SettingsLayoutTier, settings_placeholder_page};
use crate::app_bridge::SettingsTab;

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
        SettingsTab::Git => git::render(this, window, cx),
        SettingsTab::Permissions => permissions::render(this, window, cx),
        SettingsTab::Sessions => sessions::render(this, window, cx),
        SettingsTab::Features => features::render(this, window, cx),
        SettingsTab::Mcp => mcp::render(this, window, cx),
        SettingsTab::Skills => skills::render(this, window, cx),
        SettingsTab::UsageBudget => usage_budget::render(this, window, cx),
        SettingsTab::Projects => projects::render(this, window, cx),
    }
}
