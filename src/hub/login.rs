//! Deep-link bridge from `/login [provider]` and `/logout` in `HubView` chats
//! into the standalone `SettingsWindow`'s `Providers` tab (`ProviderAuthController`).

use gpui::{Context, Window};

use super::HubView;
use crate::setups::SetupKey;

impl HubView {
    /// `/login [provider]` and `/logout`: open standalone Settings at `Providers`,
    /// targeting the setup that owns the requesting chat's agent directory.
    pub(super) fn show_providers(
        &mut self,
        setup: SetupKey,
        provider: Option<String>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let trimmed = provider
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
        if let Some(runtime) = cx
            .try_global::<crate::app_bridge::AppBridge>()
            .map(|b| b.runtime.clone())
        {
            runtime.update(cx, |reg, cx| {
                reg.pending_login_setup = Some(setup);
                reg.pending_login_provider = trimmed;
                cx.notify();
            });
        }
        self.open_settings_tab(crate::app_bridge::SettingsTab::Providers, cx);
    }
}
