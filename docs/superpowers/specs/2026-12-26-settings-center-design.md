# Pi Code Settings Center 架构与产品落地方案

> **状态**：定稿待批准（Finalized Draft · 路线 2：独立单实例 GPUI Settings 窗口 + 全局状态上提 + `pi_config` 混合数据层）  
> **日期**：2026-12-26  
> **适用仓库**：`pi-code`（Rust / GPUI 0.3 / `gpuicn` 0.18 / macOS · Windows · Linux）  
> **对标参考**：Pie macOS Settings 产品设计与功能点（**不含跨端远程 `Devices & Remote`**）

---

## 1. 背景、目标与边界

### 1.1 现状与痛点
当前 `pi-code` 的 Settings 位于 [src/hub.rs](../../src/hub.rs) 内，以主窗口内的单栏滚动页（`ShownTab::Settings`，限宽 `760px`）呈现，仅覆盖 `pi_setups`、`remote_setups`、`pi auth` 登录、语言、5 套主题预设、字体/缩放、自动更新和 App Plugin 设置。

与此同时，`pi-code` 的核心引擎已经具备多项关键能力，但缺少系统化的可视化治理入口：
- 6 档权限模式与内联审批（[src/chat/permissions.rs](../../src/chat/permissions.rs)），缺少默认模式与 `Deny > Ask > Allow` 声明式规则编辑器；
- 项目信任存储（[src/trust.rs](../../src/trust.rs)），缺少集中管理与撤销界面；
- Git Worktree（[src/worktree.rs](../../src/worktree.rs)）、隐藏 Git-ref Checkpoint（[src/chat/checkpoint.rs](../../src/chat/checkpoint.rs)）、Diff 面板（[src/diff.rs](../../src/diff.rs)）、Post-Turn 动作条（[src/chat/tray.rs](../../src/chat/tray.rs)）和 Annotations/Sidecar（[src/chat/annotations.rs](../../src/chat/annotations.rs)），参数大量硬编码，缺少配置入口；
- `pi-rs` 侧一等能力（Features、MCP、Skills、Native Plugins / JS Packages、Custom Providers、Usage & Budget、项目启动上下文分析）在 `pi-code` 中尚无 GUI 控制台。

### 1.2 核心目标（Goals）
1. **将 Settings 升级为独立单实例控制平面窗口**：支持与主工作区窗口并排对照（边调主题、边看项目启动上下文、边改权限规则并验证运行中会话），三端（macOS / Windows / Linux）视觉与窗口行为一致。
2. **完整覆盖 Pie 除跨端远程外的 4 大分组 × 15 个功能模块**，同时保留并强化 `pi-code` 独有优势：
   - **多 Setup（`pi_setups` / 多 `agent_dir`）感知**：所有 Pi 侧本地配置页均可按 Setup 切换作用目标；
   - **已有 SSH `remote_setups` 零回归**：迁移保留 [src/hub/remote_setups.rs](../../src/hub/remote_setups.rs) 原有管理 UI 与 `Providers` 远程登录，不破坏现有用户；
   - **App Plugins 声明式设置**（`contributes.settings`）无缝融入 `Plugins & Packages`；
   - **注释保留型 JSONC**（`pi-code` 自身 `settings.json`）与 **内置双语 Fluent i18n（`en` + `zh-CN`）及用户自定义 `.ftl` 扩展** 继续作为一等能力。
3. **补齐 Pie 现有 4 项体验短板**：
   - 在 Settings 左侧边栏内置**跨 Tab 全局搜索**（支持中/英文设置项及关键词匹配并直达高亮）；
   - 将 RPC 录制开关与 Payload 日志统一收拢到 `Pi & Setups` 诊断区，消除跨页跳转；
   - 所有底层配置文件均支持复用现有 [FileView](../../src/file_view.rs) 就地预览（`auth.json` 出于安全仅 Reveal）；
   - `Permissions` 预留清晰的作用域扩展位，与 `Features` / `MCP` / `Skills` 保持一致心智。
4. **以 `pi-rs` 为一等目标，兼容上游 JS `pi` 优雅降级**：启动探测运行时类型，修复 `pi_updates.rs` 在 `pi-rs` 下裸执行 `pi update` 报错的问题，对 `pi-rs` 专属能力做能力门控降级。
5. **按 P0 → P1 → P2 分期交付**：P0 严格只为 `pi-code` 现有底座接线，不把尚未构建的新产品功能捆绑进 Settings 里程碑。

### 1.3 非目标（Non-Goals）
- **不做 Pie 跨端远程（`Devices & Remote`）**：不引入 `pi-daemon` Auto-TLS 网关、QR/URI 配对、Bonjour 发现或移动端设备管理；**不将新增的 `pi_config` 本地配置读写（`Features`/`MCP`/`Skills`/`Plugins`/`Usage & Budget`/`Projects`/`Permissions`）扩展到远程 SSH 主机文件系统或 `pi-gpui-host` RPC**。
- **不在 Settings 项目中顺带开发尚未存在的宿主新功能**：
  - 延后至独立功能迭代后再挂入 Settings：`Split Diff` 并排视图、`Hunk Revert` 丢弃未暂存块、`Project Lifecycle Scripts` 引擎、`Commit & PR` Post-Turn 工作流、`HubView`/`pi.rs` 的 `--workspace` 启动链路与 `workspaces.json` 完整生命周期；
  - 明确移除：`visual_replies_hint`（`pi-code` 无内置 WebView HTML 渲染器）。
- **不做 macOS 专属系统能力**：
  - 不内置 WebView 浏览器及 `pie_browser` MCP 桥；
  - 不在核心进程内嵌 `MenuBarExtra` 或 Apple Speech 系统听写（听写遵循 [docs/APP_PRINCIPLES.md](../APP_PRINCIPLES.md) §7 的 App Plugin 机制，仅在 Composer 设置中呈现已安装听写插件的快捷入口）。
- **不自建 Agent 循环或私有会话格式**：所有 Agent 配置严格以 `pi-rs` 文件契约、CLI 命令和 RPC 协议为准。

### 1.4 反目标（Anti-Goals）
- 任何 Settings 页面打开、切换、筛选或 SQLite 聚合**绝不能同步阻塞 GPUI 主线程**，不能导致主聊天窗打字或流式输出卡顿。
- 绝不能破坏用户手写的 JSONC 注释与尾逗号（`pi-code` `settings.json`），也绝不能在写回 `pi-rs` 配置文件时丢弃 `pi-code` 未识别的字段（如 `models.json` 的 `compat`/`samplingParams`、`settings.json` 的其他配置键）。
- 绝不能绕过 `fs2` 独占 `.lock` 写 `pi-rs` 的 `settings.json`，也绝不直接解析或修改 `<agent_dir>/auth.json` 中的凭据密钥（恪守 [docs/APP_PRINCIPLES.md](../APP_PRINCIPLES.md) §4）。

---

## 2. 备选架构对比与选型结论

在设计阶段评估了三条落地路线：

| 维度 | 路线 1：内嵌全屏分栏 + `pi_config` 混合层 | **路线 2（已选定）：独立单实例 GPUI Settings 窗口 + 全局状态上提 + `pi_config` 混合层** | 路线 3：内嵌分栏 + 纯 CLI/RPC 代理 |
| :--- | :--- | :--- | :--- |
| **窗口形态** | 主窗 `ShownTab::Settings` 内嵌分栏 | 独立单实例 GPUI `Window`（支持与主窗并排） | 同路线 1 |
| **跨窗并排体验** | 不支持主窗与设置同屏对照 | **最佳**：调色、调权限、看上下文/费用大盘时可实时对照主会话 | 不支持 |
| **数据与性能** | `fs2` 原子读写 + `rusqlite` 只读毫秒级聚合 | **`fs2` 原子读写 + `rusqlite` 只读毫秒级聚合** | 无新增依赖，但切换大盘维度需频繁 spawn 子进程 |
| **工程复杂度** | 低，无多窗协调成本 | **中高**：需在 P0 完成 `AppBridge`/`RuntimeRegistry` 状态上提与三端多窗生命周期治理 | 中，强耦合 `pi-rs` 新增 CLI |

**选型结论**：采用 **路线 2**。核心原因在于 Settings 已从“偶尔改一下字体的静态页”演进为“实时控制台”（主题调色工作室、权限热切换、项目启动上下文分析、预算监控），独立单实例窗口允许用户与主聊天窗口并排操作；同时通过轻量级 `AppBridge` 全局桥接（而非推倒重写整个 `HubView`）把多窗口重构面控制在可控范围内。

---

## 3. 核心架构设计

### 3.1 模块划分

```text
pi-code/src/
├── settings.rs                  # 保持现有：pi-code 自身 JSONC settings.json 解析、监听与注释保留写回
├── app_bridge.rs                # [新增] 跨窗口协调器：WindowRouter + RuntimeRegistry + HubCommand 通道
├── pi_config/                   # [新增] pi-rs 共享配置与本地分析数据层（纯 Rust，无 GPUI 依赖，可单测）
│   ├── mod.rs                   # 统一路径解析（按本地 Setup agent_dir 解析 ~/.pi/agent 或自定义目录）
│   ├── lock.rs                  # 与 pi-rs 同协议的 fs2 `<file>.lock` 独占锁 + 原子写入 + 未知字段保留 patch
│   ├── defaults.rs              # settings.json 中的 defaultProvider / defaultModel / defaultThinkingLevel 读写
│   ├── features.rs              # 7 项 features 作用域（Built-in < Global < Trusted Project / 仅会话声明时的 Workspace）
│   ├── mcp.rs                   # mcp.json 瞬时读盘 + `pi mcp list --json` 实时探测合并 + add/remove/login/logout
│   ├── skills.rs                # 多源 SKILL.md 扫描、创建、导入、移入回收站、enableSkillCommands
│   ├── plugins.rs               # `pi plugin` 原生 Rust 插件 + JS Packages（整合 pi_updates.rs 与 npm 画廊搜索）
│   ├── providers.rs             # models.json 自定义供应商 CRUD、14 套预设、Load Models 动态探测、write-only 指纹
│   ├── permissions.rs           # settings.json permissions（defaultMode + deny/ask/allow）读写
│   ├── modes.rs                 # steeringMode / followUpMode / compaction.enabled / retry.enabled 读写
│   ├── git_env.rs               # git / gh 可执行文件与版本/账号检测、子目录 .git 多仓发现、局部 .git/config 身份读写
│   ├── project_insights.rs      # [P2] 启动上下文 bytes/4 估算、子目录多仓/会话/技能/MCP 聚合分析引擎
│   └── budget.rs                # [P2] budget.json 校验与原子写回 + rusqlite 只读聚合 budget.db + `/budget sync`
└── settings_ui/                 # [新增] 独立 Settings 窗口 UI 层（GPUI + gpuicn）
    ├── mod.rs                   # SettingsWindow 根视图、WindowFrame 包装、快捷键、标题栏、Setup 切换器
    ├── nav.rs                   # 4 分组 × 15 Tab 定义、宽度档位、跨 Tab 实时搜索索引与跳转高亮
    ├── components.rs            # SettingsSection / Row / AdaptiveBar / Flow / ReloadBanner / UntrustedBanner / FilePreviewModal
    ├── theme_popover.rs         # 主窗侧栏底部的主题快切 Popover（System/Light/Dark + 缩略卡 + 强调色）
    ├── tabs/
    │   ├── general.rs
    │   ├── appearance.rs        # P0 基础+11预设；P2 扩展 Color Studio & WCAG 诊断
    │   ├── color_studio.rs      # [P2] 双轨调色器、迷你工作区预览、WCAG 4.5:1 对比度计算、.pie-theme.json 互通
    │   ├── composer.rs
    │   ├── shortcuts.rs
    │   ├── features.rs          # [P1]
    │   ├── mcp.rs               # [P1]
    │   ├── skills.rs            # [P1]
    │   ├── plugins.rs           # P0 App Plugins；P1 补齐 Native Plugins & JS Packages
    │   ├── pi_setups.rs         # P0 迁移本地 pi_setups + SSH remote_setups + Pi 版本/升级 + Trust + 配置文件 + RPC 诊断
    │   ├── providers.rs         # P0 迁移 pi auth（含本地/远程 Setup）；P1 补齐 Custom Providers (models.json)
    │   ├── usage_budget.rs      # [P2]
    │   ├── projects.rs          # [P2]
    │   ├── git.rs               # P0
    │   ├── permissions.rs       # P0
    │   └── sessions.rs          # P0
```

### 3.2 独立单实例 Settings 窗口与生命周期（`app_bridge.rs`）

#### 窗口创建与三端外观
- **窗口标识与尺寸**：单实例路由，默认居中打开 `940×680`（最小 `680×520`），关闭或调整时将窗口尺寸与上次选中 Tab 独立持久化到应用数据目录下的 **`settings-state.json`**（与 `HubView::save_state` 全量覆写的 `state.json` 物理隔离，杜绝双写竞态与字段互抹）。
- **三端标题栏、外观回调与装饰**：
  - 复用 `main.rs` 相同策略：`TitlebarOptions { title: Some(t!("settings-title").into()), appears_transparent: true, traffic_light_position: ... }`，非 macOS 启用 `WindowDecorations::Client` 并用 [window_frame::decorate](../../src/window_frame.rs) 包裹，顶部绘制统一高度的自定义标题栏（包含拖拽区、Setup 上下文切换器、打开 `settings.json` 快捷按钮，以及 Windows/Linux 下的最小化/最大化/关闭按钮）。
  - 创建窗口时挂载 `cx.observe_window_appearance`，回调内严格传入 `window.appearance()` 调用 `settings::apply_theme_for`（规避 X11 下重入查询平台外观引发的借用 panic）。
- **全局 Action 路由**：
  - 将 `OpenSettings` 与新增的 `OpenSettingsTab { tab: SettingsTab, focus_key: Option<SharedString> }` 注册为 **App 全局 Action**（`cx.on_action`），不再仅绑定在 `HubView` 上。无论焦点在主窗、Settings 窗还是 macOS 菜单栏，触发 `⌘,` / `Ctrl+,` 或命令面板直达命令时：
    - 若 `SettingsWindow` 已存在：切换至目标 Tab，反最小化并 `activate_window()`；
    - 若未打开：通过 `cx.open_window` 创建并缓存 `WindowHandle<SettingsWindow>`。
- **窗口关闭与退出语义**：
  - 在 `SettingsWindow` 内按 `⌘W` / `Ctrl+W` 或 `Esc`（未聚焦输入框/弹窗时）：仅关闭 Settings 窗口并清理 `WindowRouter` 中的句柄，将焦点交还主窗口。
  - 关闭主窗口时：若 Settings 窗口仍打开，**通过 `cx.defer(...)` 异步跟随关闭 Settings 窗口并正常退出应用**（禁止在 `cx.on_window_closed` 同步回调栈内直接调用 `remove_window()`，防止 GPUI 窗口表重入借用冲突；主工作区即应用生命体，macOS / Windows / Linux 统一此行为）。
  - `single_instance.rs` 收到 `ACTIVATE` 或深链时：始终激活主窗口（`main_window`），不影响已打开的 Settings 窗口；若深链为 `pi-code://settings/<tab>`，则同时拉起并定位到对应 Settings Tab。

#### 跨窗口状态上提（`AppBridge` + `RuntimeRegistry`）
采用**轻量级全局桥接模式**避免大面积重写 `HubView`：

```text
┌───────────────────────────┐              ┌───────────────────────────────┐
│   Main Window (HubView)   │              │  Settings Window (SettingsView)│
│  - 工作区 / 聊天 / Inspector│              │  - 15 个 Tab + 搜索 + 预览     │
└─────────────┬─────────────┘              └──────────────┬────────────────┘
              │ 写入运行态镜像 / 消费 HubCommand           │ 订阅快照 / 发送 HubCommand
              ▼                                           ▼
┌──────────────────────────────────────────────────────────────────────────┐
│                        App Global: AppBridge                             │
│  • WindowRouter: main_window, settings_window, open_settings_tab(...)    │
│  • Entity<RuntimeRegistry>（可 observe 的轻量快照实体）:                   │
│      - active_project: Option<PathBuf>                                   │
│      - workspaces: Vec<WorkspaceSnapshot>（路径、名、展开、会话数、隐藏数）  │
│      - setups: HashMap<SetupKey, SetupRuntimeSnapshot>                   │
│          (InstallationState, PiFlavor: PiRs | UpstreamJs | Unknown,      │
│           Updates, is_remote: bool, machine_link: Option<Link>)          │
│      - active_chat: Option<ActiveChatBridge>（弱引用 ChatView + 实时状态： │
│          setup_key, project_path, workspace_preset_name: Option<String>, │
│          permission_mode, permission_rules, steering_mode,               │
│          follow_up_mode, auto_compaction, auto_retry,                    │
│          available_models, context_budget, supports_permissions）        │
│  • dispatch_to_hub(HubCommand):                                          │
│      RestartSessions(SetupKey) | OpenSession(PathBuf) |                  │
│      OpenFileInInspector(PathBuf) | RestoreHiddenSessions |              │
│      NotifyProvidersChanged(SetupKey) | RefreshWorkspaces |              │
│      RunPiUpdate(SetupKey) | RunExtensionsUpdate(SetupKey) |             │
│      ReconnectRemoteHost(String) | ApplyLivePermissionMode(...) |        │
│      ApplyLivePermissionRule(...) | ApplyLiveSessionMode(...)            │
└──────────────────────────────────────────────────────────────────────────┘
```

- **单向数据流与实时同步**：
  - `Settings` / `UserLanguages` / `UiTheme` / `PluginRegistry` 本身已是 GPUI Global / Entity；Settings 窗口修改主题、字号、语言或插件配置后，调用 `cx.refresh_windows()` 即可让主窗与 Settings 窗同步重绘。
  - `HubView` 在切换项目、切换活跃聊天、收到 `get_state` / `get_session_stats` / `permission_mode_changed` / `InstallationState` / 远程 SSH 连接状态变化时，更新 `RuntimeRegistry` 并 `cx.notify()`，Settings 窗口自动刷新。
  - Settings 窗口发起的跨窗动作通过 `AppBridge::dispatch_to_hub` 投递给 `main_window.update(...)` 执行。

### 3.3 多 Setup（`agent_dir`）上下文模型与远程 Setup 边界
- **App 级页面**（`General`、`Appearance`、`Composer` 的输入/Post-Turn 偏好、`Shortcuts`、`Git`、`Projects` 中的 UI 偏好）：全局唯一。
- **本地 Setup 级页面**（`Features`、`MCP`、`Skills`、`Plugins & Packages` 的 Pi 轨道、`Pi & Setups` 信任与配置文件、`Providers` 的 Custom Providers、`Usage & Budget`、`Permissions`、`Sessions`）：
  - 当存在自定义 Setup 时，在 Settings 窗口右上角标题栏显示 **Setup 切换器**（默认跟随当前活跃项目所属本地 Setup）；
  - **SSH 远程 Setup 边界**：若当前活跃项目属于 SSH `remote_setups`，本地文件系统型 `pi_config` 页面（`Features`/`MCP`/`Skills`/`Plugins` Pi 轨道/`Usage & Budget`/`Projects`/`Permissions`/`Sessions` 离线写入）自动回退选中“默认本地 Setup”，并在页顶展示轻量提示条：“当前项目运行在远程 SSH 主机 `<host>` 上；本页管理本地 Setup 配置，远程主机配置请在远程终端操作”（不扩展 `pi-gpui-host` 远程文件锁或远程 SQLite）。
  - **保留零回归的远程页面**：`Pi & Setups` 完整保留迁移后的 SSH `remote_setups` CRUD 与连接状态卡片；`Providers` 的 `Built-in Accounts (pi auth)` 保留选择本地或远程 Setup 执行 SSH PTY 登录的能力。

### 3.4 Pi 运行时类型探测与升级兼容（`pi-rs` 一等支持 + JS `pi` 优雅降级）
在 `pi::check_installation` 阶段额外识别 `PiFlavor`（缓存于 `SetupRuntimeSnapshot`）：
- **探测方式**：在 `check_installation_in` 中执行一次轻量 `pi --help`（纯内存毫秒级输出，本地直接执行与远程 SSH `place::run` 均通用），通过匹配 `pi-rs` 独有 CLI 标志/子命令（如 `--acp`、`plugin`、`mcp`）精确判定 `PiFlavor::PiRs` vs `PiFlavor::UpstreamJs`。**禁止**通过可执行文件二进制头或 Node shebang 判断，以免将 `npm i -g @pi-rs/cli` 的 Node 包装入口误判为 `UpstreamJs`。
- **升级行为分流（修复 [src/pi_updates.rs](../../src/pi_updates.rs)）**：
  - `PiFlavor::UpstreamJs`：保持现有逻辑，检查 npm `@earendil-works/pi-coding-agent` 并按用户点击执行 `pi update`（受 `MIN_PI`/`TESTED_PI` 门控）。
  - `PiFlavor::PiRs`：**不检查 `@earendil-works/pi-coding-agent`、不执行裸 `pi update`**（避免触发 `pi-rs` 报错），仅检查扩展包更新并通过 `pi update --extensions` 更新已安装扩展包；Pi 二进制本身标示为“由本地安装/包管理器管理（`pi-rs`）”。
- **能力降级**：当选中的 Setup 为 `PiFlavor::UpstreamJs` 时，`Features`、`Pi Native Plugins`、`Usage & Budget` 在页顶显示清晰的降级说明卡（“此功能需要 `pi-rs` 运行时”），隐藏不支持的写入操作，避免用户触发无效命令。

### 3.5 数据存储与读写契约

#### A. `pi-code` 自身配置（JSONC `settings.json`）
继续通过 [src/settings.rs](../../src/settings.rs) 的 `set_top_level_value` 写回，严格保留注释与尾逗号。新增顶层键（均为可选，缺失回退默认值）：

| 分组 | 新增 JSONC 键 | 类型 / 默认值 | 说明 |
| :--- | :--- | :--- | :--- |
| **General** | `notifications_enabled` | `bool` / `false` | 后台会话完成/等待审批时发送桌面通知 |
| | `external_editor` | `string` / `"auto"` | `"auto"` / 预设 ID（`vscode`/`cursor`/`zed`/`trae`/`xcode` 等）/ 自定义路径 |
| | `sidecar_link_main_context` | `bool` / `true` | 新开 Sidecar 默认携带主会话上下文摘要 |
| | `show_selection_action_pill` | `bool` / `true` | 划词悬浮动作条（Annotate / Ask Sidecar / Quote / Copy）开关 |
| **Appearance** | `active_custom_theme`（P2） | `string \| null` / `null` | 选中的自定义主题文件名（自定义主题存为独立文件 `themes/<slug>.pie-theme.json`，与 `languages/*.ftl` 一致，避免大段单行 JSON 污染 `settings.json`） |
| | `theme_overrides`（P2） | `object` / `{}` | 仅保存当前未另存为预设的少量覆盖项（字段名对齐 Pie） |
| | `editor_tab_width` | `u8` / `4` | `2` / `4` / `8`，代码预览与渲染缩进 |
| | `transcript_density` | `string` / `"comfortable"` | `"comfortable"` / `"compact"` |
| | `show_turn_metadata` | `bool` / `true` | 回合底部显示模型、耗时、Token 与改文件芯片 |
| | `reduced_motion` | `bool \| null` / `null` | `null` 跟随系统，显式开关覆写应用内动画 |
| **Composer** | `send_key` | `string` / `"return"` | `"return"`（回车发送）或 `"mod_return"`（`⌘/Ctrl+Enter` 发送） |
| | `post_turn_action_bar` | `object` / 全开 | `{ "enabled": true, "review_changes": true, "terminal": true }`（严格匹配 `chat/tray.rs` 现有按钮） |
| **Git** | `default_workspace_mode` | `string` / `"local"` | `"local"` 或 `"worktree"` |
| | `worktree_checkout_submodules` | `bool` / `true` | 创建 Worktree 时递归初始化子模块 |
| | `checkpoint_enabled` | `bool` / `true` | 回合前自动捕获隐藏 Git-ref 检查点 |
| | `checkpoint_max_untracked_mb` | `u32` / `2` | `1` / `2` / `5` / `10` MB |
| | `diff_ignore_whitespace` | `bool` / `false` | 透传 `git diff -w` |
| | `diff_show_raw_headers` | `bool` / `false` | 显示原始 `@@` hunk 头 |
| | `diff_wrap_lines` | `bool` / `true` | Diff 与文件查看器自动折行 |
| | `diff_max_kb` | `u32` / `2048` | `512` / `1024` / `2048` / `5120` / `10240` KB |
| | `git_executable` | `string` / `""` | 空值自动探测系统 `git` |
| **Sessions & Diag** | `confirm_delete_session` | `bool` / `true` | 删除会话二次确认 |
| | `record_rpc_payloads` | `bool` / `false` | 内存态录制最近 N 条 RPC 报文（不落盘） |

> **设计裁决（源归属收敛）**：新会话默认模型（`defaultProvider` / `defaultModel`）与默认思考级别（`defaultThinkingLevel`）**不放入 `pi-code` 的 `settings.json`**，而是直接通过 `pi_config::defaults` 原子读写当前 Setup 的 `<agent_dir>/settings.json`（与 `permissions.defaultMode`、`steeringMode` 保持同一规范），确保终端 `pi` 与 `pi-code` 双向一致，无双重真源冲突。

#### B. `pi-rs` 共享文件与锁协议（`src/pi_config/lock.rs`）
- 直接复用 `pi-code` 已链接的 `libc::flock(LOCK_EX)`（Unix）与 `windows::Win32::Storage::FileSystem::LockFileEx`（Windows）实现零新增外部 crate 的 `<target>.lock` OS 级独占文件锁（与 `pi-rs` [domains/coding/settings/src/store.rs](../../../pi-rs/domains/coding/settings/src/store.rs) 锁路径与内核锁机制完全互通，且无额外 `about.toml` 许可证负担）：写入 `<target>` 前锁定 `<target>.lock`，读取原 JSON 为 `serde_json::Map<String, Value>`，仅修改目标字段，格式化后写入同目录临时文件并 `sync_all` + 原子 `rename`（Windows 下带 `3 × 15ms` 短暂退避重试，异常路径由 `Drop` 自动清理 `.tmp` 文件）。
- `Usage & Budget`（P2）引入 `rusqlite = { version = "0.32", features = ["bundled"] }`（引入时同步执行 `cargo about generate about.hbs` 校验三端许可证清单），严格以 `OpenFlags::SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX` 打开 `<agent_dir>/budget.db`（设置 `busy_timeout = 1000ms`），读取 `spend_events`、`calibrations`、`alert_latches` 表并在后台线程完成聚合快照构建。写校准记录始终通过运行中会话或短生命周期 `pi` 执行 `/budget sync`，`pi-code` 绝不直接写 `budget.db`。

#### C. `.pie-theme.json` 跨端互通格式（P2，设计裁决）
为支持 Pie macOS 与 `pi-code` 双向导入/导出主题，P2 的 `.pie-theme.json` 与 `theme_overrides` 严格对齐 [Pie/Packages/PieCore/Sources/PieTheme/ThemePalette.swift](../../../Pie/Packages/PieCore/Sources/PieTheme/ThemePalette.swift) 的 `ExportedPieTheme` 与 `ThemeModeOverrides` JSON 字段命名：
- 顶层：`{ "name": "<String>", "light": <ThemeModePalette>, "dark": <ThemeModePalette> }`；
- 颜色编码：24-bit sRGB `#rrggbb`；
- 22 个覆盖字段键名完全沿用 Pie 规范（`background`, `surface`, `accent`, `foreground`, `userBubble`, `diffAdded`, `diffRemoved`, `mdHeading`, `mdLink`, `mdCode`, `mdCodeBg`, `mdQuote`, `mdQuoteBorder`, `mdHr`, `mdListBullet`, `syntaxKeyword`, `syntaxType`, `syntaxString`, `syntaxNumber`, `syntaxComment`, `syntaxFunction`, `syntaxAttribute`, `syntaxVariable`, `terminalBackground`, `terminalForeground`, `terminalCursor`）。

### 3.6 统一交互原语、搜索与性能规范（`src/settings_ui/`）

1. **三档响应式布局与自适应内容宽**：
   - 根据右侧内容区可用宽度计算 `SettingsLayoutTier`：`Compact (<580px)` / `Regular (580..860px)` / `Wide (>=860px)`。
   - 按 Tab 语义限定舒适内容最大宽度：
     - 表单型（General / Appearance / Composer / Shortcuts / Pi & Setups / Providers / Git / Permissions / Sessions）：`820px`；
     - 能力开关（Features）：`900px`；
     - 仪表盘与目录（Projects / Usage & Budget / Skills / MCP / Plugins & Packages）：`1080px`。
2. **跨 Tab 实时全局搜索（`nav.rs`）**：
   - 左侧边栏顶部常驻搜索框（`⌘F` / `Ctrl+F` 聚焦）。
   - 静态索引表 `Vec<SettingSearchEntry>` 中所有文案字段均使用 `fn() -> String` 函数指针（内部调用字面量 `t!("settings-...")`，保证通过 `i18n.rs` 编译与静态扫描校验），同时匹配当前语言与英文术语（如搜 `"worktree"`、`"缓存"`、`"hashline"`、`"deny"`），点击命中项切换对应 Tab、自动滚动到对应 Section 并短暂高亮边框（约 1.2s）。
3. **统一反馈与安全横幅（`components.rs`）**：
   - `SettingsReloadBanner`：变更 Features / MCP / Skills / Pi Plugins 后在页顶出现，一键触发 `HubCommand::RestartSessions(active_setup)`。
   - `SettingsUntrustedProjectBanner`：涉及项目级 `.pi/*` 资源且项目未信任时出现，展示原因并提供一键 `Trust Project`（写入 `trust.json` 并立即重载页面）。
   - `SettingsFilePreviewModal`：全站统一就地预览弹窗，直接嵌套只读 [FileView](../../src/file_view.rs)（自带语法高亮、Markdown 渲染、SVG/图片渲染与页内查找），顶栏提供路径复制、`Open in Editor`（投递 `HubCommand::OpenFileInInspector` 并拉起主窗）与 `Reveal in File Manager`。明确 `key_context` 焦点栈优先级：`FileFind > FileView > FilePreviewModal > SettingsWindow`（预览聚焦时 `⌘F` 触发页内查找，`Esc` 先关查找栏、再关预览弹窗、最后才关设置窗）。
4. **性能约束**：
   - 长列表（Skills 目录、Projects 会话与贡献项、MCP 工具网格）使用 GPUI 虚拟化列表或按需分页（默认展开前 10/25 条 + `Show All`）；
   - 所有文件系统遍历、Git/gh 探测、SQLite 查询、CLI 执行全部放入 `cx.background_spawn`，并携带自增 `generation: u64` 取消过期结果；
   - 遵循 `APP_PRINCIPLES.md` §6，加载态使用项目现有 `AnimationTicker`（12.5fps）。

---

## 4. 15 个功能模块详细落地方案

### 导航结构总览（4 分组 × 15 Tab）

| 分组 | Tab（含独立图标，避免撞图标） | 交付阶段 | 作用域 |
| :--- | :--- | :---: | :--- |
| **Personal** | 1. `General` · 通用 | P0 | App 级 |
| | 2. `Appearance` · 外观与主题 | P0（基础） / P2（Color Studio） | App 级 |
| | 3. `Composer` · 输入与对话默认 | P0 | App + 本地 Setup |
| | 4. `Shortcuts` · 快捷键 | P0（速查） / P2（覆写可选） | App 级 |
| **Extensions** | 5. `Features` · 运行时特性开关 | P1 | 本地 Setup + Project |
| | 6. `MCP` · MCP 服务器与工具 | P1 | 本地 Setup + Project |
| | 7. `Skills` · 技能目录 | P1 | 本地 Setup + Project |
| | 8. `Plugins & Packages` · 插件与扩展包 | P0（App 插件） / P1（Pi 插件与包） | App + 本地 Setup + Project |
| **Integrations** | 9. `Pi & Setups` · 运行时、多环境与诊断 | P0 | App + 本地/SSH Setup |
| | 10. `Providers` · 账号认证与自定义供应商 | P0（认证） / P1（自定义供应商） | 本地/SSH Setup（认证）/ 本地 Setup（自定义） |
| | 11. `Usage & Budget` · 用量统计与预算门控 | P2 | 本地 Setup |
| **Coding** | 12. `Projects` · 项目与多仓上下文洞察 | P2 | 本地 Workspace |
| | 13. `Git` · Worktree、检查点、Diff 与仓库 | P0 | App + 本地 Project |
| | 14. `Permissions` · 权限模式与工具规则 | P0 | 本地 Setup + Live RPC |
| | 15. `Sessions` · 会话行为与存储管理 | P0 | 本地 Setup + App + Live RPC |

---

### Group 1 · Personal（个人偏好与交互）

#### 1. General（P0）
- **Interface & Language**：迁移现有 11 语种切换、`New Language (.ftl)` 创建与语言目录 Reveal、语言包解析告警条；新增快捷按钮跳转 `Appearance`。
- **Notifications**：`notifications_enabled` 开关（后台会话完成或等待权限审批时发系统通知）；macOS/Windows/Linux 封装于 `platform.rs`，若系统权限被拒或 Linux 缺少通知守护进程，行下内联提示并提供跳转系统设置按钮（macOS）。
- **External Editor**：自动嗅探本机已安装编辑器（VS Code、Cursor、Zed、Trae、Winc、Xcode、Sublime 等），支持选择自定义可执行文件或 `.app`；供主窗、Diff、FileView 统一调用。
- **Annotations & Sidecar**：
  - `show_selection_action_pill`（控制划词悬浮 `Annotate / Ask Sidecar / Quote / Copy` 胶囊）；
  - `sidecar_link_main_context`（新开 Sidecar 默认携带主会话上下文摘要）。
- **Workspace & Updates**：迁移现有 `file_tabs`（主 Tab 栏 vs 右侧独立 Pane）与 `auto_update`（Auto / Ask / Off），补充“检查应用更新”即时触发按钮与当前版本号展示。
- **明确排除**：无 Built-in Browser 与 MenuBarExtra 配置。

#### 2. Appearance（P0 基础 + P2 Color Studio）
- **P0（架构对齐 + 预设扩展 + 侧栏快切）**：
  - **外观模式与主题预设**：将 [src/ui/theme.rs](../../src/ui/theme.rs) 的预设库从 5 套扩展至完整覆盖 Pie 的 11 套双轨主题（`Pie`、`Pure Black OLED`、`Vesper`、`Forge`、`Rust`、`Ink`、`Geist`、`Ayu`、`Tokyo Night`、`Catppuccin`、`Emerald`，保留兼容 `Neutral`/`Zinc`/`Slate`/`Stone`），采用双轨微型缩略卡横向滚动/展开网格展示。
  - **排版与布局**：整合现有 `ui_font_family`、`ui_font_scale`（`0.8×–2.0×`）、`agent_font_size`、`buffer_font_family`（增加系统等宽字体可用性检测下拉 + 手动输入）、`buffer_font_size`、`content_max_width`、`scrollbar`，补齐 `editor_tab_width`（2/4/8）、`transcript_density`（Comfortable/Compact）。
  - **对话展示与无障碍**：迁移 `thinking_display`（Hidden / Summary / Expanded），新增 `show_turn_metadata`（回合模型/耗时/Token/改文件芯片）与 `reduced_motion` 覆写开关。
  - **侧栏主题快切 Popover**（`theme_popover.rs`）：在主窗左侧栏底部新增主题按钮，弹出紧凑浮层支持一键切 Light/Dark/System、点选缩略预设卡、直达 `Appearance` Settings。
- **P2（Dual-Track Color Studio）**：
  - 扩展 `ui::theme` 支持在选定预设基础上叠加 `theme_overrides`（Light 与 Dark 轨道独立编辑），支持“保存为自定义预设”、与 Pie 互通的 `.pie-theme.json` 导入导出、一键 Reset Track / Reset All。
  - 提供核心 4 项（Accent / Canvas Background / Surface & Cards / Primary Text + 预设色珠）及折叠展开的 **22 个语义 Token**，配合 Hex 输入与色盘（90ms 节流刷新）。
  - 顶部内嵌 **Live Workspace Preview**（微型侧栏 + 对话气泡 + Markdown + 语法高亮代码 + Diff）与 **WCAG 2.1 实时对比度诊断条**（文本/强调色对比度 `< 4.5:1` 或亮暗极性反转时橙色提示）。

#### 3. Composer（P0）
- **Sending**：`send_key`（`Return` 发送 / `Shift+Return` 换行 vs `⌘/Ctrl+Return` 发送 / `Return` 换行），同步更新 [src/chat/composer.rs](../../src/chat/composer.rs) 按键分发。
- **Post-Turn Action Bar**：对接 [src/chat/tray.rs](../../src/chat/tray.rs) 现有回合后操作条，提供总开关与现有两项按钮分项开关（`Review Changes`、`Terminal`；子项随总开关联动禁用）。未来若落地 Run Script 或 Commit & PR，再在此卡片追加对应分项开关。
- **Defaults for New Sessions**（直接读写当前本地 Setup 的 `<agent_dir>/settings.json`）：
  - 默认 Thinking 级别（`defaultThinkingLevel`：`Pi 默认` / `Off` / `Minimal` / `Low` / `Medium` / `High` / `Extra High` / `Max`）；
  - 默认模型（`defaultProvider` + `defaultModel`，选项从活跃会话已拉取的 `available_models` 填充；无活跃会话时除了展示当前已保存值外，**始终允许选择“Pi 默认（清空覆写）”**，避免错误配置卡死新会话后无处重置）。
- **Voice Dictation（插件协同位）**：不内置系统听写；若检测到用户已安装听写类 App Plugin，展示其快捷入口跳转至 `Plugins & Packages`，否则提供一行说明指向插件文档。

#### 4. Shortcuts（P0 速查 + P2 可选覆写）
- **应用内快捷键速查表（P0）**：将分散在 `main.rs`、`hub.rs`、`chat.rs`、`file_view.rs`、`inspector_pane.rs` 中的快捷键元数据收拢为统一声明表，页面自动通过 [src/keys.rs](../../src/keys.rs) 按当前操作系统渲染为 `⌘` 或 `Ctrl+` 徽章（`gpuicn::kbd::Kbd`），支持页内关键词或按键过滤，并附带已安装 App Plugins 声明的命令快捷键。
- **P2 可选增强**：支持在 `settings.json` 的 `keybindings` 字段中对应用内动作进行自定义改键与冲突检测。

---

### Group 2 · Extensions（Agent 能力扩展）

#### 5. Features（P1 · `pi-rs` 专属，JS `pi` 降级提示）
- **7 项一等运行时能力**（完全对齐 [pi-rs/domains/coding/settings/src/schema.rs](../../../pi-rs/domains/coding/settings/src/schema.rs)）：
  - 默认开：`skills`、`promptTemplates`、`sessionTransfer`；
  - 默认关（opt-in）：`memory`、`subagents`、`schedule`、`hashline`。
- **作用域继承与可视化（轻量多仓策略）**：
  - 日常提供 `Global`（`<agent_dir>/settings.json`）与 `This project`（`<project>/.pi/settings.json`，受项目信任门控）两层作用域切换；
  - **仅当活跃会话通过 `get_state` 明确上报了外部启动的 `workspace_preset_name` 时**，才切换第二作用域为 `Workspace (<name>)`（读写 `<agent_dir>/workspaces.json` 并按 `pi-rs` 规则跳过 `.pi/settings.json`），杜绝“编辑了 `workspaces.json` 但在 `pi-code` 会话里不生效”的静默陷阱。
  - 每行展示图标、名称、JSON 键胶囊（如 `features.hashline`）、来源徽章（`Default: On/Off`、`Global`、`Project override`、`Workspace override`、`Inherited`）；当编辑 `Global` 且更高层覆盖该键时，显示橙色 **`Overridden by project/workspace`** 提示。
  - 支持单项 `Reset / Inherit`、作用域批量重置、未信任项目 `SettingsUntrustedProjectBanner`、改动后顶栏 `SettingsReloadBanner`，以及底层配置文件就地预览。

#### 6. MCP（P1 · `pi-rs` 专属，JS `pi` 降级提示）
- **两阶段加载**：进入页面瞬间从磁盘解析 `<agent_dir>/mcp.json` 与 `<project>/.pi/mcp.json` 并渲染列表；后台异步调用 `installation.run(&["mcp", "list", "--json"])`（兼容部分失败退出码仍带 JSON 输出的场景）合并实时状态（Connected / NeedsAuth / Failed / Disabled / Pending / Configured）。
- **治理与透视**：All / Global / This project 过滤；每行展示名称、作用域、状态胶囊、Transport 摘要（命令或 URL）、单服启停 Switch、Exposure 策略下拉；支持展开工具列表网格（显示工具数与 `Resources` 标签）及错误诊断文本。
- **认证与表单 CRUD**：
  - 对 HTTP / NeedsAuth 服务提供 `Sign In` / `Sign Out`（调用 `pi mcp login/logout`）；
  - 新增/编辑 Modal 表单支持 **stdio**（name / scope / command / args / cwd / env 键值对）与 **Streamable HTTP**（URL / bearer token env var / headers）；删除带确认弹窗；底层 `mcp.json` 支持就地预览与 Reveal。

#### 7. Skills（P1）
- **自动补全开关**：读写当前本地 Setup `settings.json` 中的 `enableSkillCommands`（关闭后仅隐藏 `/skill:<name>` 补全建议，手动调用仍有效）。
- **多源技能目录与检索**：扫描 `<agent_dir>/skills`、`~/.agents/skills`、`<project>/.pi/skills`（若活跃会话携带 workspace preset 则附带其配置路径）；支持关键词实时搜索 + All / Global / This project 过滤；每行标注 `/skill:<name>`、来源徽章、`Manual only`、`Untrusted` 与 frontmatter 诊断告警。
- **完整生命周期**：
  - 点击行直接弹出 `SettingsFilePreviewModal` 渲染 `SKILL.md`；
  - `Edit` 按钮直接投递 `HubCommand::OpenFileInInspector` 在主窗打开；
  - `New Skill` 弹窗（名称实时预览 slug `/skill:<slug>`、作用域、描述、Manual only 开关、Markdown 模板正文，创建后自动在主窗打开）；
  - `Import…`（调用系统文件选择器导入目录或单个 `.md` 至全局或当前项目）；
  - `Trash`（跨平台安全移入系统回收站，只读与软链接保护不显示删除）；
  - 底部 `Skill Directories` 区块支持一键打开或创建各技能目录。

#### 8. Plugins & Packages（P0 App Plugins + P1 Pi Plugins & Packages）
页顶采用三段式胶囊切换：
1. **App Plugins（P0，保留并增强现有能力）**：
   - 展示 `PluginRegistry` 加载的本地 UI 进程插件（名称、协议版本、运行状态、已声明命令与快捷键）；
   - 每个插件下方完整渲染原有 `contributes.settings` 动态表单（Boolean / Text / Secret / Number / Select），即时写回 `pi-code` `settings.json` 的 `"<plugin_id>.<key>"`；支持一键打开插件目录与重载插件。
2. **Pi Native Plugins（P1 · `pi-rs` 专属，JS `pi` 降级提示）**：
   - 对接 `pi plugin list` / `install` / `remove` / `sync`（按当前本地 Setup 运行，项目作用域受信任门控）；
   - 展示插件 ID、版本、作用域、类型与来源；支持从 `github:owner/repo@tag`、`registry:id@version`、HTTP URL 或本地路径安装，带安全风险提示与 `SettingsReloadBanner`。
3. **Pi JS Packages（P1）**：
   - 列出 `<agent_dir>/settings.json` 与 `<project>/.pi/settings.json` 中已安装的包，复用升级后的 [src/pi_updates.rs](../../src/pi_updates.rs) 实现单包 `Update`、`Update All`（`pi-rs` 下调用 `pi update --extensions`）、自定义源安装（`npm:` / `git:` / 本地路径）与 `Remove`；
   - 内置 **npm `pi-package` 公开生态画廊搜索**（带防抖与安装态标记）；若当前 Setup 为 `pi-rs` 独立二进制，顶部提示 JS/TS 可执行扩展对 Node 宿主的依赖边界。

---

### Group 3 · Integrations（运行时、模型与成本治理）

#### 9. Pi & Setups（P0）
整合 `pi-code` 现有的本地 `pi_setups`、SSH `remote_setups` 与 Pie 的 `Pi` 运行时页：
- **Default Pi & Local Setups**：
  - 展示默认 Setup 与全部自定义本地 `pi_setups` 卡片（增删改 `name`、`agent_dir`、`executable`），展示检测到的 `pi` 版本、`PiFlavor` 徽章（`pi-rs` / `JS pi`）、`MIN_PI`/`TESTED_PI` 兼容性状态、关联项目数及 `env`/`args` 摘要；
  - 按 `PiFlavor` 提供更新操作：JS `pi` 支持 Pi 本体与扩展升级；`pi-rs` 支持扩展包升级（`pi update --extensions`）并显示实时输出日志弹窗，升级任务归属 `AppBridge` 跨页不中断。
- **SSH Remote Setups（迁移保留 [src/hub/remote_setups.rs](../../src/hub/remote_setups.rs)，确保零回归）**：
  - 完整保留现有 SSH 远程 Setup 列表（新增主机、编辑 `name`/`host`/`agent_dir`/`executable`、移除、实时连接状态与重连按钮），依赖 `RuntimeRegistry` 中的 `machine::Link` 状态镜像；不新增跨端守护进程/QR/Bonjour 等特性。
- **Trusted Projects（`trust.json`，面向当前本地 Setup）**：
  - 复用 [src/trust.rs](../../src/trust.rs) 列出所有已决策项目路径与 Trusted / Untrusted 状态，提供 `Trust / Untrust` 切换与 `Forget` 清除，以及 `defaultProjectTrust`（`ask` / `always`）策略展示。
- **Configuration Files**：
  - 列出当前本地 Setup 下 `settings.json`、`mcp.json`、`trust.json`、`auth.json`、`models.json`、`budget.json` 存在状态，支持**就地预览（`auth.json` 仅支持 Reveal，绝不就地明文展示）**与 Reveal，以及一键打开 `<agent_dir>` 文件夹。
- **Diagnostics（统一收拢）**：
  - 将 `record_rpc_payloads` 开关（内存态环形缓冲区，不落盘）与 `View Payload Log` / `Clear` 放在同一区块内。

#### 10. Providers（P0 账号登录 + P1 自定义供应商）
页内划分为两个清晰区块：
1. **Built-in Providers & Accounts（P0，迁移 [src/hub/login.rs](../../src/hub/login.rs)）**：
   - 保留 `pi-code` 成熟的 `pi auth login/logout/check` PTY 交互式登录流程，支持切换**任意本地或 SSH 远程 Setup**，确保原有 `/login` 和 `/logout` 聊天命令可直接唤起 Settings 窗口并定位至本页。
   - **异常凭据 Repair 边界（设计裁决）**：严格遵守 `APP_PRINCIPLES.md` §4，**不直接解析或修改 `auth.json`**；当 `pi auth check` 报告某 Provider 状态为 `Invalid` 时，提供 CLI 驱动的一键修复引导（执行 `pi auth logout <provider>` 后重新拉起 `pi auth login` PTY 流程）；若检测到 `auth.json` 自身语法损坏导致 CLI 报错，展示告警与 `Reveal auth.json` 按钮由用户手动修复。
2. **Custom Providers（P1 · 面向当前本地 Setup，读写 `<agent_dir>/models.json`）**：
   - 展示所有自定义供应商（协议、Base URL、模型数、本地服务标记、配置校验告警）。
   - Add / Edit Modal 表单内置 14 套开箱预设（Custom、OpenAI、OpenRouter、DeepSeek、Anthropic、Google Gemini、xAI、Groq、Mistral、Together、Fireworks、DeepInfra、Ollama、LM Studio），支持：
     - **Load Models** 按钮后台请求端点动态拉取模型列表并回填 `contextWindow`、`reasoning`、`acceptsImages`；
     - 凭据 write-only 保护（已保存明文密钥仅显示指纹占位，留空保留原值；支持 `$ENV_VAR` 与 `!command`）；
     - 无损保留 `models.json` 中未在表单暴露的 `extra` 字段（`compat`、`headers`、`samplingParams`、`thinkingLevelMap`）；
     - 保存后通过 `HubCommand::NotifyProvidersChanged(setup)` 即时刷新活跃会话模型列表。

#### 11. Usage & Budget（P2 · `pi-rs` 专属，JS `pi` 降级提示）
对齐 `pi-rs` 的 [pi-plugin-budget](../../../pi-rs/plugins/features/pi-plugin-budget/src/config.rs) 契约（`<agent_dir>/budget.json` + 只读 `<agent_dir>/budget.db`）：
- **顶部工具栏**：时间范围胶囊（`Current Cycle` / `7d` / `30d` / `All`）+ 全局状态胶囊（`Inactive` / `Tracking Only` / `Gate Active` / `Config Error`）+ 刷新按钮。
- **条件告警横幅**：`budget.json` 解析失败（fail-closed 提示 + Reveal + 一键重置为干净追踪配置）、`budget.db` 读取失败、未定价模型（`\$0.00`）提醒。
- **Overview 总览**：
  - 未开启时展示引导空态（`Set Monthly Budget…` / `Enable Tracking Only`）；
  - 规则激活时逐条展示 Global 与 Provider 规则卡片：周期日期与剩余天数、主金额大字与占比、**带预警刻度线的三色进度条**（绿/橙/红）、可选**滑动限速窗口进度条（如 `24h`/`7d`）**、Token 详情条（Total、Input 未缓存/Cache Read/Cache Write 悬浮明细、Output、Cache Hit %、校准差值、调用次数）；
  - 若存在扁平订阅/OAuth 调用，单独渲染 `Subscription / OAuth` 条带并标明“不计入付费全局上限”。
- **Consumption Breakdown 多维拆解**：
  - 维度切换：`Provider` / `Model` / `Origin` / `Daily`；口径切换：`\$` / `Tokens`；
  - 列表维度展示比例条、调用数、Token 读写与命中率；`Daily` 维度使用 GPUI 自绘柱状图展示每日趋势与悬浮数值。
- **Rules、策略与账单校准**：
  - `Track token & spend usage` 与 `Enforce budget gate`（无规则时门控禁用）双开关；
  - Global 与单 Provider 规则弹窗编辑（起止日期 `YYYY-MM-DD`、`Current Month` 快捷填充、Auto-renew、Cycle Limit USD、可选滑动窗口时长 `<N>h/<N>d` 与限额）；
  - 预警阈值（50%–95%）、周期时区（系统本地 + 常用 IANA 时区）、未定价模型策略（`Warn` / `Ignore` / `Block`）；
  - **Invoice Calibration**：`Sync to Invoice…` 弹窗输入账单实际金额，预览校准差值后经活跃会话或短生命周期 `pi` 执行 `/budget sync`，下方展示最近 5 条校准记录；底部提供 `budget.json` 就地预览与 `budget.db` Reveal。

---

### Group 4 · Coding（项目可观测、Git、安全与会话）

#### 12. Projects（P2）
定位为**项目与子目录多仓初始化上下文可观测大盘**（`src/pi_config/project_insights.rs` 后台计算）：
- **顶部项目选择器与子仓下钻**：下拉选择任意已添加本地项目，通过**扫描当前文件夹下的子 `.git` 目录**自动识别多仓结构，存在多个子仓时在顶部展示横向子仓芯片（`Whole Folder (N)` + 各子仓名与分支）支持一键下钻分析。
- **4 格 KPI 卡片**：
  1. `Init Context`（启动估算 Token 与参考窗口占比，超 `12,000` Token 或 `10%` 标橙告警）；
  2. `Sessions`（会话总数、消息总数与 `.jsonl` 磁盘占用）；
  3. `Skills`（Model-Visible 数 / 总数与启动 Catalog 消耗 Token）；
  4. `Project Trust` 或 `Repositories`（信任态/子仓数与当前分支）。
- **Section 1 · Initialization Context**：
  - 使用 `pi-rs` 同源 `bytes/4` 估算器，以堆叠进度条拆解 Memory Files（`AGENTS.md`/`CLAUDE.md`）、System Prompt（`SYSTEM.md`/`APPEND_SYSTEM.md`）、Skills XML Catalog 占比；
  - 若该项目存在活跃会话，直接从 `RuntimeRegistry` 读取实时 `ContextBudget` 并排展示“含运行时工具与历史消息的实际占用”；
  - 若项目未信任且存在被跳过的资源，内联展示一键 `Trust Folder` 条；
  - 逐项列出上下文贡献文件（作用域、估算 Token、行数、字节数、占比、Inactive 原因），支持点击 `SettingsFilePreviewModal` 预览或直跳主窗编辑器。
- **Section 2 · Repositories Comparison（多仓可见）**：横向展示各子仓分支、dirty 文件数、上下文 Token、指令文档数、项目技能数，点击即下钻。
- **Section 3 · Sessions**：汇总指标（总数、消息、磁盘、近 7 天、Worktree 数、运行中数），支持 `Recent` / `Largest` 排序，点击 `Open` 投递 `HubCommand::OpenSession`，点击行或预览图标直接用 `FileView` 查看 `.jsonl`。
- **Section 4 · Skills 盘点 & Section 5 · MCP 摘要**：支持 Project / Global / Model-Visible / Issues 多维筛选与搜索，揭示 `Shadowed` / `Untrusted` 冲突与单技能启动 Token 成本；底部列出已声明 MCP 芯片（点击预览 `mcp.json` 或跳转 MCP 页）。

#### 13. Git（P0 · 仅接现有底座）
将 `pi-code` 已有但硬编码的 Git / Worktree / Checkpoint / Diff 底座全面配置化：
- **Worktrees & Checkpoints**：
  - `default_workspace_mode`（新会话默认在本地目录 vs 独立 Git Worktree，联动 [src/worktree.rs](../../src/worktree.rs)）；
  - `worktree_checkout_submodules`；
  - `checkpoint_enabled` 与 `checkpoint_max_untracked_mb`（1/2/5/10 MB，接入 [src/chat/checkpoint.rs](../../src/chat/checkpoint.rs)，捕获前按大小过滤超大未跟踪文件）。
- **Diff Viewer**：
  - `diff_ignore_whitespace`（`-w`）、`diff_show_raw_headers`（显示原始 `@@` hunk 头）、`diff_wrap_lines`、`diff_max_kb`（512KB–10MB），全部接入 [src/diff.rs](../../src/diff.rs) 取代硬编码常量。
  - *(暂不纳入 P0)* `Split Diff` 布局、`Hunk Revert` 确认及项目生命周期脚本待对应功能落地后再挂入。
- **Git & GitHub CLI 环境**：
  - 自定义 `git_executable`（文本输入 + 浏览 + Auto 还原 + `Verify` 异步检测版本）；
  - `GitHub CLI (gh)` 检测区块（后台执行 `gh auth status` 显示 `@username` 就绪状态或引导提示，服务 [src/chat/github_ref.rs](../../src/chat/github_ref.rs)）。
- **Current Repository / Discovered Repositories**：
  - 扫描当前本地项目及其子 `.git` 仓库（多仓时提供下拉切换），展示根路径（复制/Reveal）、当前分支、Origin Remote（复制）与生效 Commit Identity（标注 local override vs global config）；
  - 提供 `Edit Local…` 弹窗修改该仓 `.git/config` 局部 `user.name` / `user.email` 或清除局部覆写。

#### 14. Permissions（P0）
- **Permission Mode**：
  - **新会话默认模式**：下拉选择 `Pi 默认 (Bypass)` 或 6 档模式（`Plan`、`Don't Ask`、`Default`、`Accept Edits`、`Auto`、`Bypass`，复用 [src/chat/permissions.rs](../../src/chat/permissions.rs) 风险排序与配色），**统一以规范 kebab-case（`"accept-edits"`、`"dont-ask"`）** 原子写回当前本地 Setup 的 `<agent_dir>/settings.json`（`permissions.defaultMode`），并修复 `PermissionMode::from_wire` 同时兼容 kebab-case / camelCase / snake_case；
  - **活跃会话实时模式**：若当前存在连接中的 `ChatView` 且支持权限协议，展示即时下拉切换（通过 RPC `set_permission_mode` 立即生效，免重启）；旧版 Pi 显示 `Legacy Pi` 胶囊降级说明。
- **Declarative Tool Rules（`Deny > Ask > Allow`）**：
  - 顶部输入栏：`[桶选择 Deny/Ask/Allow ▾] [规则模式如 Bash(cargo test:*)] [Add Rule]`；
  - 三个分桶卡片分别以红（Deny）/ 橙（Ask）/ 绿（Allow）标题呈现规则数、优先级说明与逐条规则（等宽展示 + 删除按钮）；
  - **双通道同步**：活跃会话在线且支持权限 RPC 时，优先调用 `get_permission_rules` / `add_permission_rule(persist: true)` / `remove_permission_rule(persist: true)` 实现热生效 + 持久化；无活跃会话时通过 `pi_config::permissions` 直接原子读写 `<agent_dir>/settings.json`。

#### 15. Sessions（P0）
- **Agent 运行模式（Modes）**：
  - `Steering`（`one-at-a-time` / `all`）、`Follow-up`（`one-at-a-time` / `all`）、`Auto-compaction`（开关）、`Auto-retry`（开关）；
  - 活跃会话在线时经 RPC（`set_steering_mode` / `set_follow_up_mode` / `set_auto_compaction` / `set_auto_retry`）即时下发，离线时经 `pi_config::modes` 写入当前本地 Setup 的 `settings.json`。
- **Sessions 行为**：`confirm_delete_session` 开关。
- **Session Storage**：只读展示当前本地 Setup 的会话存储目录路径与 `Reveal` 按钮，说明 `pi-code` 只读索引绝不改写历史 JSONL。
- **Hidden Sessions**：从 `RuntimeRegistry` 读取 `HubView.hidden_sessions` 数量，提供一键 `Restore Hidden Sessions`（投递 `HubCommand::RestoreHiddenSessions`）。

---

## 5. 分期交付路线图（Phased Delivery）

| 阶段 | 核心交付物 | 验收里程碑 |
| :--- | :--- | :--- |
| **P0 · 地基、独立窗口与已有底座接线** | 1. `app_bridge.rs`（单实例 `SettingsWindow`、三端 `WindowFrame`、`RuntimeRegistry`（含 `PiFlavor` 与 SSH `machine::Link`）、`HubCommand`）；<br>2. `pi_config::lock`（`fs2` 锁与原子写）+ `defaults` / `permissions` / `modes` / `git_env` + `pi_updates.rs` 双运行时适配；<br>3. `settings_ui` 分栏骨架 + 跨 Tab 搜索 + Setup 切换器 + `FileView` 就地预览；<br>4. 落地 **10 个 Tab**：`General`、`Appearance`（基础 + 11 套预设 + 侧栏快切 Popover）、`Composer`（含 `<agent_dir>/settings.json` 默认模型/Thinking 与现有 Post-Turn 开关）、`Shortcuts`（只读速查）、`Plugins`（App Plugins）、`Pi & Setups`（本地 + 保留迁移的 SSH `remote_setups` + Trust + 统一 RPC 诊断）、`Providers`（迁移 `pi auth` 含本地/远程 Setup）、`Git`（现有底座参数 + 子 `.git` 多仓发现）、`Permissions`、`Sessions`。 | `⌘,` / `Ctrl+,` 弹出三端一致的独立 Settings 窗口并与主窗并排实时联动；原有 Settings 能力（含 SSH `remote_setups` 与 `pi auth`）零回归；`pi-rs` 更新不再误触发裸 `pi update`；所有已有底座全部可视化可配置。 |
| **P1 · 扩展与模型生态闭环** | 1. `pi_config::{features, mcp, skills, plugins, providers}`；<br>2. 落地 **4 个核心扩展页 + 1 个补全**：`Features`（含 JS `pi` 降级与会话态 Workspace 感知）、`MCP`（读盘+实时探测+OAuth+CRUD）、`Skills`（扫描+预览+新建/导入/回收站）、`Plugins & Packages`（补齐 Pi Native Plugins + JS Packages npm 画廊）、`Providers`（补齐 `models.json` 14 预设与 `Load Models` 探测）。 | 用户无需离开 `pi-code` 即可完成 Features 开关、MCP 全生命周期、Skills 创作/管理、Pi 插件/包安装更新以及第三方/本地模型接入，并与终端 `pi` 双向一致。 |
| **P2 · 可观测大盘与深度定制** | 1. 引入 `rusqlite`（bundled 只读）实现 `pi_config::budget` + `Usage & Budget` 完整大盘（含 GPUI 柱状图与 `/budget sync` 校准）；<br>2. 实现 `pi_config::project_insights` + `Projects` 单仓/子目录多仓启动上下文洞察大盘；<br>3. 落地 `Appearance` 的 Dual-Track Color Studio（22 语义 Token + 实时迷你预览 + WCAG 4.5:1 诊断 + 与 Pie 互通的 `.pie-theme.json` 导入导出）；<br>4. （可选）`Shortcuts` 应用内自定义改键。 | 完整具备与 Pie 持平（不含远程）的 FinOps 成本治理、启动上下文可观测性及跨端互通的专业级主题调色体验。 |

---

## 6. 跨平台、国际化与测试策略

### 6.1 跨平台一致性要求
- **窗口与标题栏**：macOS 使用透明标题栏 + 原生红绿灯；Windows 与 Linux 使用 `WindowDecorations::Client` + `window_frame::decorate` + 自定义右上角窗口控制按钮。
- **文件锁与路径**：`fs2::FileExt::lock_exclusive` 跨 macOS/Windows/Linux 兼容；回收站删除复用各平台既有实现（macOS `NSFileManager` / Windows `SHFileOperation` / Linux `gio trash` 或 freedesktop Trash）。
- **快捷键显示**：所有快捷键文本统一经过 [src/keys.rs](../../src/keys.rs) 转换（macOS 显示 `⌘` / `⌥` / `⇧`，Windows/Linux 显示 `Ctrl+` / `Alt+` / `Shift+`）。

### 6.2 国际化（Fluent i18n）
- 严格对齐 [src/i18n.rs](../../src/i18n.rs) 当前 `BUILT_IN` 清单：所有用户可见文案使用字面量 `t!("settings-...")`（静态元数据表通过 `fn() -> String` 闭包包裹字面量 `t!` 调用，确保 `every_text_the_app_asks_for_is_in_english` 静态扫描 100% 覆盖），并在内置的 `assets/languages/en.ftl` 与 `assets/languages/zh-CN.ftl` 中同步补齐，确保 `cargo test -p pi-code i18n` 通过。
- 搜索索引同时保留英文原词与本地化译文，保证双语用户无论输入中文还是英文术语（如 `worktree`、`hashline`、`permissions`）都能命中。

### 6.3 验证与测试矩阵
- **`pi_config` 单元测试**：`lock.rs` 并发锁与未知字段保留测试；`defaults.rs` / `permissions.rs` / `modes.rs` / `providers.rs` JSON 往返测试；`features.rs` 作用域合并与 untrusted 拒绝写入测试；`skills.rs` frontmatter 解析与 slugify 测试；`project_insights.rs` `bytes/4` 估算与 shadowed 识别测试；`budget.rs` 使用临时 SQLite fixture 验证周期/滑动窗口/订阅剥离/校准聚合计算与 malformed fail-closed 行为；`pi_updates.rs` 验证 `PiRs` vs `UpstreamJs` 更新命令分流。
- **`settings.rs` 回归测试**：所有新增 JSONC 键均验证默认值、非法值单项回退，以及 `set_top_level_value` 写回后原注释与相邻字段字节级不变。
- **窗口与集成冒烟验证**：在 macOS 上验证双窗并排主题热切、Permission RPC 热切、主窗关闭连带关闭 Settings 窗、`⌘,` 重复唤起不产生重复窗口、SSH `remote_setups` 迁移无回归；Linux/Windows 交叉验证自定义标题栏拖拽与关闭。

---

## 7. 留给实现者自主裁决的细节（Left to the Builder）

以下实现细节不影响产品边界，由实现阶段按代码实际便利性自主决策：
- `Usage & Budget` 每日柱状图的具体 GPUI 绘制方式（`gpui::canvas` 自定义绘制或 `div` 柱体布局）；
- `Color Studio` 选色器的交互细节（HSV 方形色盘 + 色相条 vs 滑块组合）；
- `SettingsWindow` 窗口尺寸与上次 Tab 在 `state.json` 中的具体序列化键名；
- `SettingsFilePreviewModal` 采用模态浮层还是右侧临时滑出抽屉（保证能清晰展示 `FileView` 且 `Esc` 一键关闭即可）；
- `HubCommand` 内部使用 `mpsc` 通道还是直接在 `main_window.update(cx, ...)` 同步派发（推荐优先直接通过 `WindowHandle::update` 派发以减少异步状态漂移）。
