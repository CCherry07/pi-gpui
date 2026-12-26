//! Sessions tab: steering & follow-up queue modes, auto-compaction, auto-retry,
//! session delete confirmation, read-only sessions folder Reveal, and hidden
//! session restoration.

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use serde_json::json;

use crate::app_bridge::{AppBridge, HubCommand};
use crate::pi_config::modes::{AgentModes, QueueMode};
use crate::settings::{self, Settings};
use crate::settings_ui::SettingsWindow;
use crate::settings_ui::components::{settings_row, settings_section};
use crate::ui::prelude::*;

/// Prefers the live connected session's active modes over the stored disk config
/// when a ready session is open.
pub fn effective_modes(live: Option<&AgentModes>, stored: &AgentModes) -> AgentModes {
    live.cloned().unwrap_or_else(|| stored.clone())
}

pub fn render(
    this: &mut SettingsWindow,
    _window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let current = Settings::get(cx).clone();
    let stored = this.session_modes_ok().cloned().unwrap_or_default();
    let load_err = this.session_modes_err().map(str::to_string);
    let agent_dir = this.selected_agent_dir(cx);
    let hidden_count = this.runtime.read(cx).hidden_sessions_count;

    let live_modes = this
        .runtime
        .read(cx)
        .active_chat
        .as_ref()
        .and_then(|w| w.upgrade())
        .and_then(|chat| {
            let view = chat.read(cx);
            (view.is_ready()
                && super::permissions::live_chat_matches_selected_setup(
                    view.workspace_path(),
                    &this.selected_setup,
                    &current,
                ))
            .then(|| view.session_modes().clone())
        });
    let is_live = live_modes.is_some();
    let modes = effective_modes(live_modes.as_ref(), &stored);

    let err_banner = load_err.map(|error| {
        gpuicn::alert::Alert::new("sessions-load-err")
            .variant(gpuicn::alert::AlertVariant::Destructive)
            .description(error)
    });

    // 1. Message Queues (Steering & Follow-up)
    let make_queue_control = |id: &'static str,
                              selected: QueueMode,
                              is_steering: bool,
                              modes: AgentModes,
                              cx: &mut Context<SettingsWindow>| {
        use gpuicn::toggle_group::{ToggleGroup, ToggleGroupItem};
        let entity = cx.entity().downgrade();
        ToggleGroup::new(id)
            .segmented(true)
            .value([selected.as_wire().to_string()])
            .item(
                ToggleGroupItem::new(format!("{id}-one"), QueueMode::OneAtATime.as_wire())
                    .aria_label(t!("settings-sessions-queue-one"))
                    .child(t!("settings-sessions-queue-one")),
            )
            .item(
                ToggleGroupItem::new(format!("{id}-all"), QueueMode::All.as_wire())
                    .aria_label(t!("settings-sessions-queue-all"))
                    .child(t!("settings-sessions-queue-all")),
            )
            .on_change(move |picked: &[SharedString], _, cx| {
                let Some(first) = picked.first() else {
                    return;
                };
                let Some(next_q) = QueueMode::from_wire(first.as_ref()) else {
                    return;
                };
                let mut next = modes.clone();
                if is_steering {
                    next.steering_mode = next_q;
                } else {
                    next.follow_up_mode = next_q;
                }
                let _ = entity.update(cx, |this, cx| {
                    this.save_session_modes(next, cx);
                });
            })
            .into_any_element()
    };

    let sync_status_row = h_flex()
        .w_full()
        .gap(px(8.))
        .items_center()
        .child(if is_live {
            gpuicn::badge::Badge::new(t!("settings-sessions-live-badge"))
                .variant(gpuicn::badge::BadgeVariant::Default)
        } else {
            gpuicn::badge::Badge::new(t!("settings-sessions-offline-badge"))
                .variant(gpuicn::badge::BadgeVariant::Secondary)
        })
        .child(
            div().flex_1().min_w(px(0.)).child(
                Label::new(if is_live {
                    t!("settings-sessions-live-desc")
                } else {
                    t!("settings-sessions-offline-desc")
                })
                .size(LabelSize::XSmall)
                .color(Color::Muted),
            ),
        )
        .into_any_element();

    let queues_section = settings_section(
        "sessions-queues",
        t!("settings-sessions-queues-section"),
        Some(t!("settings-sessions-queues-about")),
        this.is_section_highlighted("sessions-queues"),
        vec![
            sync_status_row,
            settings_row(
                t!("settings-sessions-steering"),
                t!("settings-sessions-steering-about"),
                make_queue_control(
                    "sessions-steering-mode",
                    modes.steering_mode,
                    true,
                    modes.clone(),
                    cx,
                ),
            ),
            settings_row(
                t!("settings-sessions-follow-up"),
                t!("settings-sessions-follow-up-about"),
                make_queue_control(
                    "sessions-followup-mode",
                    modes.follow_up_mode,
                    false,
                    modes.clone(),
                    cx,
                ),
            ),
        ],
        cx,
    );

    // 2. Auto-Compaction & Auto-Retry
    let compaction_switch = {
        let modes = modes.clone();
        gpuicn::switch::Switch::new("sessions-compaction-enabled")
            .checked(modes.compaction_enabled)
            .aria_label(t!("settings-sessions-compaction"))
            .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                let mut next = modes.clone();
                next.compaction_enabled = *checked;
                this.save_session_modes(next, cx);
            }))
            .into_any_element()
    };

    let reserve_stepper = {
        let val = modes.compaction_reserve_tokens;
        let m_down = modes.clone();
        let m_up = modes.clone();
        h_flex()
            .gap(px(4.))
            .items_center()
            .child(
                IconButton::new("sessions-reserve-down", IconName::Dash)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .disabled(val <= 2048)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = m_down.clone();
                        next.compaction_reserve_tokens = val.saturating_sub(2048).max(1024);
                        this.save_session_modes(next, cx);
                    })),
            )
            .child(
                div().w(ui_px(72., cx)).flex().justify_center().child(
                    Label::new(format!("{val}")).size(LabelSize::Small),
                ),
            )
            .child(
                IconButton::new("sessions-reserve-up", IconName::Plus)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .disabled(val >= 131072)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = m_up.clone();
                        next.compaction_reserve_tokens = (val + 2048).min(131072);
                        this.save_session_modes(next, cx);
                    })),
            )
            .into_any_element()
    };

    let keep_recent_stepper = {
        let val = modes.compaction_keep_recent_tokens;
        let m_down = modes.clone();
        let m_up = modes.clone();
        h_flex()
            .gap(px(4.))
            .items_center()
            .child(
                IconButton::new("sessions-keep-down", IconName::Dash)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .disabled(val <= 2048)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = m_down.clone();
                        next.compaction_keep_recent_tokens = val.saturating_sub(2048).max(1024);
                        this.save_session_modes(next, cx);
                    })),
            )
            .child(
                div().w(ui_px(72., cx)).flex().justify_center().child(
                    Label::new(format!("{val}")).size(LabelSize::Small),
                ),
            )
            .child(
                IconButton::new("sessions-keep-up", IconName::Plus)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .disabled(val >= 131072)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = m_up.clone();
                        next.compaction_keep_recent_tokens = (val + 2048).min(131072);
                        this.save_session_modes(next, cx);
                    })),
            )
            .into_any_element()
    };

    let retry_switch = {
        let modes = modes.clone();
        gpuicn::switch::Switch::new("sessions-retry-enabled")
            .checked(modes.retry_enabled)
            .aria_label(t!("settings-sessions-retry"))
            .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                let mut next = modes.clone();
                next.retry_enabled = *checked;
                this.save_session_modes(next, cx);
            }))
            .into_any_element()
    };

    let retries_stepper = {
        let val = modes.retry_max_retries;
        let m_down = modes.clone();
        let m_up = modes.clone();
        h_flex()
            .gap(px(4.))
            .items_center()
            .child(
                IconButton::new("sessions-retries-down", IconName::Dash)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .disabled(val == 0)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = m_down.clone();
                        next.retry_max_retries = val.saturating_sub(1);
                        this.save_session_modes(next, cx);
                    })),
            )
            .child(
                div().w(ui_px(44., cx)).flex().justify_center().child(
                    Label::new(val.to_string()).size(LabelSize::Small),
                ),
            )
            .child(
                IconButton::new("sessions-retries-up", IconName::Plus)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .disabled(val >= 10)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = m_up.clone();
                        next.retry_max_retries = (val + 1).min(10);
                        this.save_session_modes(next, cx);
                    })),
            )
            .into_any_element()
    };

    let delay_stepper = {
        let val = modes.retry_base_delay_ms;
        let m_down = modes.clone();
        let m_up = modes.clone();
        h_flex()
            .gap(px(4.))
            .items_center()
            .child(
                IconButton::new("sessions-delay-down", IconName::Dash)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .disabled(val <= 500)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = m_down.clone();
                        next.retry_base_delay_ms = val.saturating_sub(500).max(250);
                        this.save_session_modes(next, cx);
                    })),
            )
            .child(
                div().w(ui_px(72., cx)).flex().justify_center().child(
                    Label::new(format!("{val} ms")).size(LabelSize::Small),
                ),
            )
            .child(
                IconButton::new("sessions-delay-up", IconName::Plus)
                    .size(ButtonSize::Compact)
                    .icon_size(IconSize::XSmall)
                    .disabled(val >= 30000)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let mut next = m_up.clone();
                        next.retry_base_delay_ms = (val + 500).min(30000);
                        this.save_session_modes(next, cx);
                    })),
            )
            .into_any_element()
    };

    let compaction_section = settings_section(
        "sessions-compaction",
        t!("settings-sessions-compaction-section"),
        Some(t!("settings-sessions-compaction-section-about")),
        this.is_section_highlighted("sessions-compaction"),
        vec![
            settings_row(
                t!("settings-sessions-compaction"),
                t!("settings-sessions-compaction-about"),
                compaction_switch,
            ),
            settings_row(
                t!("settings-sessions-reserve-tokens"),
                t!("settings-sessions-reserve-tokens-about"),
                reserve_stepper,
            ),
            settings_row(
                t!("settings-sessions-keep-recent"),
                t!("settings-sessions-keep-recent-about"),
                keep_recent_stepper,
            ),
            settings_row(
                t!("settings-sessions-retry"),
                t!("settings-sessions-retry-about"),
                retry_switch,
            ),
            settings_row(
                t!("settings-sessions-max-retries"),
                t!("settings-sessions-max-retries-about"),
                retries_stepper,
            ),
            settings_row(
                t!("settings-sessions-base-delay"),
                t!("settings-sessions-base-delay-about"),
                delay_stepper,
            ),
        ],
        cx,
    );

    // 3. Session Safety, Read-only Storage & Hidden Sessions
    let confirm_delete_switch = gpuicn::switch::Switch::new("settings-confirm-delete-session")
        .checked(current.confirm_delete_session)
        .aria_label(t!("settings-sessions-confirm-delete"))
        .on_change(|checked, _, cx| {
            settings::set(cx, "confirm_delete_session", json!(*checked));
        })
        .into_any_element();

    let sessions_dir = agent_dir.as_ref().map(|d| d.join("sessions"));
    let sessions_dir_label = sessions_dir
        .as_ref()
        .map(|p| crate::sessions::display_path(p))
        .unwrap_or_else(|| "sessions".to_string());
    let reveal_sessions_btn = match sessions_dir {
        Some(dir) => Button::new("sessions-reveal-folder", t!("settings-sessions-reveal-folder"))
            .size(ButtonSize::Compact)
            .style(ButtonStyle::Outlined)
            .icon(IconName::FolderOpen)
            .on_click(move |_, _, _| {
                let target = if dir.exists() {
                    dir.clone()
                } else {
                    dir.parent()
                        .map(std::path::Path::to_path_buf)
                        .unwrap_or_else(|| dir.clone())
                };
                crate::platform::reveal_in_file_manager(&target);
            })
            .into_any_element(),
        None => div().into_any_element(),
    };

    let restore_hidden_control = h_flex()
        .gap(px(8.))
        .items_center()
        .child(
            gpuicn::badge::Badge::new(hidden_count.to_string())
                .variant(gpuicn::badge::BadgeVariant::Secondary),
        )
        .child(
            Button::new(
                "sessions-restore-hidden",
                t!("settings-sessions-restore-hidden"),
            )
            .size(ButtonSize::Compact)
            .style(ButtonStyle::Outlined)
            .disabled(hidden_count == 0)
            .on_click(cx.listener(|this, _, _, cx| {
                AppBridge::dispatch(HubCommand::RestoreHiddenSessions, cx);
                this.notice = Some((t!("settings-sessions-hidden-restored"), Color::Success));
                cx.notify();
            })),
        )
        .into_any_element();

    let storage_section = settings_section(
        "sessions-storage",
        t!("settings-sessions-storage-section"),
        Some(t!("settings-sessions-storage-section-about")),
        false,
        vec![
            settings_row(
                t!("settings-sessions-confirm-delete"),
                t!("settings-sessions-confirm-delete-about"),
                confirm_delete_switch,
            ),
            settings_row(
                t!("settings-sessions-folder-title"),
                sessions_dir_label,
                reveal_sessions_btn,
            ),
            settings_row(
                t!("settings-sessions-hidden-title"),
                t!("settings-sessions-hidden-about"),
                restore_hidden_control,
            ),
        ],
        cx,
    );

    v_flex()
        .w_full()
        .gap(px(16.))
        .children(err_banner)
        .child(queues_section)
        .child(compaction_section)
        .child(storage_section)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_modes_prefer_live_chat_over_stored_disk_config() {
        let stored = AgentModes {
            steering_mode: QueueMode::OneAtATime,
            follow_up_mode: QueueMode::OneAtATime,
            compaction_enabled: true,
            compaction_reserve_tokens: 16384,
            compaction_keep_recent_tokens: 20000,
            retry_enabled: true,
            retry_max_retries: 3,
            retry_base_delay_ms: 2000,
        };
        let live = AgentModes {
            steering_mode: QueueMode::All,
            follow_up_mode: QueueMode::All,
            compaction_enabled: false,
            compaction_reserve_tokens: 8192,
            compaction_keep_recent_tokens: 12000,
            retry_enabled: false,
            retry_max_retries: 5,
            retry_base_delay_ms: 1500,
        };
        assert_eq!(effective_modes(Some(&live), &stored), live);
        assert_eq!(effective_modes(None, &stored), stored);
    }
}
