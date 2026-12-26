//! Settings navigation groups, 15-tab metadata, and bilingual cross-tab search index.

use crate::app_bridge::SettingsTab;
use crate::ui::IconName;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SettingsGroup {
    Personal,
    Extensions,
    Integrations,
    Coding,
}

impl SettingsGroup {
    pub const ALL: [Self; 4] = [
        Self::Personal,
        Self::Extensions,
        Self::Integrations,
        Self::Coding,
    ];

    pub fn label(self) -> String {
        match self {
            Self::Personal => t!("settings-group-personal"),
            Self::Extensions => t!("settings-group-extensions"),
            Self::Integrations => t!("settings-group-integrations"),
            Self::Coding => t!("settings-group-coding"),
        }
    }
}

#[derive(Clone, Copy)]
pub struct SettingsTabMeta {
    pub tab: SettingsTab,
    pub group: SettingsGroup,
    pub icon: IconName,
    pub title: fn() -> String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub subtitle: fn() -> String,
    pub max_content_width: f32,
}

#[derive(Clone, Copy)]
pub struct SettingSearchEntry {
    pub tab: SettingsTab,
    pub section_key: &'static str,
    pub title: fn() -> String,
    pub description: fn() -> String,
    /// Additional bilingual keywords (English + Chinese terms) always matched.
    pub keywords: &'static [&'static str],
}

fn tab_title_general() -> String { t!("settings-tab-general") }
fn tab_sub_general() -> String { t!("settings-tab-general-sub") }
fn tab_title_appearance() -> String { t!("settings-tab-appearance") }
fn tab_sub_appearance() -> String { t!("settings-tab-appearance-sub") }
fn tab_title_composer() -> String { t!("settings-tab-composer") }
fn tab_sub_composer() -> String { t!("settings-tab-composer-sub") }
fn tab_title_shortcuts() -> String { t!("settings-tab-shortcuts") }
fn tab_sub_shortcuts() -> String { t!("settings-tab-shortcuts-sub") }
fn tab_title_features() -> String { t!("settings-tab-features") }
fn tab_sub_features() -> String { t!("settings-tab-features-sub") }
fn tab_title_mcp() -> String { t!("settings-tab-mcp") }
fn tab_sub_mcp() -> String { t!("settings-tab-mcp-sub") }
fn tab_title_skills() -> String { t!("settings-tab-skills") }
fn tab_sub_skills() -> String { t!("settings-tab-skills-sub") }
fn tab_title_plugins() -> String { t!("settings-tab-plugins") }
fn tab_sub_plugins() -> String { t!("settings-tab-plugins-sub") }
fn tab_title_pi_setups() -> String { t!("settings-tab-pi-setups") }
fn tab_sub_pi_setups() -> String { t!("settings-tab-pi-setups-sub") }
fn tab_title_providers() -> String { t!("settings-tab-providers") }
fn tab_sub_providers() -> String { t!("settings-tab-providers-sub") }
fn tab_title_usage_budget() -> String { t!("settings-tab-usage-budget") }
fn tab_sub_usage_budget() -> String { t!("settings-tab-usage-budget-sub") }
fn tab_title_projects() -> String { t!("settings-tab-projects") }
fn tab_sub_projects() -> String { t!("settings-tab-projects-sub") }
fn tab_title_git() -> String { t!("settings-tab-git") }
fn tab_sub_git() -> String { t!("settings-tab-git-sub") }
fn tab_title_permissions() -> String { t!("settings-tab-permissions") }
fn tab_sub_permissions() -> String { t!("settings-tab-permissions-sub") }
fn tab_title_sessions() -> String { t!("settings-tab-sessions") }
fn tab_sub_sessions() -> String { t!("settings-tab-sessions-sub") }

const TABS: &[SettingsTabMeta] = &[
    SettingsTabMeta {
        tab: SettingsTab::General,
        group: SettingsGroup::Personal,
        icon: IconName::Settings,
        title: tab_title_general,
        subtitle: tab_sub_general,
        max_content_width: 780.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Appearance,
        group: SettingsGroup::Personal,
        icon: IconName::Sparkle,
        title: tab_title_appearance,
        subtitle: tab_sub_appearance,
        max_content_width: 860.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Composer,
        group: SettingsGroup::Personal,
        icon: IconName::Pencil,
        title: tab_title_composer,
        subtitle: tab_sub_composer,
        max_content_width: 780.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Shortcuts,
        group: SettingsGroup::Personal,
        icon: IconName::Lightbulb,
        title: tab_title_shortcuts,
        subtitle: tab_sub_shortcuts,
        max_content_width: 840.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Features,
        group: SettingsGroup::Extensions,
        icon: IconName::Thought,
        title: tab_title_features,
        subtitle: tab_sub_features,
        max_content_width: 820.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Mcp,
        group: SettingsGroup::Extensions,
        icon: IconName::Server,
        title: tab_title_mcp,
        subtitle: tab_sub_mcp,
        max_content_width: 880.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Skills,
        group: SettingsGroup::Extensions,
        icon: IconName::Tool,
        title: tab_title_skills,
        subtitle: tab_sub_skills,
        max_content_width: 880.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Plugins,
        group: SettingsGroup::Extensions,
        icon: IconName::Archive,
        title: tab_title_plugins,
        subtitle: tab_sub_plugins,
        max_content_width: 880.,
    },
    SettingsTabMeta {
        tab: SettingsTab::PiSetups,
        group: SettingsGroup::Integrations,
        icon: IconName::Terminal,
        title: tab_title_pi_setups,
        subtitle: tab_sub_pi_setups,
        max_content_width: 860.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Providers,
        group: SettingsGroup::Integrations,
        icon: IconName::Eye,
        title: tab_title_providers,
        subtitle: tab_sub_providers,
        max_content_width: 860.,
    },
    SettingsTabMeta {
        tab: SettingsTab::UsageBudget,
        group: SettingsGroup::Integrations,
        icon: IconName::Info,
        title: tab_title_usage_budget,
        subtitle: tab_sub_usage_budget,
        max_content_width: 920.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Projects,
        group: SettingsGroup::Coding,
        icon: IconName::Folder,
        title: tab_title_projects,
        subtitle: tab_sub_projects,
        max_content_width: 920.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Git,
        group: SettingsGroup::Coding,
        icon: IconName::Fork,
        title: tab_title_git,
        subtitle: tab_sub_git,
        max_content_width: 860.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Permissions,
        group: SettingsGroup::Coding,
        icon: IconName::Warning,
        title: tab_title_permissions,
        subtitle: tab_sub_permissions,
        max_content_width: 840.,
    },
    SettingsTabMeta {
        tab: SettingsTab::Sessions,
        group: SettingsGroup::Coding,
        icon: IconName::Message,
        title: tab_title_sessions,
        subtitle: tab_sub_sessions,
        max_content_width: 820.,
    },
];

fn s_language_t() -> String { t!("settings-search-language") }
fn s_language_d() -> String { t!("settings-search-language-desc") }
fn s_notif_t() -> String { t!("settings-search-notifications") }
fn s_notif_d() -> String { t!("settings-search-notifications-desc") }
fn s_editor_t() -> String { t!("settings-search-editor") }
fn s_editor_d() -> String { t!("settings-search-editor-desc") }
fn s_sidecar_t() -> String { t!("settings-search-sidecar") }
fn s_sidecar_d() -> String { t!("settings-search-sidecar-desc") }
fn s_updates_t() -> String { t!("settings-search-updates") }
fn s_updates_d() -> String { t!("settings-search-updates-desc") }
fn s_theme_t() -> String { t!("settings-search-theme") }
fn s_theme_d() -> String { t!("settings-search-theme-desc") }
fn s_studio_t() -> String { t!("settings-search-color-studio") }
fn s_studio_d() -> String { t!("settings-search-color-studio-desc") }
fn s_fonts_t() -> String { t!("settings-search-fonts") }
fn s_fonts_d() -> String { t!("settings-search-fonts-desc") }
fn s_transcript_t() -> String { t!("settings-search-transcript") }
fn s_transcript_d() -> String { t!("settings-search-transcript-desc") }
fn s_send_key_t() -> String { t!("settings-search-send-key") }
fn s_send_key_d() -> String { t!("settings-search-send-key-desc") }
fn s_post_turn_t() -> String { t!("settings-search-post-turn") }
fn s_post_turn_d() -> String { t!("settings-search-post-turn-desc") }
fn s_defaults_t() -> String { t!("settings-search-agent-defaults") }
fn s_defaults_d() -> String { t!("settings-search-agent-defaults-desc") }
fn s_shortcuts_t() -> String { t!("settings-search-shortcuts") }
fn s_shortcuts_d() -> String { t!("settings-search-shortcuts-desc") }
fn s_features_t() -> String { t!("settings-search-features") }
fn s_features_d() -> String { t!("settings-search-features-desc") }
fn s_mcp_t() -> String { t!("settings-search-mcp") }
fn s_mcp_d() -> String { t!("settings-search-mcp-desc") }
fn s_skills_t() -> String { t!("settings-search-skills") }
fn s_skills_d() -> String { t!("settings-search-skills-desc") }
fn s_plugins_t() -> String { t!("settings-search-plugins") }
fn s_plugins_d() -> String { t!("settings-search-plugins-desc") }
fn s_plugins_native_t() -> String { t!("settings-search-plugins-native") }
fn s_plugins_native_d() -> String { t!("settings-search-plugins-native-desc") }
fn s_plugins_packages_t() -> String { t!("settings-search-plugins-packages") }
fn s_plugins_packages_d() -> String { t!("settings-search-plugins-packages-desc") }
fn s_setups_t() -> String { t!("settings-search-setups") }
fn s_setups_d() -> String { t!("settings-search-setups-desc") }
fn s_ssh_t() -> String { t!("settings-search-ssh") }
fn s_ssh_d() -> String { t!("settings-search-ssh-desc") }
fn s_trust_t() -> String { t!("settings-search-trust") }
fn s_trust_d() -> String { t!("settings-search-trust-desc") }
fn s_rpc_t() -> String { t!("settings-search-rpc") }
fn s_rpc_d() -> String { t!("settings-search-rpc-desc") }
fn s_providers_t() -> String { t!("settings-search-providers") }
fn s_providers_d() -> String { t!("settings-search-providers-desc") }
fn s_providers_custom_t() -> String { t!("settings-search-providers-custom") }
fn s_providers_custom_d() -> String { t!("settings-search-providers-custom-desc") }
fn s_usage_t() -> String { t!("settings-search-usage") }
fn s_usage_d() -> String { t!("settings-search-usage-desc") }
fn s_projects_t() -> String { t!("settings-search-projects") }
fn s_projects_d() -> String { t!("settings-search-projects-desc") }
fn s_worktree_t() -> String { t!("settings-search-worktree") }
fn s_worktree_d() -> String { t!("settings-search-worktree-desc") }
fn s_checkpoint_t() -> String { t!("settings-search-checkpoint") }
fn s_checkpoint_d() -> String { t!("settings-search-checkpoint-desc") }
fn s_diff_t() -> String { t!("settings-search-diff") }
fn s_diff_d() -> String { t!("settings-search-diff-desc") }
fn s_perm_mode_t() -> String { t!("settings-search-perm-mode") }
fn s_perm_mode_d() -> String { t!("settings-search-perm-mode-desc") }
fn s_perm_rules_t() -> String { t!("settings-search-perm-rules") }
fn s_perm_rules_d() -> String { t!("settings-search-perm-rules-desc") }
fn s_queue_t() -> String { t!("settings-search-queue") }
fn s_queue_d() -> String { t!("settings-search-queue-desc") }
fn s_compaction_t() -> String { t!("settings-search-compaction") }
fn s_compaction_d() -> String { t!("settings-search-compaction-desc") }

const SEARCH_ENTRIES: &[SettingSearchEntry] = &[
    SettingSearchEntry {
        tab: SettingsTab::General,
        section_key: "general-language",
        title: s_language_t,
        description: s_language_d,
        keywords: &["language", "locale", "ftl", "i18n", "语言", "中文", "英文"],
    },
    SettingSearchEntry {
        tab: SettingsTab::General,
        section_key: "general-notifications",
        title: s_notif_t,
        description: s_notif_d,
        keywords: &["notification", "alert", "notify", "通知", "提醒"],
    },
    SettingSearchEntry {
        tab: SettingsTab::General,
        section_key: "general-editor",
        title: s_editor_t,
        description: s_editor_d,
        keywords: &["editor", "zed", "vscode", "cursor", "trae", "xcode", "外部编辑器"],
    },
    SettingSearchEntry {
        tab: SettingsTab::General,
        section_key: "general-annotations",
        title: s_sidecar_t,
        description: s_sidecar_d,
        keywords: &["annotation", "sidecar", "selection", "pill", "批注", "伴随对话", "划词"],
    },
    SettingSearchEntry {
        tab: SettingsTab::General,
        section_key: "general-workspace",
        title: s_updates_t,
        description: s_updates_d,
        keywords: &["update", "auto_update", "file_tabs", "更新", "标签页"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Appearance,
        section_key: "appearance-theme",
        title: s_theme_t,
        description: s_theme_d,
        keywords: &[
            "theme", "dark", "light", "oled", "vesper", "forge", "rust", "ink", "geist", "ayu",
            "tokyo", "catppuccin", "emerald", "主题", "深色", "浅色", "外观",
        ],
    },
    SettingSearchEntry {
        tab: SettingsTab::Appearance,
        section_key: "appearance-color-studio",
        title: s_studio_t,
        description: s_studio_d,
        keywords: &[
            "color studio", "wcag", "contrast", "pie-theme", "custom theme", "overrides",
            "token", "hex", "调色", "对比度", "自定义主题",
        ],
    },
    SettingSearchEntry {
        tab: SettingsTab::Appearance,
        section_key: "appearance-typography",
        title: s_fonts_t,
        description: s_fonts_d,
        keywords: &["font", "scale", "zoom", "mono", "tab_width", "scrollbar", "字体", "缩放", "滚动条"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Appearance,
        section_key: "appearance-transcript",
        title: s_transcript_t,
        description: s_transcript_d,
        keywords: &["thinking", "density", "compact", "metadata", "motion", "思考", "密度", "动效"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Composer,
        section_key: "composer-sending",
        title: s_send_key_t,
        description: s_send_key_d,
        keywords: &["send", "enter", "return", "cmd+enter", "发送", "换行", "输入框"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Composer,
        section_key: "composer-post-turn",
        title: s_post_turn_t,
        description: s_post_turn_d,
        keywords: &["post-turn", "review", "terminal", "action bar", "回合后", "变更审阅"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Composer,
        section_key: "composer-defaults",
        title: s_defaults_t,
        description: s_defaults_d,
        keywords: &["defaultModel", "defaultProvider", "defaultThinkingLevel", "默认模型", "思考深度"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Shortcuts,
        section_key: "shortcuts-catalog",
        title: s_shortcuts_t,
        description: s_shortcuts_d,
        keywords: &[
            "shortcut",
            "keybinding",
            "hotkey",
            "remap",
            "conflict",
            "cmd",
            "ctrl",
            "快捷键",
            "热键",
            "改键",
            "冲突",
        ],
    },
    SettingSearchEntry {
        tab: SettingsTab::Features,
        section_key: "features-flags",
        title: s_features_t,
        description: s_features_d,
        keywords: &[
            "features", "hashline", "memory", "subagents", "schedule", "promptTemplates",
            "sessionTransfer", "workspace", "特性开关", "运行时特性",
        ],
    },
    SettingSearchEntry {
        tab: SettingsTab::Mcp,
        section_key: "mcp-servers",
        title: s_mcp_t,
        description: s_mcp_d,
        keywords: &["mcp", "stdio", "http", "oauth", "server", "tools", "mcp.json", "工具服务器"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Skills,
        section_key: "skills-catalog",
        title: s_skills_t,
        description: s_skills_d,
        keywords: &["skills", "skill", "SKILL.md", "enableSkillCommands", "技能", "斜杠命令"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Plugins,
        section_key: "plugins-app",
        title: s_plugins_t,
        description: s_plugins_d,
        keywords: &["plugin", "app plugin", "extension", "应用插件", "插件"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Plugins,
        section_key: "plugins-native",
        title: s_plugins_native_t,
        description: s_plugins_native_d,
        keywords: &["pi plugin", "native", "rust", "github:", "registry:", "原生插件"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Plugins,
        section_key: "plugins-packages",
        title: s_plugins_packages_t,
        description: s_plugins_packages_d,
        keywords: &["packages", "npm", "pi-package", "gallery", "js", "扩展包", "画廊"],
    },
    SettingSearchEntry {
        tab: SettingsTab::PiSetups,
        section_key: "pi-local-setups",
        title: s_setups_t,
        description: s_setups_d,
        keywords: &["pi", "setup", "agent_dir", "executable", "pi-rs", "环境", "运行时", "更新"],
    },
    SettingSearchEntry {
        tab: SettingsTab::PiSetups,
        section_key: "pi-remote-setups",
        title: s_ssh_t,
        description: s_ssh_d,
        keywords: &["ssh", "remote", "remote_setups", "host", "远程主机"],
    },
    SettingSearchEntry {
        tab: SettingsTab::PiSetups,
        section_key: "pi-trust",
        title: s_trust_t,
        description: s_trust_d,
        keywords: &["trust", "trust.json", "untrusted", "信任", "项目信任"],
    },
    SettingSearchEntry {
        tab: SettingsTab::PiSetups,
        section_key: "pi-diagnostics",
        title: s_rpc_t,
        description: s_rpc_d,
        keywords: &["rpc", "payload", "log", "diagnostics", "config", "auth.json", "诊断", "日志"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Providers,
        section_key: "providers-auth",
        title: s_providers_t,
        description: s_providers_d,
        keywords: &["provider", "auth", "login", "logout", "api key", "oauth", "模型供应商", "登录", "认证"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Providers,
        section_key: "providers-custom",
        title: s_providers_custom_t,
        description: s_providers_custom_d,
        keywords: &[
            "custom", "models.json", "ollama", "lm studio", "deepseek", "openrouter",
            "openai", "anthropic", "gemini", "xai", "groq", "mistral", "自定义供应商", "本地模型",
        ],
    },
    SettingSearchEntry {
        tab: SettingsTab::UsageBudget,
        section_key: "usage-budget",
        title: s_usage_t,
        description: s_usage_d,
        keywords: &[
            "usage", "budget", "budget.db", "budget.json", "cost", "tokens", "sqlite",
            "invoice", "sync", "用量", "预算", "费用", "校准",
        ],
    },
    SettingSearchEntry {
        tab: SettingsTab::Projects,
        section_key: "projects-insights",
        title: s_projects_t,
        description: s_projects_d,
        keywords: &[
            "project", "context", "startup", "agents.md", "claude.md", "system.md",
            "skills", "sessions", "worktree", "项目", "上下文", "多仓",
        ],
    },
    SettingSearchEntry {
        tab: SettingsTab::Git,
        section_key: "git-worktree",
        title: s_worktree_t,
        description: s_worktree_d,
        keywords: &["git", "worktree", "submodule", "branch", "工作树", "分支", "仓库"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Git,
        section_key: "git-checkpoint",
        title: s_checkpoint_t,
        description: s_checkpoint_d,
        keywords: &["checkpoint", "snapshot", "restore", "untracked", "检查点", "快照", "回滚"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Git,
        section_key: "git-diff",
        title: s_diff_t,
        description: s_diff_d,
        keywords: &["diff", "whitespace", "wrap", "gh", "identity", "差异", "变更"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Permissions,
        section_key: "permissions-mode",
        title: s_perm_mode_t,
        description: s_perm_mode_d,
        keywords: &["permission", "mode", "plan", "accept-edits", "dont-ask", "auto", "bypass", "权限", "审批"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Permissions,
        section_key: "permissions-rules",
        title: s_perm_rules_t,
        description: s_perm_rules_d,
        keywords: &["deny", "ask", "allow", "rule", "bash", "规则", "拦截", "放行", "权限"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Sessions,
        section_key: "sessions-queues",
        title: s_queue_t,
        description: s_queue_d,
        keywords: &["session", "steering", "followUp", "queue", "会话", "队列", "插话"],
    },
    SettingSearchEntry {
        tab: SettingsTab::Sessions,
        section_key: "sessions-compaction",
        title: s_compaction_t,
        description: s_compaction_d,
        keywords: &["compaction", "retry", "delete", "storage", "压缩", "重试", "删除确认", "存储"],
    },
];

pub fn all_tabs() -> &'static [SettingsTabMeta] {
    TABS
}

pub fn tab_meta(tab: SettingsTab) -> &'static SettingsTabMeta {
    TABS.iter()
        .find(|meta| meta.tab == tab)
        .unwrap_or(&TABS[0])
}

pub fn max_content_width(tab: SettingsTab) -> f32 {
    tab_meta(tab).max_content_width
}

#[cfg(test)]
pub fn search_catalog() -> &'static [SettingSearchEntry] {
    SEARCH_ENTRIES
}

pub fn search_settings(query: &str) -> Vec<&'static SettingSearchEntry> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|token| token.to_lowercase())
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    SEARCH_ENTRIES
        .iter()
        .filter(|entry| {
            let title = (entry.title)().to_lowercase();
            let desc = (entry.description)().to_lowercase();
            let tab_title = (tab_meta(entry.tab).title)().to_lowercase();
            let section = entry.section_key.to_lowercase();
            tokens.iter().all(|token| {
                title.contains(token)
                    || desc.contains(token)
                    || tab_title.contains(token)
                    || section.contains(token)
                    || entry
                        .keywords
                        .iter()
                        .any(|kw| kw.to_lowercase().contains(token))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_tab_has_group_distinct_icon_width_and_search_entries() {
        let tabs = all_tabs();
        assert_eq!(tabs.len(), 15);
        let mut seen_tabs = HashSet::new();
        let mut seen_icons = HashSet::new();
        for meta in tabs {
            assert!(seen_tabs.insert(meta.tab), "duplicate tab {:?}", meta.tab);
            assert!(
                seen_icons.insert(meta.icon),
                "duplicate icon {:?} on {:?}",
                meta.icon,
                meta.tab
            );
            assert!(!(meta.title)().trim().is_empty());
            assert!(!(meta.subtitle)().trim().is_empty());
            assert!(max_content_width(meta.tab) >= 680.);
            assert!(
                search_catalog().iter().any(|e| e.tab == meta.tab),
                "missing search entry for {:?}",
                meta.tab
            );
        }
        assert_eq!(seen_tabs.len(), SettingsTab::ALL.len());
    }

    #[test]
    fn bilingual_search_matches_english_and_chinese_keywords() {
        for (query, expected_tab) in [
            ("worktree", SettingsTab::Git),
            ("hashline", SettingsTab::Features),
            ("deny", SettingsTab::Permissions),
            ("权限", SettingsTab::Permissions),
            ("主题", SettingsTab::Appearance),
            ("快捷键", SettingsTab::Shortcuts),
        ] {
            let hits = search_settings(query);
            assert!(
                hits.iter().any(|entry| entry.tab == expected_tab),
                "expected query {query:?} to match {expected_tab:?}, got: {:?}",
                hits.iter().map(|h| h.tab).collect::<Vec<_>>()
            );
        }
        assert!(search_settings("   ").is_empty());
    }

    #[test]
    fn p1_tabs_have_no_placeholder_section_keys_and_match_custom_providers_and_packages() {
        let p1_tabs = [
            SettingsTab::Features,
            SettingsTab::Mcp,
            SettingsTab::Skills,
            SettingsTab::Plugins,
            SettingsTab::Providers,
        ];
        for entry in search_catalog() {
            if p1_tabs.contains(&entry.tab) {
                assert!(
                    !entry.section_key.ends_with("-placeholder"),
                    "P1 tab {:?} still uses placeholder section key {}",
                    entry.tab,
                    entry.section_key
                );
            }
        }
        for (query, expected_tab, expected_section) in [
            ("ollama", SettingsTab::Providers, "providers-custom"),
            ("models.json", SettingsTab::Providers, "providers-custom"),
            ("pi-package", SettingsTab::Plugins, "plugins-packages"),
            ("hashline", SettingsTab::Features, "features-flags"),
        ] {
            let hits = search_settings(query);
            assert!(
                hits.iter()
                    .any(|e| e.tab == expected_tab && e.section_key == expected_section),
                "expected query {query:?} to hit ({expected_tab:?}, {expected_section}), got {:?}",
                hits.iter()
                    .map(|e| (e.tab, e.section_key))
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn all_15_tabs_have_live_section_keys_with_zero_placeholders() {
        for entry in search_catalog() {
            assert!(
                !entry.section_key.ends_with("-placeholder"),
                "tab {:?} still uses placeholder section key {}",
                entry.tab,
                entry.section_key
            );
        }
        for (query, expected_tab, expected_section) in [
            ("budget", SettingsTab::UsageBudget, "usage-budget"),
            ("预算", SettingsTab::UsageBudget, "usage-budget"),
            ("wcag", SettingsTab::Appearance, "appearance-color-studio"),
            ("pie-theme", SettingsTab::Appearance, "appearance-color-studio"),
            ("agents.md", SettingsTab::Projects, "projects-insights"),
        ] {
            let hits = search_settings(query);
            assert!(
                hits.iter()
                    .any(|e| e.tab == expected_tab && e.section_key == expected_section),
                "expected query {query:?} to hit ({expected_tab:?}, {expected_section}), got {:?}",
                hits.iter()
                    .map(|e| (e.tab, e.section_key))
                    .collect::<Vec<_>>()
            );
        }
    }
}
