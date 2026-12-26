//! One pi session: transcript, composer and its own `pi --mode rpc` process.

pub mod annotations;
mod checkpoint;
mod codemode;
mod composer;
mod context_chips;
mod context_strip;
mod dialog;
mod file_target;
mod find;
mod folding;
pub(crate) mod github_ref;
mod log_viewer;
pub(crate) mod mention;
mod minimap;
mod narrator;
mod overlays;
pub mod permissions;
mod plugin_form;
mod plugin_prompt;
mod plugin_view;
mod remote;
mod row_footer;
mod row_tool;
mod row_user;
mod slash;
mod tray;
mod tree;
mod usage;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, RwLock};
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui::{
    Anchor, AnyElement, App, AsyncApp, Context, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, Global, KeyBinding, ListAlignment, ListState, MouseButton, Pixels,
    ScrollHandle, SharedString, Subscription, Task, WeakEntity, Window, actions, anchored,
    deferred, div, list, px,
};
use serde_json::{Value, json};

use crate::attachments::{self, Picture};
use crate::drafts;
use crate::jsonl::{Ending, JsonlMessage, JsonlProcess, LinkChange};
use crate::markdown;
use crate::pi::{self, Installation};
use crate::plugins::{self, CommandContext, PluginEvent, PluginRegistry};
use crate::remote_path;
use crate::selectable::{SelectableText, SelectionEvent, TextSelection};
use crate::session_links::{self, KnownProjects, LinkSpec, LinkState, SessionLinkRule};
use crate::sessions;
use crate::text_input::{self, TextInput};
use crate::ui::AnimationTicker;
use crate::ui::prelude::*;
use file_target::{FileTarget, FoundTarget};

actions!(
    chat,
    [
        Submit,
        SubmitMod,
        FollowUp,
        QueueMessage,
        CancelRun,
        PauseRun,
        ForceAbort,
        TogglePermissionPicker,
        ApproveOnce,
        ApproveSession,
        RejectPermission,
        ToggleModelPicker,
        DismissModelPicker,
        CopySelection,
        ToggleTree,
        Compact,
        TreeUp,
        TreeDown,
        TreeFirst,
        TreeLast,
        TreePreviousBranch,
        TreeNextBranch,
        TreeGo,
        TreeGoWithSummary,
        TreeFork,
        TreeClose,
        LogClose,
        SlashUp,
        SlashDown,
        SlashComplete,
        SlashDismiss,
        HistoryUp,
        HistoryDown,
        DialogUp,
        DialogDown,
        DialogConfirm,
        ReleasePluginView,
        PromptCancel,
        FindInSession,
        FindNext,
        FindPrevious,
        CloseFind,
    ]
);

const KEY_CONTEXT: &str = "Chat";
const MODEL_PICKER_CONTEXT: &str = "ModelPicker";
const TREE_CONTEXT: &str = "SessionTree";
const SLASH_CONTEXT: &str = "SlashMenu";
const HISTORY_CONTEXT: &str = "ComposerHistory";
/// What the message field says while it is empty.
fn composer_placeholder() -> String {
    t!("chat-message-placeholder")
}
/// Ignore the chip click that arrives right after a click outside closed the picker.
const PICKER_REOPEN_GUARD: Duration = Duration::from_millis(250);
/// Upper bound of pi records applied per UI update, so a burst cannot hold
/// the foreground thread long enough to delay input.
const MAX_RECORDS_PER_UPDATE: usize = 256;
const LIST_OVERDRAW: f32 = 600.;
/// Symmetrical horizontal padding of a chat row, matching Pie's conversation column.
const ROW_GUTTER: f32 = 22.;
const ROW_GROUP: &str = "chat-row";
const TOOL_OUTPUT_PREVIEW_LINES: usize = 12;
const TOOL_OUTPUT_PREVIEW_CHARS: usize = 2_000;

const RPC_LOG_CAPACITY: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RpcDirection {
    In,
    Out,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RpcPayloadEntry {
    pub at_ms: i64,
    pub direction: RpcDirection,
    pub session: String,
    pub payload: String,
}

/// Bounded 200-entry in-memory ring buffer for live JSON-RPC payloads, gated
/// on `Settings::record_rpc_payloads`.
#[derive(Default)]
pub struct RpcPayloadLog {
    entries: VecDeque<RpcPayloadEntry>,
}

static RPC_RECORDING: AtomicBool = AtomicBool::new(false);
static GLOBAL_RPC_LOG: LazyLock<RwLock<RpcPayloadLog>> =
    LazyLock::new(|| RwLock::new(RpcPayloadLog::default()));

impl RpcPayloadLog {
    pub fn push(&mut self, direction: RpcDirection, session: impl Into<String>, payload: String) {
        if self.entries.len() >= RPC_LOG_CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(RpcPayloadEntry {
            at_ms: now_ms(),
            direction,
            session: session.into(),
            payload,
        });
    }

    #[cfg(test)]
    pub fn entries(&self) -> &VecDeque<RpcPayloadEntry> {
        &self.entries
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn set_recording(enabled: bool) {
        RPC_RECORDING.store(enabled, Ordering::Relaxed);
    }

    pub fn is_recording() -> bool {
        RPC_RECORDING.load(Ordering::Relaxed)
    }

    pub fn record_global(direction: RpcDirection, session: &str, value: &Value) {
        if !Self::is_recording() {
            return;
        }
        let mut rendered = value.to_string();
        if rendered.len() > 4096 {
            let mut end = 4096;
            while end > 0 && !rendered.is_char_boundary(end) {
                end -= 1;
            }
            rendered.truncate(end);
            rendered.push('…');
        }
        if let Ok(mut guard) = GLOBAL_RPC_LOG.write() {
            guard.push(direction, session, rendered);
        }
    }

    pub fn snapshot() -> Vec<RpcPayloadEntry> {
        GLOBAL_RPC_LOG
            .read()
            .map(|guard| guard.entries.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear_global() {
        if let Ok(mut guard) = GLOBAL_RPC_LOG.write() {
            guard.clear();
        }
    }
}

pub(crate) fn should_send_desktop_notification(
    enabled: bool,
    is_main_role: bool,
    main_window_active: bool,
    is_active_chat: bool,
) -> bool {
    enabled && is_main_role && !(main_window_active && is_active_chat)
}

#[cfg(test)]
pub(crate) fn apply_with_rollback<T: Clone, E>(
    slot: &mut T,
    next: T,
    send: impl FnOnce() -> Result<(), E>,
) -> Result<(), E> {
    let previous = slot.clone();
    *slot = next;
    match send() {
        Ok(()) => Ok(()),
        Err(err) => {
            *slot = previous;
            Err(err)
        }
    }
}

pub fn bind_keys(cx: &mut App) {
    let bindings = [
        KeyBinding::new("enter", Submit, Some(text_input::KEY_CONTEXT)),
        crate::keys::key_binding("cmd-enter", SubmitMod, Some(text_input::KEY_CONTEXT), cx),
        crate::keys::key_binding_for(
            "follow_up",
            "alt-enter",
            FollowUp,
            Some(text_input::KEY_CONTEXT),
            cx,
        ),
        KeyBinding::new("escape", CancelRun, Some(KEY_CONTEXT)),
        crate::keys::key_binding_for("pause_run", "alt-cmd-p", PauseRun, Some(KEY_CONTEXT), cx),
        crate::keys::key_binding_for("force_abort", "cmd-.", ForceAbort, Some(KEY_CONTEXT), cx),
        crate::keys::key_binding_for(
            "permission_mode",
            "cmd-shift-a",
            TogglePermissionPicker,
            Some(KEY_CONTEXT),
            cx,
        ),
        crate::keys::key_binding_for(
            "approve_once",
            "alt-cmd-y",
            ApproveOnce,
            Some(KEY_CONTEXT),
            cx,
        ),
        crate::keys::key_binding_for(
            "approve_session",
            "alt-cmd-s",
            ApproveSession,
            Some(KEY_CONTEXT),
            cx,
        ),
        crate::keys::key_binding_for(
            "reject_permission",
            "alt-cmd-n",
            RejectPermission,
            Some(KEY_CONTEXT),
            cx,
        ),
        crate::keys::key_binding_for(
            "change_model",
            "cmd-shift-m",
            ToggleModelPicker,
            Some(KEY_CONTEXT),
            cx,
        ),
        // Text selected in the transcript; the composer has its own cmd-c.
        crate::keys::key_binding("cmd-c", CopySelection, Some(KEY_CONTEXT), cx),
        KeyBinding::new("escape", DismissModelPicker, Some(MODEL_PICKER_CONTEXT)),
        crate::keys::key_binding_for(
            "session_tree",
            "cmd-shift-t",
            ToggleTree,
            Some(KEY_CONTEXT),
            cx,
        ),
        crate::keys::key_binding_for("compact", "cmd-shift-c", Compact, Some(KEY_CONTEXT), cx),
        KeyBinding::new("up", TreeUp, Some(TREE_CONTEXT)),
        KeyBinding::new("k", TreeUp, Some(TREE_CONTEXT)),
        KeyBinding::new("down", TreeDown, Some(TREE_CONTEXT)),
        KeyBinding::new("j", TreeDown, Some(TREE_CONTEXT)),
        crate::keys::key_binding("cmd-up", TreeFirst, Some(TREE_CONTEXT), cx),
        KeyBinding::new("home", TreeFirst, Some(TREE_CONTEXT)),
        crate::keys::key_binding("cmd-down", TreeLast, Some(TREE_CONTEXT), cx),
        KeyBinding::new("end", TreeLast, Some(TREE_CONTEXT)),
        KeyBinding::new("left", TreePreviousBranch, Some(TREE_CONTEXT)),
        KeyBinding::new("right", TreeNextBranch, Some(TREE_CONTEXT)),
        KeyBinding::new("enter", TreeGo, Some(TREE_CONTEXT)),
        KeyBinding::new("alt-enter", TreeGoWithSummary, Some(TREE_CONTEXT)),
        crate::keys::key_binding("cmd-enter", TreeFork, Some(TREE_CONTEXT), cx),
        KeyBinding::new("escape", TreeClose, Some(TREE_CONTEXT)),
        KeyBinding::new("escape", LogClose, Some(log_viewer::LOG_CONTEXT)),
        KeyBinding::new("up", SlashUp, Some(SLASH_CONTEXT)),
        KeyBinding::new("down", SlashDown, Some(SLASH_CONTEXT)),
        KeyBinding::new("tab", SlashComplete, Some(SLASH_CONTEXT)),
        KeyBinding::new("escape", SlashDismiss, Some(SLASH_CONTEXT)),
        KeyBinding::new("up", HistoryUp, Some(HISTORY_CONTEXT)),
        KeyBinding::new("down", HistoryDown, Some(HISTORY_CONTEXT)),
        KeyBinding::new("up", DialogUp, Some(dialog::DIALOG_CONTEXT)),
        KeyBinding::new("down", DialogDown, Some(dialog::DIALOG_CONTEXT)),
        KeyBinding::new("enter", DialogConfirm, Some(dialog::DIALOG_CONTEXT)),
        KeyBinding::new(
            "escape",
            ReleasePluginView,
            Some(plugin_view::PLUGIN_VIEW_CONTEXT),
        ),
        KeyBinding::new("escape", PromptCancel, Some(plugin_prompt::PROMPT_CONTEXT)),
        crate::keys::key_binding_for("find", "cmd-f", FindInSession, Some(KEY_CONTEXT), cx),
        crate::keys::key_binding("cmd-g", FindNext, Some(KEY_CONTEXT), cx),
        crate::keys::key_binding("cmd-shift-g", FindPrevious, Some(KEY_CONTEXT), cx),
        KeyBinding::new("escape", CloseFind, Some(find::FIND_CONTEXT)),
    ];
    cx.bind_keys(bindings);
    // The usual find keys on Linux and Windows.
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("f3", FindNext, Some(KEY_CONTEXT)),
        KeyBinding::new("shift-f3", FindPrevious, Some(KEY_CONTEXT)),
    ]);
    // The terminal's copy shortcut on Linux; compact is Ctrl+Alt+C there (keys.rs).
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([KeyBinding::new(
        "ctrl-shift-c",
        CopySelection,
        Some(KEY_CONTEXT),
    )]);
}

/// Whether step details (thought text, tool output) start expanded, for all
/// chats. Steps themselves are always shown. Toggled from the title bar and
/// remembered by the hub; toggling also resets per-item choices.
pub struct DetailsExpanded {
    pub expanded: bool,
}

impl Global for DetailsExpanded {}

/// The height the user dragged the preview in the session tree to, for all
/// chats; `None` until then (the preview is as tall as its text, up to a
/// third of the tree). Remembered by the hub.
pub struct TreePreviewHeight(pub Option<f32>);

impl Global for TreePreviewHeight {}

/// Smallest preview, and the least the list above it keeps.
const TREE_PREVIEW_MIN: f32 = 60.;
const TREE_LIST_MIN: f32 = 90.;

/// Horizontal padding of a chat row.
fn row_gutter(_settings: &crate::settings::Settings) -> Pixels {
    px(ROW_GUTTER)
}

fn details_expanded(cx: &App) -> bool {
    cx.try_global::<DetailsExpanded>()
        .is_some_and(|details| details.expanded)
}

#[derive(Clone, PartialEq)]
struct ModelInfo {
    provider: SharedString,
    id: SharedString,
    name: SharedString,
    context_window: Option<u64>,
    /// Runs on this computer or in its network; there is nothing to pay.
    is_local: bool,
}

impl ModelInfo {
    fn from_value(value: &Value) -> Option<Self> {
        let provider = value["provider"].as_str()?;
        let id = value["id"].as_str()?;
        let is_local = value["baseUrl"]
            .as_str()
            .is_some_and(usage::is_local_endpoint)
            || usage::is_local_provider_name(provider);
        Some(Self {
            provider: SharedString::from(provider.to_string()),
            id: SharedString::from(id.to_string()),
            name: SharedString::from(value["name"].as_str().unwrap_or(id).to_string()),
            context_window: value["contextWindow"].as_u64(),
            is_local,
        })
    }

    fn matches(&self, query: &str) -> bool {
        let haystack = format!("{} {} {}", self.name, self.id, self.provider).to_lowercase();
        query
            .split_whitespace()
            .all(|token| haystack.contains(&token.to_lowercase()))
    }
}

struct ModelPicker {
    filter: Entity<TextInput>,
    highlighted: usize,
    scroll: ScrollHandle,
    scroll_to_highlight: bool,
    _filter_subscription: Subscription,
}

enum Connection {
    Ready(JsonlProcess),
    Failed(String),
    Exited(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatStatus {
    Ready,
    Busy,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatRole {
    Main,
    Sidecar { linked_to_main: bool },
}

/// What the bar at the bottom of the window shows about a session.
pub struct UsageSnapshot {
    pub model: SharedString,
    pub provider: SharedString,
    pub is_local: bool,
    pub subscription: bool,
    /// Share of the context window in use, once pi knows it.
    pub context: Option<f32>,
    /// pi compacts soon, or the window is almost full.
    pub context_is_short: bool,
    /// Name and used percent.
    pub limits: Vec<(String, f32)>,
    pub cost: f64,
}

/// Semantic changes the sidebar cares about. Streaming text does not emit.
pub enum ChatEvent {
    /// Title, session file or running state changed.
    Changed,
    /// The model, its context, the plan limits or the cost changed.
    UsageChanged,
    /// pi finished all automatic work; the session file is up to date.
    Settled,
    /// `/new`: start a new session in the same project.
    NewSession,
    /// A session link in a tool call was clicked; `workspace` is a project
    /// in the sidebar.
    OpenSession { workspace: PathBuf, file: PathBuf },
    /// `/login [provider]` or `/logout`: the app's provider settings.
    Login { provider: Option<String> },
    /// An `@file` mention or the path of a file tool was clicked.
    OpenFile { path: PathBuf, line: Option<u32> },
    /// The clicked file is not on disk.
    FileMissing(PathBuf),
    /// Post-turn strip asked to open the right-dock git diff panel.
    ReviewChanges,
    /// Per-turn modified files footer asked to open a turn-scoped Review tab.
    OpenTurnReview {
        paths: Vec<PathBuf>,
        prompt: Option<String>,
    },
    /// Composer usage popover asked to open the Session Info inspector tab.
    OpenSessionInfo,
    /// Post-turn strip asked to open the integrated terminal panel.
    OpenTerminal,
    /// Empty-chat Context Strip asked to start a fresh chat in another project.
    SwitchProject(PathBuf),
    /// Empty-chat Context Strip asked to open the Add Project folder picker.
    AddProject,
    /// Empty-chat Context Strip asked to open the Worktree management popover.
    OpenWorktreeManager(PathBuf),
    /// Empty session lazily isolated itself into a new Git worktree on first send.
    WorktreePromoted {
        worktree_path: PathBuf,
        branch: String,
    },
    /// User asked Sidecar companion thread about a selected quote, annotation, or reply.
    AskSidecar {
        source_label: Option<String>,
        body: String,
    },
    /// Sidecar header toggled `Linked ⇄ Standalone` mode.
    ToggleSidecarLink(bool),
    /// Sidecar pushed its latest conclusion back to the Main chat composer.
    SendConclusionToMain(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ShellCommand<'a> {
    command: &'a str,
    exclude_from_context: bool,
}

/// `!command` and `!!command`, as in pi's terminal: the second one keeps the
/// command and its output from the model.
fn parse_shell_command(message: &str) -> Option<ShellCommand<'_>> {
    let rest = message.trim().strip_prefix('!')?;
    let (command, exclude_from_context) = match rest.strip_prefix('!') {
        Some(rest) => (rest.trim(), true),
        None => (rest.trim(), false),
    };
    (!command.is_empty()).then_some(ShellCommand {
        command,
        exclude_from_context,
    })
}

/// A message that waits until pi is done.
struct QueuedMessage {
    id: u64,
    /// As it was in the message field, to edit it again.
    draft: drafts::Draft,
    /// The same with paths in place of the chips.
    text: String,
}

/// Where a message on its way to pi comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Composer,
    /// `steer`: the person sent it now instead of letting it wait.
    Queue {
        id: u64,
        steer: bool,
    },
}

/// A `!command` that runs now.
struct RunningBash {
    /// Of the request; its output events carry it too.
    id: String,
    row: usize,
    /// The end of what it has printed so far.
    output: String,
}

impl RunningBash {
    /// As much as pi keeps of the output of a command.
    const KEPT_BYTES: usize = 50 * 1024;

    fn append(&mut self, text: &str) {
        self.output.push_str(text);
        // Cut now and then, not for every chunk.
        if self.output.len() > 2 * Self::KEPT_BYTES {
            let mut start = self.output.len() - Self::KEPT_BYTES;
            while !self.output.is_char_boundary(start) {
                start += 1;
            }
            self.output.drain(..start);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SummaryKind {
    Compaction,
    Branch,
}

#[derive(Clone, PartialEq)]
enum SummaryState {
    Running,
    Done,
    Failed(String),
    Aborted,
}

/// What the agent asked a tool to do, as far as the one line in the header
/// does not say it: a long command, the content of a new file, options.
#[derive(Clone, Default)]
struct ToolCall {
    /// Everything; empty when the header says it all.
    text: Arc<str>,
    /// The first part of it, for the transcript.
    preview: SharedString,
    /// Of the text, for its colors.
    language: Option<String>,
}

impl ToolCall {
    /// A command that is one line up to this long needs no second look.
    const SHORT: usize = 60;
    const PREVIEW_LINES: usize = 30;
    const PREVIEW_CHARS: usize = 4_000;

    fn new(tool: &str, args: &Value) -> Self {
        let (text, language) = Self::text(tool, args);
        if text.is_empty() {
            return Self::default();
        }
        Self {
            preview: first_lines(&text, Self::PREVIEW_LINES, Self::PREVIEW_CHARS).into(),
            text: text.into(),
            language,
        }
    }

    fn text(tool: &str, args: &Value) -> (String, Option<String>) {
        if codemode::is_codemode(tool)
            && let Some(code) = codemode::extract_code(args)
        {
            return (code, Some("js".to_string()));
        }
        let Some(fields) = args.as_object() else {
            return (String::new(), None);
        };
        // What the header shows in full is not repeated.
        let in_header = PREFERRED_KEYS
            .into_iter()
            .find(|key| args[*key].is_string())
            .filter(|key| {
                let value = args[*key].as_str().unwrap_or_default().trim_end();
                !value.contains('\n') && value.chars().count() <= Self::SHORT
            });
        let rest = || {
            fields
                .iter()
                .filter(move |(key, _)| Some(key.as_str()) != in_header)
        };
        // A command or a file reads best as it is.
        let body = match tool {
            _ if is_shell(tool) => Some(("command", "bash".to_string())),
            "write" => Some(("content", String::new())),
            _ => None,
        };
        if let Some((key, language)) = body
            && let Some(value) = args[key].as_str()
        {
            if in_header == Some(key) {
                return (String::new(), None);
            }
            let language = if key == "content" {
                args["path"]
                    .as_str()
                    .or(args["file_path"].as_str())
                    .and_then(tool_output_language)
                    .map(str::to_string)
            } else {
                Some(language)
            };
            return (value.trim_end().to_string(), language);
        }
        let lines: Vec<String> = rest()
            .map(|(key, value)| match value.as_str() {
                Some(text) if text.contains('\n') => format!("{key}:\n{}", text.trim_end()),
                Some(text) => format!("{key}: {text}"),
                None if value.is_object() || value.is_array() => format!(
                    "{key}: {}",
                    serde_json::to_string_pretty(value).unwrap_or_default()
                ),
                None => format!("{key}: {value}"),
            })
            .collect();
        (lines.join("\n"), None)
    }

    fn is_cut(&self) -> bool {
        self.preview.len() < self.text.len()
    }
}

/// The start of `text`, on whole characters, at most so long.
fn first_lines(text: &str, lines: usize, chars: usize) -> String {
    let end = text
        .match_indices('\n')
        .nth(lines - 1)
        .map_or(text.len(), |(end, _)| end);
    let end = text[..end]
        .char_indices()
        .nth(chars)
        .map_or(end, |(end, _)| end);
    text[..end].to_string()
}

/// A tool call's output beyond the row's preview.
#[derive(Clone, Default)]
struct ToolLog {
    /// The latest output pi reported. bash sends its last 2,000 lines or
    /// 50 KB, whichever is less, and saves the whole output to `file`.
    text: Arc<str>,
    /// The complete output, when pi saved it because it was cut.
    file: Option<PathBuf>,
    started: Option<Instant>,
    duration_ms: Option<u64>,
}

/// The session tree overlay (`/tree`, ⌘⇧T).
struct TreeView {
    /// `None` until `get_entries` answers.
    lines: Option<Vec<tree::TreeLine>>,
    selected: usize,
    scroll: ScrollHandle,
    scroll_to_selected: bool,
    focus: FocusHandle,
    /// Tracks the preview under the list, for its size when a drag starts.
    preview_scroll: ScrollHandle,
    /// Height of the preview, once dragged (see `TreePreviewHeight`).
    preview_height: Option<f32>,
    /// A drag of the preview's top edge: the pointer's y and the preview's
    /// height when it started, and the height the list and the preview share.
    preview_drag: Option<(f32, f32, f32)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolStatus {
    Running,
    Done,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AssistantPhase {
    Commentary,
    FinalAnswer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StopReason {
    Stop,
    ToolUse,
    Error,
    Aborted,
    Other,
}

/// Rows are append-only. Indices therefore stay stable, which keeps
/// `ListState::splice` bookkeeping trivial.
enum Row {
    User {
        text: SharedString,
        steering: bool,
        /// Pasted images (their paths are in the text) and inline images.
        images: Vec<Picture>,
        /// When it was sent, Unix ms.
        at: Option<i64>,
    },
    Assistant {
        /// When pi started answering, Unix ms.
        at: Option<i64>,
        text: String,
        /// Thinking content blocks, in order.
        thinking: Vec<String>,
        streaming: bool,
        error: Option<String>,
        /// Thoughts the user opened or closed (index into `split_thoughts`),
        /// overriding the global default. Kept in the row so they survive
        /// scrolling the virtualized list.
        thought_overrides: BTreeMap<usize, bool>,
        /// Usage and latency metrics for this answer (live or persisted).
        speed: Option<AnswerMetrics>,
        /// Optional OpenAI Responses API semantic phase (`commentary` vs
        /// `final_answer`), parsed from `phase` or `textSignature`.
        phase: Option<AssistantPhase>,
        /// True when the same assistant message also emitted tool calls,
        /// marking any prose in this row as pre-tool commentary.
        has_sibling_tool_call: bool,
        /// Normalized provider `stopReason` once known.
        stop_reason: Option<StopReason>,
        /// True when this row was split out as a commentary prelude from a
        /// single assistant message that also contained a final answer block.
        split_prelude: bool,
    },
    Tool {
        name: String,
        detail: String,
        /// What `detail` leaves out of the call.
        call: ToolCall,
        /// The file of a `read`, `write` or `edit`, opened by a click on it.
        file: Option<FileTarget>,
        status: ToolStatus,
        output: String,
        /// Images the tool returned (e.g. `read` on a picture).
        images: Vec<Picture>,
        /// The user's choice; `None` follows the global default.
        expanded: Option<bool>,
        /// The tool call id when a plugin draws a live view in this row.
        view: Option<SharedString>,
        /// Everything the tool printed, for the log viewer.
        log: Box<ToolLog>,
        /// Other pi sessions this call points to (see `session_links`).
        links: Vec<LinkSpec>,
        /// Added/removed line counts parsed from write/edit diff results.
        diff_stats: Option<codemode::DiffStats>,
        /// Structured nested calls, console logs, and script error for Codemode.
        codemode_details: Option<Box<codemode::CodemodeDetails>>,
        /// Usage/latency of a tool-only assistant message in history when no
        /// `Row::Assistant` was emitted for that step.
        assistant_speed: Option<AnswerMetrics>,
    },
    Notice {
        tone: Tone,
        text: String,
    },
    /// A compaction (manual or automatic) or a branch summary.
    Summary {
        kind: SummaryKind,
        state: SummaryState,
        summary: String,
        tokens_before: Option<u64>,
        tokens_after: Option<u64>,
        expanded: bool,
    },
    /// A question from an extension (see `dialog`).
    Dialog(dialog::DialogRow),
}

/// Token usage, cache efficiency, latency, and throughput of an assistant
/// response. Populated from persisted `usage` / `durationMs` / `ttftMs` fields
/// when available, falling back to `answer_clock` for live streams from older
/// `pi` binaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AnswerMetrics {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub timed_output_tokens: u64,
    pub cache_read_tokens: u64,
    pub total_tokens: u64,
    pub ttft_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub gen_ms: Option<u64>,
}

impl AnswerMetrics {
    /// Shorter than this a throughput sample reflects event batching noise.
    const MIN_GEN_MS: u64 = 100;

    pub(super) fn from_message(
        message: &Value,
        has_visible_thinking: bool,
        live_clock: Option<(Instant, Option<Instant>, Instant)>,
    ) -> Option<Self> {
        let usage = &message["usage"];
        let raw_input = usage["input"].as_u64().unwrap_or_default();
        let output_tokens = usage["output"].as_u64().unwrap_or_default();
        let cache_read_tokens = usage["cacheRead"].as_u64().unwrap_or_default();
        let cache_write_tokens = usage["cacheWrite"].as_u64().unwrap_or_default();
        let reasoning_tokens = usage["reasoning"].as_u64().unwrap_or_default();

        let input_tokens = raw_input
            .saturating_add(cache_read_tokens)
            .saturating_add(cache_write_tokens);
        let total_tokens = input_tokens.saturating_add(output_tokens);

        let clock_duration_ms = live_clock.and_then(|(started, _, ended)| {
            ended
                .checked_duration_since(started)
                .map(|d| d.as_millis() as u64)
        });
        let clock_ttft_ms = live_clock
            .and_then(|(started, first_output, _)| {
                first_output?
                    .checked_duration_since(started)
                    .map(|d| d.as_millis() as u64)
            })
            .filter(|&ms| ms > 0);

        let duration_ms = message["durationMs"].as_u64().or(clock_duration_ms);
        let ttft_ms = message["ttftMs"].as_u64().or(clock_ttft_ms);

        if total_tokens == 0 && duration_ms.is_none() {
            return None;
        }

        let hidden_reasoning = reasoning_tokens > 0 && !has_visible_thinking;
        let gen_ms = match (hidden_reasoning, duration_ms, ttft_ms) {
            (true, Some(dur), _) => Some(dur),
            (false, Some(dur), Some(ttft)) if ttft < dur => Some(dur - ttft),
            (_, Some(dur), _) => Some(dur),
            _ => None,
        };

        Some(Self {
            input_tokens,
            output_tokens,
            timed_output_tokens: if gen_ms.is_some() { output_tokens } else { 0 },
            cache_read_tokens,
            total_tokens,
            ttft_ms,
            duration_ms,
            gen_ms,
        })
    }

    /// Tokens per second over the effective generation window.
    pub(super) fn rate(&self) -> Option<f64> {
        let gen_ms = self.gen_ms?;
        if self.timed_output_tokens == 0 || gen_ms < Self::MIN_GEN_MS {
            return None;
        }
        Some(self.timed_output_tokens as f64 / (gen_ms as f64 / 1000.0))
    }

    /// Compact footer badge: `48 tok/s`, or `7.4 tok/s` under 10.
    pub(super) fn label(&self) -> Option<String> {
        let rate = self.rate()?;
        let rate = if rate < 10.0 {
            format!("{rate:.1}")
        } else {
            format!("{rate:.0}")
        };
        Some(t!("chat-speed-rate", rate = rate))
    }

    /// Hover card value with 1 decimal place: `394.9`.
    pub(super) fn card_rate(&self) -> Option<String> {
        self.rate().map(|rate| format!("{rate:.1}"))
    }

    /// Prompt cache hit share: `99.0%` (`0.0%` when input is 0).
    pub(super) fn cache_hit_rate(&self) -> String {
        if self.input_tokens == 0 {
            return "0.0%".to_string();
        }
        let pct = self.cache_read_tokens as f64 / self.input_tokens as f64 * 100.0;
        format!("{pct:.1}%")
    }

    /// `1.2k tokens in 25.7 s` (used in the session usage popover).
    pub(super) fn detail(&self) -> Option<String> {
        let gen_ms = self.gen_ms?;
        if self.timed_output_tokens == 0 || gen_ms < Self::MIN_GEN_MS {
            return None;
        }
        Some(t!(
            "chat-speed-detail",
            tokens = format_tokens(self.timed_output_tokens),
            seconds = format!("{:.1}", gen_ms as f64 / 1000.0)
        ))
    }
}

/// A fork in progress: pi forks only from a user message, so a fork from
/// any other item continues after its turn (or clones the whole branch when
/// it is in the last turn).
enum Forking {
    /// Waiting for `get_fork_messages` to find the entry id of a user message.
    Resolving {
        /// Position among user messages, counted from the last one.
        from_end: usize,
        text: String,
        /// Put the message back in the composer (a fork from that message).
        edit: bool,
    },
    /// `fork` or `clone` was sent.
    Switching { edit: bool },
}

/// A move to a transcript message (the row's "go back here" button), waiting
/// for `get_entries` to find the message's entry.
struct Jumping {
    kind: tree::NodeKind,
    /// Position among the transcript's messages of this kind, counted from
    /// the last one.
    from_end: usize,
    text: String,
}

/// Runtime capabilities advertised by `pi-rs` in `get_state.data.capabilities`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Capabilities {
    permissions: bool,
    suspend: bool,
    workspace: bool,
    session_inspect: bool,
    runs: bool,
    navigate_tree: bool,
}

impl Capabilities {
    fn from_value(value: &Value) -> Self {
        let Some(map) = value.as_object() else {
            return Self::default();
        };
        let flag = |key: &str| map.get(key).and_then(Value::as_bool).unwrap_or(false);
        Self {
            permissions: flag("permissions"),
            suspend: flag("suspend"),
            workspace: flag("workspace"),
            session_inspect: flag("sessionInspect"),
            runs: flag("runs"),
            // `pi-rs` exposes native `navigate_tree` whenever `capabilities` is present.
            navigate_tree: true,
        }
    }
}

pub struct ChatView {
    /// Whether this view is the primary conversation or a Sidecar companion thread.
    role: ChatRole,
    /// How plugins name this open session (`sessions.*`).
    handle: String,
    /// pi commands sent for plugins, by request id.
    plugin_calls: HashMap<String, remote::PluginCall>,
    workspace: PathBuf,
    session_file: Option<PathBuf>,
    /// What the text in the composer is kept for (see `drafts`).
    draft_owner: drafts::Owner,
    session_name: Option<String>,
    installation: Installation,
    connection: Connection,
    /// The connection to the machine of this session is gone, and why; pi
    /// there goes on working.
    offline: Option<String>,
    /// This pi continues one that ended while nobody was connected.
    continues_after_gap: bool,
    /// pi may be in the middle of its work when this window comes to it:
    /// what it says waits for the history in `held`.
    catching_up: bool,
    held: Vec<Value>,
    /// Attachments and skills of a message on their way to the machine.
    preparing: bool,
    _prepare_task: Task<()>,
    loading_history: bool,
    /// A prompt was sent and pi has not started (or rejected) it yet.
    pending_prompt: bool,
    /// Set when rows were replaced wholesale; the list must be reset, not spliced.
    needs_list_reset: bool,
    /// The history from `get_messages` is in `rows`.
    history_loaded: bool,
    /// A line from session search to scroll to once the history is shown.
    reveal: Option<String>,
    /// After scrolling to the message: move this far into it (share of its
    /// height) once it has been laid out, so the line itself is in view.
    reveal_within: Option<(usize, f32)>,
    model: Option<ModelInfo>,
    thinking_level: Option<String>,
    thinking_levels: Vec<SharedString>,
    available_models: Option<Vec<ModelInfo>>,
    model_picker: Option<ModelPicker>,
    /// `set_model` was sent and not answered yet.
    switching_model: bool,
    forking: Option<Forking>,
    jumping: Option<Jumping>,
    /// The session switched to a fork; the sidebar should reload its list.
    forked: bool,
    /// Built-in commands plus pi's (`get_commands`).
    slash_commands: Vec<slash::SlashCommand>,
    slash_highlight: usize,
    /// Composer text at which the user closed the menu with Esc.
    slash_dismissed: Option<SharedString>,
    slash_scroll: ScrollHandle,
    /// Project file index for `@` mentions, loaded lazily in the background.
    mention_state: mention::IndexState,
    mention_highlight: usize,
    /// Composer text at which the user closed the `@` menu with Esc.
    mention_dismissed: Option<SharedString>,
    mention_scroll: ScrollHandle,
    _mention_task: Task<()>,
    /// Carried context chips above the composer (`Quote`, `Annotations`, `GitHubRef`, etc.).
    composer_contexts: Vec<context_chips::PromptContext>,
    next_context_id: u64,
    inspecting_context_id: Option<u64>,
    /// `#` GitHub PR/Issue completion cache and state.
    github_ref_state: github_ref::GitHubRefState,
    github_ref_highlight: usize,
    github_ref_dismissed: Option<SharedString>,
    _github_ref_task: Task<()>,
    /// Category key currently hovered in the Context Budget breakdown bar/legend.
    hovered_budget_category: Option<String>,
    /// Whether the Project Access section inside the permission mode popover is expanded.
    permission_trust_expanded: bool,
    /// Optional provider filter pill selected inside the model picker.
    model_provider_filter: Option<SharedString>,
    /// Active in-place editor inside a historical user message bubble.
    inline_edit: Option<row_user::InlineEditState>,
    /// Serialized prompt waiting to send automatically once tree navigation completes.
    pending_inline_resend: Option<String>,
    /// Long user rows explicitly expanded by the user.
    expanded_user_rows: HashSet<usize>,
    /// Carried context chips expanded inside user bubbles `(row_index, context_id)`.
    expanded_user_contexts: HashSet<(usize, u64)>,
    /// Active user-turn sibling branches computed from `get_entries`.
    branch_siblings: Vec<tree::UserBranchInfo>,
    /// Hidden Git ref checkpoints captured before user turns, keyed by row index.
    turn_checkpoints: HashMap<usize, checkpoint::TurnCheckpoint>,
    /// Active checkpoint restore confirmation modal.
    checkpoint_restore: Option<checkpoint::CheckpointRestorePreview>,
    checkpoint_dialog_handle: gpuicn::dialog::DialogHandle,
    /// Per-turn modified file summaries keyed by each settled turn's final reply row.
    turn_file_summaries: HashMap<usize, Vec<row_footer::TurnFileChange>>,
    /// Per-turn aggregated usage/latency metrics keyed by each settled turn's final reply row.
    turn_usage_summaries: HashMap<usize, AnswerMetrics>,
    /// Per-turn modified-files footer cards expanded by the user.
    expanded_turn_file_footers: HashSet<usize>,
    /// Codemode nested-call lists expanded past the 6-item preview.
    expanded_codemode_lists: HashSet<usize>,
    /// Individual nested calls inside Codemode expanded to show output/diff.
    expanded_codemode_calls: HashSet<(usize, String)>,
    /// Codemode script source drawers expanded by the user.
    expanded_codemode_scripts: HashSet<usize>,
    /// Codemode output/console drawers expanded by the user.
    expanded_codemode_outputs: HashSet<usize>,
    /// User turn row currently hovered in the left `TurnMinimap`.
    hovered_minimap_turn: Option<usize>,
    /// Measured transcript container width for auto-hiding `TurnMinimap`.
    transcript_pane_width: std::rc::Rc<std::cell::Cell<f32>>,
    /// Image open in the fullscreen `gpuicn` Lightbox overlay.
    lightbox_image: Option<Picture>,
    lightbox_handle: gpuicn::dialog::DialogHandle,
    lightbox_state: Option<Entity<gpuicn::lightbox::LightboxState>>,
    /// Cross-surface pending annotations pool docked in the composer tray.
    pending_annotations: Vec<annotations::PendingAnnotation>,
    next_annotation_id: u64,
    annotations_tray_expanded: bool,
    quick_annotation: Option<annotations::QuickAnnotationDraft>,
    annotation_dialog_handle: gpuicn::dialog::DialogHandle,
    focus_quick_annotation: bool,
    /// Position while stepping through previous user messages with Up/Down.
    history_index: Option<usize>,
    /// Exact composer text placed by history navigation; any edit leaves
    /// history mode, so Up and Down never overwrite text the user typed.
    history_recalled: Option<SharedString>,
    compacting: bool,
    tree: Option<TreeView>,
    /// The full output of one tool call (the row's log button).
    log_viewer: Option<log_viewer::LogViewer>,
    /// The tool call the log viewer shows just ended: load its full log.
    log_finished: Option<usize>,
    /// A tree navigation prompt in flight: request id and the text to put
    /// back into the composer (when moving to a user message).
    navigating: Option<(String, Option<String>)>,
    /// Timestamp of the latest `turn_start` or non-assistant `message_end`
    /// right before an LLM HTTP request is dispatched (`message_start` for
    /// `assistant` only arrives after HTTP 200 headers + first chunk).
    request_started: Option<Instant>,
    /// For the answer being written: when its request started and when its
    /// first content token arrived.
    answer_clock: Option<(Instant, Option<Instant>)>,
    /// The speed of the last answer measured in this session.
    last_speed: Option<AnswerMetrics>,
    usage_stats: Option<usage::Stats>,
    usage_extra: Option<usage::Extra>,
    /// Plan limits from an extension the person installed.
    reported_limits: Option<usage::Reported>,
    /// Free tokens below which pi compacts, `None` when auto-compaction is off.
    compaction_reserve: Option<u64>,
    _reserve_task: Task<()>,
    usage_open: bool,
    usage_closed_at: Option<Instant>,
    /// `/session` asked for the stats; show them as a notice too.
    stats_notice: bool,
    /// Re-renders the open popover every second for the cache countdown.
    _usage_tick: Task<()>,
    picker_closed_at: Option<Instant>,
    running: bool,
    /// Native `pi-rs` capabilities and runtime state from `get_state`.
    capabilities: Capabilities,
    permission_mode: Option<String>,
    permission_rules: crate::pi_config::permissions::PermissionRuleSet,
    #[allow(dead_code)]
    permission_rule_count: usize,
    session_modes: crate::pi_config::modes::AgentModes,
    workspace_preset_name: Option<String>,
    pending_permissions: Vec<permissions::PermissionRequest>,
    permission_picker_open: bool,
    permission_picker_closed_at: Option<Instant>,
    permission_details_open: bool,
    permission_reject_reason_open: bool,
    permission_reject_input: Entity<TextInput>,
    trust_state: crate::trust::TrustState,
    trust_session_override: Option<bool>,
    trust_banner_dismissed: bool,
    is_suspending: bool,
    is_suspended: bool,
    suspend_summary: Option<String>,
    can_continue_stopped: bool,
    steering_queue: Vec<String>,
    follow_up_queue: Vec<String>,
    queue_scroll: ScrollHandle,
    plan_ready: bool,
    turn_modified_files: Vec<String>,
    post_turn_files: Vec<String>,
    post_turn_anchor: usize,
    dismissed_post_turn_anchor: Option<usize>,
    pending_recovery: Option<tray::PendingRecovery>,
    extension_widgets: BTreeMap<String, Vec<String>>,
    secondary_tray_expanded: bool,
    git_context: context_strip::GitContextInfo,
    _git_context_task: Task<()>,
    project_picker_open: bool,
    branch_picker_open: bool,
    prefers_worktree_on_first_send: bool,
    promoting_worktree: bool,
    pending_first_send: Option<(String, String, Vec<Picture>)>,
    extra_launch_args: Vec<String>,
    /// Sent one by one, each when pi is done with the one before.
    queue: Vec<QueuedMessage>,
    last_queued: u64,
    /// The last run was stopped or failed: the queue waits for the next one
    /// the person starts.
    queue_held: bool,
    running_bash: Option<RunningBash>,
    /// Set when a manual `!command` completes so the hub refreshes diff/files.
    bash_settled: bool,
    rows: Vec<Row>,
    display_items: Vec<folding::DisplayItem>,
    fold_overrides: HashMap<usize, bool>,
    list_state: ListState,
    active_assistant: Option<usize>,
    tool_rows: HashMap<String, usize>,
    next_request_id: u64,
    composer: Entity<TextInput>,
    focus_handle: FocusHandle,
    _events_task: Task<()>,
    _composer_subscription: Subscription,
    plugins: Entity<PluginRegistry>,
    _plugins_subscription: Subscription,
    /// What each linked session file turned out to be (see `session_links`).
    link_states: HashMap<PathBuf, LinkState>,
    /// Links can open once their project is added to the sidebar.
    _projects_subscription: Subscription,
    _details_subscription: Subscription,
    /// Fonts and the theme change row heights and colors: re-measure.
    _appearance_subscriptions: [Subscription; 3],
    /// Parsed answer per assistant row, keyed by a hash of its text.
    markdown_cache: HashMap<usize, (u64, markdown::Document)>,
    selection: Entity<TextSelection>,
    _selection_subscriptions: [Subscription; 2],
    _attach_task: Task<()>,
    /// Files were picked: the cursor goes back to the message field.
    focus_composer: bool,
    animation: AnimationTicker,
    /// The extension dialog pi is waiting on.
    dialog: Option<dialog::PendingDialog>,
    /// Move focus to the new dialog on the next render.
    focus_dialog: bool,
    /// Free text typed for a select; answers the input it leads to.
    queued_dialog_answer: Option<String>,
    /// Keyboard focus of the plugin view the user clicked into.
    view_focus: FocusHandle,
    /// The call whose view has the keyboard, and the modifiers it last saw.
    focused_view: Option<(SharedString, gpui::Modifiers)>,
    _frames_subscription: Subscription,
    /// Fields of plugin prompts open in this chat's tool calls.
    prompt_fields: Vec<plugin_prompt::PromptField>,
    /// Move focus to the newest prompt on the next render.
    focus_prompt: bool,
    /// Find in the session (⌘F), while its bar is open.
    find: Option<find::FindBar>,
}

impl EventEmitter<ChatEvent> for ChatView {}

impl ChatView {
    /// Starts pi right away: a new session, or `session_file` resumed with its history.
    pub fn new(
        workspace: PathBuf,
        session_file: Option<PathBuf>,
        installation: Installation,
        plugins: Entity<PluginRegistry>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_role(
            workspace,
            session_file,
            installation,
            plugins,
            ChatRole::Main,
            cx,
        )
    }

    /// Starts an isolated Sidecar companion chat for `workspace`.
    pub fn new_sidecar(
        workspace: PathBuf,
        installation: Installation,
        plugins: Entity<PluginRegistry>,
        linked_to_main: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_role(
            workspace,
            None,
            installation,
            plugins,
            ChatRole::Sidecar { linked_to_main },
            cx,
        )
    }

    fn new_with_role(
        workspace: PathBuf,
        session_file: Option<PathBuf>,
        installation: Installation,
        plugins: Entity<PluginRegistry>,
        role: ChatRole,
        cx: &mut Context<Self>,
    ) -> Self {
        let handle = remote::next_handle();
        let draft_owner = match &session_file {
            Some(file) => drafts::Owner::Session(file.clone()),
            None => drafts::Owner::new_session(&workspace, &handle, cx),
        };
        let composer = cx.new(|cx| {
            let mut input = TextInput::new(composer_placeholder(), cx)
                .with_attachments()
                .with_mentions();
            if let Some(draft) = drafts::get(&draft_owner, cx) {
                input.set_draft(draft, cx);
            }
            input
        });
        // The send button's state depends on the composer text.
        let composer_subscription = cx.observe(&composer, |this, composer, cx| {
            this.slash_highlight = 0;
            this.mention_highlight = 0;
            this.github_ref_highlight = 0;
            if this.slash_matches(cx).is_empty() {
                if this.mention_token(cx).is_some() {
                    this.ensure_mention_index(cx);
                } else if this.github_ref_token(cx).is_some() {
                    this.ensure_github_refs(cx);
                }
            }
            if this.history_index.is_some()
                && this.history_recalled.as_ref() != Some(&composer.read(cx).text())
            {
                this.history_index = None;
                this.history_recalled = None;
            }
            this.save_draft(cx);
            this.sync_composer_vertical_passthrough(cx);
            cx.notify();
        });
        // Plugin buttons in the composer reflect plugin state (e.g. recording),
        // and plugin prompts open and close in tool calls.
        let plugins_subscription = cx.observe(&plugins, |this, _, cx| {
            this.sync_plugin_prompts(cx);
            cx.notify();
        });
        // Plugin views repaint with every frame.
        let frames = plugins.read(cx).frames().clone();
        let frames_subscription = cx.observe(&frames, |_, _, cx| cx.notify());
        // The global default wins again: forget per-item choices. Heights change.
        let details_subscription = cx.observe_global::<DetailsExpanded>(|this, cx| {
            for row in &mut this.rows {
                match row {
                    Row::Assistant {
                        thought_overrides, ..
                    } => thought_overrides.clear(),
                    Row::Tool { expanded, .. } => *expanded = None,
                    _ => {}
                }
            }
            this.fold_overrides.clear();
            this.reset_display_list();
            cx.notify();
        });
        let appearance_subscriptions = [
            cx.observe_global::<crate::settings::Settings>(|this, cx| {
                this.reset_display_list();
                if let Some(viewer) = &this.log_viewer {
                    viewer.remeasure();
                }
                cx.notify();
            }),
            cx.observe_global::<crate::ui::Theme>(|this, cx| {
                this.reset_display_list();
                cx.notify();
            }),
            // Another language: the texts that were made once are made again.
            cx.observe_global::<crate::i18n::UserLanguages>(|this, cx| {
                let placeholder = this.placeholder_now();
                this.composer
                    .update(cx, |composer, cx| composer.set_placeholder(placeholder, cx));
                let builtin = slash::builtin();
                for command in &mut this.slash_commands {
                    let fresh = builtin.iter().find(|fresh| {
                        matches!(command.source, slash::Source::App) && fresh.name == command.name
                    });
                    if let Some(fresh) = fresh {
                        command.description = fresh.description.clone();
                        command.arguments = fresh.arguments.clone();
                    }
                }
                this.reset_display_list();
                cx.notify();
            }),
        ];
        let focus_handle = cx.focus_handle();
        // Relative file links in answers point into the project.
        let link_base = workspace.clone();
        let selection =
            cx.new(|_| TextSelection::new(focus_handle.clone()).with_link_base(link_base));
        let selection_subscriptions = [
            cx.observe(&selection, |_, _, cx| cx.notify()),
            cx.subscribe(&selection, |this, _, event: &SelectionEvent, cx| {
                let SelectionEvent::OpenMention(mention) = event;
                if let Some(target) = FileTarget::from_mention(mention) {
                    this.open_file_target(target, cx);
                }
            }),
        ];
        let prefers_worktree_on_first_send = !remote_path::is_remote(&workspace)
            && crate::settings::Settings::get(cx).default_workspace_mode
                == crate::settings::WorkspaceMode::Worktree;
        let mut this = Self {
            role,
            handle,
            plugin_calls: HashMap::new(),
            workspace,
            draft_owner,
            session_file,
            session_name: None,
            installation,
            connection: Connection::Failed(String::new()),
            loading_history: false,
            offline: None,
            continues_after_gap: false,
            catching_up: false,
            held: Vec::new(),
            preparing: false,
            _prepare_task: Task::ready(()),
            forking: None,
            jumping: None,
            forked: false,
            slash_commands: slash::builtin(),
            slash_highlight: 0,
            slash_dismissed: None,
            slash_scroll: ScrollHandle::new(),
            mention_state: mention::IndexState::Unloaded,
            mention_highlight: 0,
            mention_dismissed: None,
            mention_scroll: ScrollHandle::new(),
            _mention_task: Task::ready(()),
            composer_contexts: Vec::new(),
            next_context_id: 0,
            inspecting_context_id: None,
            github_ref_state: github_ref::GitHubRefState::Unloaded,
            github_ref_highlight: 0,
            github_ref_dismissed: None,
            _github_ref_task: Task::ready(()),
            hovered_budget_category: None,
            permission_trust_expanded: false,
            model_provider_filter: None,
            inline_edit: None,
            pending_inline_resend: None,
            expanded_user_rows: HashSet::new(),
            expanded_user_contexts: HashSet::new(),
            branch_siblings: Vec::new(),
            turn_checkpoints: HashMap::new(),
            checkpoint_restore: None,
            checkpoint_dialog_handle: gpuicn::dialog::DialogHandle::new(false),
            turn_file_summaries: HashMap::new(),
            turn_usage_summaries: HashMap::new(),
            expanded_turn_file_footers: HashSet::new(),
            expanded_codemode_lists: HashSet::new(),
            expanded_codemode_calls: HashSet::new(),
            expanded_codemode_scripts: HashSet::new(),
            expanded_codemode_outputs: HashSet::new(),
            hovered_minimap_turn: None,
            transcript_pane_width: std::rc::Rc::new(std::cell::Cell::new(0.)),
            lightbox_image: None,
            lightbox_handle: gpuicn::dialog::DialogHandle::new(false),
            lightbox_state: None,
            pending_annotations: Vec::new(),
            next_annotation_id: 0,
            annotations_tray_expanded: false,
            quick_annotation: None,
            annotation_dialog_handle: gpuicn::dialog::DialogHandle::new(false),
            focus_quick_annotation: false,
            history_index: None,
            history_recalled: None,
            compacting: false,
            tree: None,
            log_viewer: None,
            log_finished: None,
            navigating: None,
            request_started: None,
            answer_clock: None,
            last_speed: None,
            usage_stats: None,
            usage_extra: None,
            reported_limits: None,
            compaction_reserve: None,
            _reserve_task: Task::ready(()),
            usage_open: false,
            usage_closed_at: None,
            stats_notice: false,
            _usage_tick: Task::ready(()),
            pending_prompt: false,
            needs_list_reset: false,
            history_loaded: false,
            reveal: None,
            reveal_within: None,
            model: None,
            thinking_level: None,
            thinking_levels: Vec::new(),
            available_models: None,
            model_picker: None,
            switching_model: false,
            picker_closed_at: None,
            running: false,
            capabilities: Capabilities::default(),
            permission_mode: None,
            permission_rules: crate::pi_config::permissions::PermissionRuleSet::default(),
            permission_rule_count: 0,
            session_modes: crate::pi_config::modes::AgentModes::default(),
            workspace_preset_name: None,
            pending_permissions: Vec::new(),
            permission_picker_open: false,
            permission_picker_closed_at: None,
            permission_details_open: false,
            permission_reject_reason_open: false,
            permission_reject_input: cx
                .new(|cx| TextInput::new(t!("perm-reason-placeholder"), cx)),
            trust_state: crate::trust::TrustState::NotRequired,
            trust_session_override: None,
            trust_banner_dismissed: false,
            is_suspending: false,
            is_suspended: false,
            suspend_summary: None,
            can_continue_stopped: false,
            steering_queue: Vec::new(),
            follow_up_queue: Vec::new(),
            queue_scroll: ScrollHandle::new(),
            plan_ready: false,
            turn_modified_files: Vec::new(),
            post_turn_files: Vec::new(),
            post_turn_anchor: 0,
            dismissed_post_turn_anchor: None,
            pending_recovery: None,
            extension_widgets: BTreeMap::new(),
            secondary_tray_expanded: false,
            git_context: context_strip::GitContextInfo::default(),
            _git_context_task: Task::ready(()),
            project_picker_open: false,
            branch_picker_open: false,
            prefers_worktree_on_first_send,
            promoting_worktree: false,
            pending_first_send: None,
            extra_launch_args: Vec::new(),
            queue: Vec::new(),
            last_queued: 0,
            queue_held: false,
            running_bash: None,
            bash_settled: false,
            rows: Vec::new(),
            display_items: Vec::new(),
            fold_overrides: HashMap::new(),
            list_state: ListState::new(0, ListAlignment::Bottom, px(LIST_OVERDRAW)),
            active_assistant: None,
            tool_rows: HashMap::new(),
            next_request_id: 0,
            composer,
            focus_handle,
            _events_task: Task::ready(()),
            _composer_subscription: composer_subscription,
            plugins,
            _plugins_subscription: plugins_subscription,
            link_states: HashMap::new(),
            _projects_subscription: cx.observe_global::<KnownProjects>(|_, cx| cx.notify()),
            _details_subscription: details_subscription,
            _appearance_subscriptions: appearance_subscriptions,
            markdown_cache: HashMap::new(),
            selection,
            _selection_subscriptions: selection_subscriptions,
            _attach_task: Task::ready(()),
            focus_composer: false,
            animation: AnimationTicker::default(),
            dialog: None,
            focus_dialog: false,
            queued_dialog_answer: None,
            view_focus: cx.focus_handle(),
            focused_view: None,
            _frames_subscription: frames_subscription,
            prompt_fields: Vec::new(),
            focus_prompt: false,
            find: None,
        };
        this.refresh_trust_state();
        this.refresh_git_context(cx);
        this.start_process(cx);
        this
    }

    pub fn composer_focus_handle(&self, cx: &App) -> FocusHandle {
        self.composer.read(cx).focus_handle(cx)
    }

    /// Concise snapshot of the main thread's latest turn for Linked Sidecar context.
    pub fn main_summary_for_sidecar(&self) -> Option<String> {
        let mut last_user: Option<String> = None;
        let mut last_assistant: Option<String> = None;
        for row in self.rows.iter().rev() {
            match row {
                Row::Assistant { text, .. }
                    if last_assistant.is_none() && !text.trim().is_empty() =>
                {
                    last_assistant = Some(truncate_chars(text.trim(), 700));
                }
                Row::User { text, .. } if last_user.is_none() => {
                    let parsed = context_chips::parse_contexts(text);
                    let typed = sessions::typed_text(&parsed.user_text);
                    let trimmed = typed.trim();
                    if !trimmed.is_empty() {
                        last_user = Some(truncate_chars(trimmed, 400));
                    }
                }
                _ => {}
            }
            if last_user.is_some() && last_assistant.is_some() {
                break;
            }
        }
        let mut parts = Vec::new();
        if let Some(u) = last_user {
            parts.push(format!("User: {u}"));
        }
        if let Some(a) = last_assistant {
            parts.push(format!("Assistant: {a}"));
        }
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }

    /// Latest non-empty assistant reply in this thread (used by Sidecar's
    /// `Send conclusion to Main` button).
    pub fn latest_assistant_reply(&self) -> Option<String> {
        self.rows.iter().rev().find_map(|row| match row {
            Row::Assistant { text, .. } if !text.trim().is_empty() => {
                Some(text.trim().to_string())
            }
            _ => None,
        })
    }

    /// Updates Sidecar's `Linked ⇄ Standalone` state and refreshes or clears
    /// its automatic `SidecarLinked` context chip.
    pub fn set_sidecar_linked(
        &mut self,
        linked_to_main: bool,
        summary: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.role = ChatRole::Sidecar { linked_to_main };
        self.composer_contexts
            .retain(|c| c.kind != context_chips::PromptContextKind::SidecarLinked);
        if linked_to_main
            && let Some(summary) = summary.filter(|s| !s.trim().is_empty())
        {
            self.next_context_id += 1;
            let id = self.next_context_id;
            self.composer_contexts.insert(
                0,
                context_chips::PromptContext::new(
                    id,
                    context_chips::PromptContextKind::SidecarLinked,
                    None,
                    summary,
                ),
            );
        }
        cx.notify();
    }

    /// Appends a conclusion sent back from Sidecar as a carried context chip.
    pub fn attach_sidecar_conclusion(&mut self, conclusion: String, cx: &mut Context<Self>) {
        self.append_composer_context(
            context_chips::PromptContextKind::SidecarConclusion,
            Some(t!("panel-sidecar")),
            conclusion,
            cx,
        );
    }

    fn render_sidecar_header(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ChatRole::Sidecar { linked_to_main } = self.role else {
            return None;
        };
        let colors = cx.theme().colors.clone();
        let conclusion = self.latest_assistant_reply();
        Some(
            h_flex()
                .flex_none()
                .w_full()
                .h(ui_px(32., cx))
                .px(px(10.))
                .gap(px(6.))
                .border_b_1()
                .border_color(colors.border_variant)
                .bg(colors.panel_background)
                .child(
                    h_flex()
                        .p(px(2.))
                        .gap(px(2.))
                        .rounded(px(6.))
                        .bg(colors.element_background)
                        .child(
                            Button::new("sidecar-mode-linked", t!("sidecar-linked"))
                                .size(ButtonSize::Compact)
                                .toggle_state(linked_to_main)
                                .tooltip(Tooltip::text(t!("sidecar-linked-tooltip")))
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.emit(ChatEvent::ToggleSidecarLink(true));
                                })),
                        )
                        .child(
                            Button::new("sidecar-mode-standalone", t!("sidecar-standalone"))
                                .size(ButtonSize::Compact)
                                .toggle_state(!linked_to_main)
                                .tooltip(Tooltip::text(t!("sidecar-standalone-tooltip")))
                                .on_click(cx.listener(|_, _, _, cx| {
                                    cx.emit(ChatEvent::ToggleSidecarLink(false));
                                })),
                        ),
                )
                .child(div().flex_1())
                .child(
                    Button::new("sidecar-send-conclusion", t!("sidecar-send-conclusion"))
                        .icon(IconName::ArrowUp)
                        .size(ButtonSize::Compact)
                        .style(ButtonStyle::Tinted(TintColor::Accent))
                        .disabled(conclusion.is_none())
                        .tooltip(Tooltip::text(t!("sidecar-send-conclusion-tooltip")))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            if let Some(text) = conclusion.clone() {
                                cx.emit(ChatEvent::SendConclusionToMain(text));
                            }
                        })),
                )
                .child(
                    IconButton::new("sidecar-new", IconName::Plus)
                        .size(ButtonSize::Compact)
                        .icon_size(IconSize::XSmall)
                        .tooltip(Tooltip::text(t!("sidecar-new-thread")))
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(ChatEvent::NewSession);
                        })),
                )
                .into_any_element(),
        )
    }

    /// Text a plugin sends to the composer of the active chat.
    pub fn apply_plugin_edit(&mut self, event: &PluginEvent, cx: &mut Context<Self>) {
        match event {
            PluginEvent::ComposerInsert {
                text,
                replace_last,
                space_before,
            } => self.composer.update(cx, |composer, cx| {
                composer.insert_text(text, *replace_last, *space_before, cx)
            }),
            PluginEvent::ComposerSetText(text) => {
                let text = text.clone();
                self.composer
                    .update(cx, |composer, cx| composer.set_text(text, cx));
            }
            PluginEvent::Notify { .. } | PluginEvent::Request(_) => {}
        }
    }

    fn run_plugin_command(&mut self, command: &str, cx: &mut Context<Self>) {
        let context = CommandContext {
            workspace: Some(self.workspace.clone()),
            session: self.session_file.clone(),
        };
        self.plugins.update(cx, |registry, cx| {
            registry.run_command(command, context, cx)
        });
    }

    /// Renames the session through pi (`set_session_name`).
    pub fn rename(&mut self, name: &str) {
        self.send_all([json!({ "type": "set_session_name", "name": name })]);
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    /// Opens a file named in the chat in a file tab, or shows a folder in the
    /// system's file manager. The disk is read off the UI thread.
    fn open_file_target(&self, target: FileTarget, cx: &mut Context<Self>) {
        let workspace = self.workspace.clone();
        let find = cx.background_spawn(async move {
            let found = target.find(&workspace);
            if let FoundTarget::Folder(path) = &found {
                crate::platform::reveal_in_file_manager(path);
            }
            found
        });
        cx.spawn(async move |this, cx| {
            let event = match find.await {
                FoundTarget::File { path, line } => ChatEvent::OpenFile { path, line },
                FoundTarget::Missing(path) => ChatEvent::FileMissing(path),
                FoundTarget::Folder(_) => return,
            };
            this.update(cx, |_, cx| cx.emit(event)).ok();
        })
        .detach();
    }

    /// Scrolls to the newest message containing `line` (from session
    /// search), now or once the history has loaded. A line on another branch
    /// of the tree is not in the transcript; then nothing moves.
    pub fn reveal_line(&mut self, line: String, cx: &mut Context<Self>) {
        self.reveal = Some(line);
        if self.history_loaded || self.session_file.is_none() {
            self.apply_reveal();
        }
        cx.notify();
    }

    /// Starts reading the header of every linked session file not seen yet.
    fn inspect_new_links(&mut self, cx: &mut Context<Self>) {
        let new: Vec<PathBuf> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Tool { links, .. } => Some(links),
                _ => None,
            })
            .flatten()
            .map(|link| link.file.clone())
            .filter(|file| !self.link_states.contains_key(file))
            .collect();
        for file in new {
            self.link_states.insert(file.clone(), LinkState::Checking);
            let inspect = cx.background_spawn({
                let file = file.clone();
                async move { session_links::inspect(&file) }
            });
            cx.spawn(async move |this, cx| {
                let state = inspect.await;
                this.update(cx, |this, cx| {
                    this.link_states.insert(file, state);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// The session links of a tool row: a button per link, or the reason it
    /// can't open.
    fn render_session_links(
        &self,
        index: usize,
        links: &[LinkSpec],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if links.is_empty() {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let projects = cx.try_global::<KnownProjects>();
        let items = links.iter().enumerate().map(|(position, link)| {
            let state = self
                .link_states
                .get(&link.file)
                .cloned()
                .unwrap_or(LinkState::Checking);
            let shown = sessions::display_path(&link.file);
            // (label, sidebar project, short reason, tooltip)
            let (title, target, reason, tooltip_text) = match state {
                LinkState::Checking => (
                    link.label.clone().unwrap_or(shown.clone()),
                    None,
                    None,
                    t!("chat-link-checking", session = shown),
                ),
                LinkState::Unavailable { short, long } => (
                    link.label.clone().unwrap_or(shown.clone()),
                    None,
                    Some(short),
                    long,
                ),
                LinkState::Session { workspace, title } => {
                    let label = link.label.as_ref().map_or(title.clone(), |label| {
                        if title.is_empty() {
                            label.clone()
                        } else {
                            format!("{label}: {title}")
                        }
                    });
                    match projects.and_then(|projects| projects.find(&workspace)) {
                        Some(project) => (
                            label,
                            Some(project.clone()),
                            None,
                            t!("chat-link-open", session = shown),
                        ),
                        None => {
                            let name = workspace
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_else(|| sessions::display_path(&workspace));
                            (
                                label,
                                None,
                                Some(t!("chat-link-project-missing", project = name)),
                                t!(
                                    "chat-link-add-project",
                                    folder = sessions::display_path(&workspace)
                                ),
                            )
                        }
                    }
                }
            };
            let is_current = self.session_file.as_deref() == Some(link.file.as_path());
            let openable = target.is_some() && !is_current;
            let tooltip_text = if is_current {
                t!("chat-link-current")
            } else {
                tooltip_text
            };
            let file = link.file.clone();
            h_flex()
                .gap(px(8.))
                .min_w(px(0.))
                .child(
                    h_flex()
                        .id(ElementId::Name(
                            format!("session-link:{index}:{position}").into(),
                        ))
                        .flex_none()
                        .max_w(px(360.))
                        .gap(px(5.))
                        .h(ui_px(22., cx))
                        .px(px(7.))
                        .rounded(px(5.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .when(openable, |this| {
                            this.cursor_pointer()
                                .bg(colors.element_background)
                                .hover(|style| style.bg(colors.element_hover))
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    if let Some(workspace) = target.clone() {
                                        cx.emit(ChatEvent::OpenSession {
                                            workspace,
                                            file: file.clone(),
                                        });
                                    }
                                }))
                        })
                        .when(!openable, |this| this.opacity(0.6))
                        .tooltip(Tooltip::text(tooltip_text))
                        .child(Icon::new(IconName::Message).size(IconSize::XSmall).color(
                            if openable {
                                Color::Accent
                            } else {
                                Color::Muted
                            },
                        ))
                        .child(
                            Label::new(title)
                                .size(LabelSize::XSmall)
                                .color(if openable {
                                    Color::Default
                                } else {
                                    Color::Muted
                                })
                                .truncate(),
                        ),
                )
                .when_some(reason, |this, reason| {
                    this.child(
                        div().flex_1().min_w(px(0.)).child(
                            Label::new(reason)
                                .size(LabelSize::XSmall)
                                .color(Color::Placeholder)
                                .truncate(),
                        ),
                    )
                })
        });
        Some(
            v_flex()
                .gap(px(4.))
                .px(px(8.))
                .py(px(6.))
                .border_t_1()
                .border_color(colors.border_variant)
                .children(items)
                .into_any_element(),
        )
    }

    fn apply_reveal(&mut self) {
        let Some(line) = self.reveal.take() else {
            return;
        };
        let found = self.rows.iter().enumerate().rev().find_map(|(index, row)| {
            let text: &str = match row {
                Row::User { text, .. } => text,
                Row::Assistant { text, .. } => text,
                _ => return None,
            };
            let at = text.find(line.as_str())?;
            Some((index, at as f32 / text.len().max(1) as f32))
        });
        if let Some((row_ix, share)) = found {
            self.ensure_row_unfolded(row_ix);
            let item_ix = self.display_index_for_row(row_ix).unwrap_or(row_ix);
            self.list_state.scroll_to(gpui::ListOffset {
                item_ix,
                offset_in_item: px(0.),
            });
            self.reveal_within = (share > 0.05).then_some((item_ix, share));
        }
    }

    pub fn session_file(&self) -> Option<&Path> {
        self.session_file.as_deref()
    }

    /// True from the moment a prompt or manual command is sent, so the sidebar reacts immediately.
    pub fn is_running(&self) -> bool {
        self.running || self.pending_prompt || self.running_bash.is_some()
    }

    pub fn title(&self) -> String {
        if let Some(name) = &self.session_name {
            return name.clone();
        }
        self.rows
            .iter()
            .find_map(|row| match row {
                Row::User { text, .. } => Some(sessions::one_line(
                    &attachments::display_text(&sessions::typed_text(text)),
                    80,
                )),
                _ => None,
            })
            .unwrap_or_else(|| t!("chat-new-session"))
    }

    /// Starts a fresh pi for the same session, so it picks up updated pi,
    /// extensions, skills and settings. The transcript is read again from
    /// the session file; the composer keeps its text.
    pub fn restart(&mut self, installation: Installation, cx: &mut Context<Self>) {
        // Stop reading the old pi first: its exit must not show as a failure.
        self._events_task = Task::ready(());
        self.connection = Connection::Failed(String::new());
        self.installation = installation;
        if self.is_unsent_session() {
            // The project may run on another setup now.
            drafts::remove(&self.draft_owner, cx);
            self.draft_owner = drafts::Owner::new_session(&self.workspace, &self.handle, cx);
            self.save_draft(cx);
        }
        self.fail_plugin_calls(cx);
        // Restores the composer if a question was using it; the rows go anyway.
        self.close_dialog(dialog::DialogState::Closed, &mut Vec::new(), cx);
        self.queued_dialog_answer = None;
        self.focused_view = None;
        self.queue_held = true;
        self.running = false;
        self.pending_permissions.clear();
        self.permission_picker_open = false;
        self.permission_details_open = false;
        self.permission_reject_reason_open = false;
        self.is_suspending = false;
        self.is_suspended = false;
        self.suspend_summary = None;
        self.can_continue_stopped = false;
        self.steering_queue.clear();
        self.follow_up_queue.clear();
        self.plan_ready = false;
        self.turn_modified_files.clear();
        self.post_turn_files.clear();
        self.post_turn_anchor = 0;
        self.dismissed_post_turn_anchor = None;
        self.pending_recovery = None;
        self.extension_widgets.clear();
        self.secondary_tray_expanded = false;
        self.project_picker_open = false;
        self.branch_picker_open = false;
        self.inspecting_context_id = None;
        self.github_ref_highlight = 0;
        self.github_ref_dismissed = None;
        self.hovered_budget_category = None;
        self.permission_trust_expanded = false;
        self.model_provider_filter = None;
        self.inline_edit = None;
        self.pending_inline_resend = None;
        self.expanded_user_rows.clear();
        self.expanded_user_contexts.clear();
        self.branch_siblings.clear();
        self.checkpoint_restore = None;
        self.turn_file_summaries.clear();
        self.turn_usage_summaries.clear();
        self.expanded_turn_file_footers.clear();
        self.expanded_codemode_lists.clear();
        self.expanded_codemode_calls.clear();
        self.expanded_codemode_scripts.clear();
        self.expanded_codemode_outputs.clear();
        self.hovered_minimap_turn = None;
        self.lightbox_image = None;
        self.lightbox_state = None;
        self.quick_annotation = None;
        self.focus_quick_annotation = false;
        self.pending_prompt = false;
        self.running_bash = None;
        self.bash_settled = false;
        self.switching_model = false;
        self.forking = None;
        self.jumping = None;
        self.forked = false;
        self.compacting = false;
        self.navigating = None;
        self.request_started = None;
        self.answer_clock = None;
        self.last_speed = None;
        self.tree = None;
        self.log_viewer = None;
        self.model_picker = None;
        self.history_index = None;
        self.history_recalled = None;
        self.rows.clear();
        self.fold_overrides.clear();
        self.tool_rows.clear();
        self.active_assistant = None;
        self.markdown_cache.clear();
        self.selection
            .update(cx, |selection, cx| selection.clear(cx));
        self.reset_display_list();
        self.refresh_trust_state();
        self.start_process(cx);
        self.reset_display_list();
    }

    fn start_process(&mut self, cx: &mut Context<Self>) {
        // Replacing the task drops the previous pump before a new process starts.
        self._events_task = Task::ready(());
        self.running = false;
        let extensions = self.plugins.read(cx).pi_extensions().to_vec();
        let mut launch_args = self.extra_launch_args.clone();
        if self.role != ChatRole::Main && !launch_args.iter().any(|arg| arg == "--no-session") {
            // Sidecar companion threads stay in memory and never pollute the
            // workspace's Sessions sidebar or session history on disk.
            launch_args.push("--no-session".to_string());
        }
        let spawned = pi::spawn_pi(
            &self.installation,
            &self.workspace,
            self.session_file.as_deref(),
            &extensions,
            &launch_args,
        );
        match spawned {
            Ok((process, receiver)) => {
                eprintln!(
                    "pi-code: started pi in {} ({})",
                    self.workspace.display(),
                    self.session_file.as_deref().map_or_else(
                        || "new session".to_string(),
                        |file| file.display().to_string()
                    )
                );
                self.connection = Connection::Ready(process);
                self._events_task =
                    cx.spawn(async move |this, cx| pump_events(this, receiver, cx).await);
                let mut commands = vec![
                    json!({ "type": "get_state" }),
                    json!({ "type": "get_commands" }),
                ];
                self.offline = None;
                self.held.clear();
                self.preparing = false;
                self.catching_up = false;
                if self.rows.is_empty() && self.session_file.is_some() {
                    self.loading_history = true;
                    self.catching_up = remote_path::is_remote(&self.workspace);
                    commands.push(json!({ "type": "get_messages" }));
                }
                for command in commands {
                    if let Err(error) = self.send(command) {
                        self.push_notice(Tone::Error, error);
                    }
                }
            }
            Err(error) => {
                let message = t!(
                    "chat-could-not-start",
                    program = self.installation.executable.display(),
                    error = error
                );
                eprintln!("pi-gpui: {message}");
                self.connection = Connection::Failed(message);
            }
        }
        cx.emit(ChatEvent::Changed);
        cx.notify();
    }

    /// When pi compacts by itself; read from its settings files.
    fn read_compaction_reserve(&mut self, cx: &mut Context<Self>) {
        let Some(model) = &self.model else {
            return;
        };
        let (provider, id) = (model.provider.clone(), model.id.clone());
        let workspace = self.workspace.clone();
        let launch = self.installation.launch.clone();
        let read = cx.background_spawn(async move {
            usage::compaction_reserve(&workspace, &launch, &provider, &id)
        });
        self._reserve_task = cx.spawn(async move |this, cx| {
            let reserve = read.await;
            this.update(cx, |this, cx| {
                if this.compaction_reserve != reserve {
                    this.compaction_reserve = reserve;
                    cx.notify();
                }
            })
            .ok();
        });
    }

    /// Sends a command with a fresh request id and returns the id.
    fn send(&mut self, mut command: Value) -> Result<String, String> {
        let Connection::Ready(process) = &self.connection else {
            return Err(t!("chat-pi-is-not-connected"));
        };
        self.next_request_id += 1;
        let id = format!("ui-{}", self.next_request_id);
        if let Some(object) = command.as_object_mut() {
            object.insert("id".into(), json!(id));
        }
        RpcPayloadLog::record_global(RpcDirection::Out, &self.handle, &command);
        process.send(command).map(|()| id)
    }

    pub fn workspace_path(&self) -> &Path {
        &self.workspace
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.connection, Connection::Ready(_))
    }

    pub fn permission_mode(&self) -> permissions::PermissionMode {
        self.current_permission_mode()
    }

    pub fn permission_rules(&self) -> &crate::pi_config::permissions::PermissionRuleSet {
        &self.permission_rules
    }

    pub fn supports_permissions(&self) -> bool {
        self.capabilities.permissions || self.permission_mode.is_some()
    }

    pub fn apply_permission_mode(
        &mut self,
        mode: permissions::PermissionMode,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let wire = mode.as_wire();
        let prev_mode = self.permission_mode.clone();
        let prev_plan_ready = self.plan_ready;
        self.permission_mode = Some(wire.to_string());
        if mode != permissions::PermissionMode::Plan {
            self.plan_ready = false;
        }
        let result = self
            .send(json!({
                "type": "set_permission_mode",
                "mode": wire,
            }))
            .map(drop);
        if result.is_err() {
            self.permission_mode = prev_mode;
            self.plan_ready = prev_plan_ready;
        }
        cx.notify();
        result
    }

    pub fn refresh_permission_rules(&mut self, cx: &mut Context<Self>) {
        let _ = self.send(json!({ "type": "get_permission_rules" }));
        cx.notify();
    }

    pub fn apply_permission_rule(
        &mut self,
        add: bool,
        bucket: crate::pi_config::permissions::PermissionRuleBucket,
        rule: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let cmd_type = if add {
            "add_permission_rule"
        } else {
            "remove_permission_rule"
        };
        let result = self
            .send(json!({
                "type": cmd_type,
                "bucket": bucket.key(),
                "rule": rule,
                "persist": true,
            }))
            .map(drop);
        if result.is_ok() {
            let target = match bucket {
                crate::pi_config::permissions::PermissionRuleBucket::Deny => {
                    &mut self.permission_rules.deny
                }
                crate::pi_config::permissions::PermissionRuleBucket::Ask => {
                    &mut self.permission_rules.ask
                }
                crate::pi_config::permissions::PermissionRuleBucket::Allow => {
                    &mut self.permission_rules.allow
                }
            };
            if add {
                if !target.iter().any(|existing| existing == rule) {
                    target.push(rule.to_string());
                }
            } else {
                target.retain(|existing| existing != rule);
            }
            self.permission_rule_count = self.permission_rules.deny.len()
                + self.permission_rules.ask.len()
                + self.permission_rules.allow.len();
        }
        cx.notify();
        result
    }

    pub fn session_modes(&self) -> &crate::pi_config::modes::AgentModes {
        &self.session_modes
    }

    pub fn apply_session_mode(
        &mut self,
        modes: &crate::pi_config::modes::AgentModes,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let prev = self.session_modes.clone();
        self.session_modes = modes.clone();
        let outcome = (|| -> Result<(), String> {
            self.send(json!({
                "type": "set_steering_mode",
                "mode": modes.steering_mode.as_wire(),
            }))?;
            self.send(json!({
                "type": "set_follow_up_mode",
                "mode": modes.follow_up_mode.as_wire(),
            }))?;
            self.send(json!({
                "type": "set_auto_compaction",
                "enabled": modes.compaction_enabled,
            }))?;
            self.send(json!({
                "type": "set_auto_retry",
                "enabled": modes.retry_enabled,
            }))?;
            Ok(())
        })();
        if outcome.is_err() {
            self.session_modes = prev;
        }
        cx.notify();
        outcome
    }

    pub fn available_models_snapshot(&self) -> Vec<(String, String, String)> {
        self.available_models
            .iter()
            .flatten()
            .map(|m| (m.provider.to_string(), m.id.to_string(), m.name.to_string()))
            .collect()
    }

    pub fn workspace_preset_name(&self) -> Option<&str> {
        self.workspace_preset_name.as_deref()
    }

    fn submit(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            let text = self.composer.read(cx).submit_text();
            if self.submit_to_dialog(&text, cx) {
                return;
            }
        }
        if let Some(&index) = self.slash_matches(cx).get(self.slash_highlight) {
            self.accept_slash(index, true, window, cx);
            return;
        }
        if let Some(&index) = self.mention_matches(cx).get(self.mention_highlight) {
            self.accept_mention(index, cx);
            return;
        }
        if let Some(&index) = self.github_ref_matches(cx).get(self.github_ref_highlight) {
            self.accept_github_ref(index, cx);
            return;
        }
        if crate::settings::Settings::get(cx).send_key == crate::settings::SendKey::ModReturn {
            self.composer
                .update(cx, |composer, cx| composer.insert_text("\n", false, false, cx));
            return;
        }
        self.submit_composer(window, cx);
    }

    fn submit_mod(&mut self, _: &SubmitMod, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            let text = self.composer.read(cx).submit_text();
            if self.submit_to_dialog(&text, cx) {
                return;
            }
        }
        self.submit_composer(window, cx);
    }

    pub(super) fn submit_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Chips for pasted files and images become their paths here.
        let text = self.composer.read(cx).submit_text();
        let message = text.trim();
        if (message.is_empty() && self.composer_contexts.is_empty())
            || !matches!(self.connection, Connection::Ready(_))
        {
            return;
        }
        if self.compacting || self.navigating.is_some() {
            return;
        }
        if !message.is_empty()
            && self.composer_contexts.is_empty()
            && let Some((name, arguments)) = slash::parse(message)
        {
            let (name, arguments) = (name.to_string(), arguments.to_string());
            if self.run_builtin(&name, &arguments, window, cx) {
                self.composer.update(cx, |composer, cx| composer.clear(cx));
                cx.notify();
                return;
            }
        }
        if let Some(shell) = parse_shell_command(message) {
            if self.run_shell_command(shell.command, shell.exclude_from_context, cx) {
                self.history_index = None;
                self.history_recalled = None;
                self.composer.update(cx, |composer, cx| composer.clear(cx));
            }
            cx.notify();
            return;
        }
        let text = text.clone();
        let files = self.composer.read(cx).draft().attachments;
        self.deliver(text, files, Origin::Composer, cx);
    }

    pub(super) fn choose_attachments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t!("composer-attach-prompt").into()),
        });
        let composer = self.composer.clone();
        let focus = composer.read(cx).focus_handle(cx);
        window.spawn(cx, async move |cx| {
            if let Ok(Ok(Some(selected))) = paths.await
                && !selected.is_empty()
            {
                let _ = cx.update(|window, cx| {
                    composer.update(cx, |composer, cx| composer.attach_paths(&selected, cx));
                    window.focus(&focus, cx);
                });
            }
        })
        .detach();
    }

    /// ⌥↩: the message waits until pi is done. Enter still steers the run.
    fn queue_message(&mut self, _: &QueueMessage, window: &mut Window, cx: &mut Context<Self>) {
        let composer = self.composer.read(cx);
        if composer.is_ime_composing_or_just_committed() {
            return;
        }
        let text = composer.submit_text();
        let message = text.trim();
        // Nothing to wait for: a new line, as before.
        if !self.running || self.dialog.is_some() || message.is_empty() {
            cx.propagate();
            return;
        }
        // The app and the shell do these right away, pi does not see them.
        let builtin = slash::parse(message).is_some_and(|(name, _)| {
            slash::builtin()
                .iter()
                .any(|command| command.name.as_ref() == name)
        });
        if builtin || parse_shell_command(message).is_some() {
            self.submit(&Submit, window, cx);
            return;
        }
        let draft = composer.draft();
        self.last_queued += 1;
        self.queue.push(QueuedMessage {
            id: self.last_queued,
            draft,
            text,
        });
        self.history_index = None;
        self.history_recalled = None;
        self.composer.update(cx, |composer, cx| composer.clear(cx));
        self.save_draft(cx);
        cx.notify();
    }

    /// Sends a prompt generated by another panel (or queues it if pi is busy).
    pub fn send_or_queue_text(&mut self, text: String, cx: &mut Context<Self>) {
        if text.trim().is_empty() {
            return;
        }
        self.last_queued += 1;
        let id = self.last_queued;
        self.queue.push(QueuedMessage {
            id,
            draft: drafts::Draft {
                text: text.clone().into(),
                attachments: Vec::new(),
            },
            text,
        });
        self.queue_held = false;
        self.save_draft(cx);
        self.send_queued(cx);
        cx.notify();
    }

    /// Sends the next message of the queue once pi has nothing else to do.
    fn send_queued(&mut self, cx: &mut Context<Self>) {
        let ready = matches!(self.connection, Connection::Ready(_))
            && self.offline.is_none()
            && !self.is_running()
            && !self.queue_held
            && !self.loading_history
            && !self.compacting
            && !self.preparing
            && self.navigating.is_none()
            && self.jumping.is_none()
            && self.forking.is_none();
        if ready && let Some(next) = self.queue.first() {
            self.send_from_queue(next.id, false, cx);
        }
    }

    fn send_from_queue(&mut self, id: u64, steer: bool, cx: &mut Context<Self>) {
        let ready = matches!(self.connection, Connection::Ready(_)) && !self.compacting;
        if let Some(message) = self.queue.iter().find(|message| message.id == id)
            && ready
        {
            let (text, files) = (message.text.clone(), message.draft.attachments.clone());
            self.deliver(text, files, Origin::Queue { id, steer }, cx);
        }
    }

    /// Puts a waiting message back into the message field, before what is
    /// there.
    fn edit_queued(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(position) = self.queue.iter().position(|message| message.id == id) else {
            return;
        };
        let message = self.queue.remove(position);
        self.composer.update(cx, |composer, cx| {
            let draft = message.draft.followed_by(composer.draft());
            composer.set_draft(draft, cx)
        });
        let fh = self.composer_focus_handle(cx);
        window.focus(&fh, cx);
        self.save_draft(cx);
        cx.notify();
    }

    fn remove_queued(&mut self, id: u64, cx: &mut Context<Self>) {
        self.queue.retain(|message| message.id != id);
        self.save_draft(cx);
        cx.notify();
    }

    /// Sends a message with its files. For a pi on another machine it first
    /// copies the files there and reads the skills from there.
    fn deliver(
        &mut self,
        text: String,
        files: Vec<attachments::Attachment>,
        origin: Origin,
        cx: &mut Context<Self>,
    ) {
        let message = text.trim();
        let Some(host) = remote_path::host(&self.workspace).map(str::to_string) else {
            // Skills named in the message come with their instructions; the
            // row holds the message as pi will keep it.
            let (sent, kept) = slash::with_skills(message, &self.slash_commands);
            let (sent, kept) = if origin == Origin::Composer {
                (
                    context_chips::serialize_contexts(&self.composer_contexts, &sent),
                    context_chips::serialize_contexts(&self.composer_contexts, &kept),
                )
            } else {
                (sent, kept)
            };
            let images = attachments::image_paths_in(message)
                .into_iter()
                .map(Picture::File)
                .collect();
            if origin == Origin::Composer
                && self.rows.is_empty()
                && self.prefers_worktree_on_first_send
                && !self.git_context.is_worktree
            {
                self.promote_to_worktree_and_send(sent, kept, images, cx);
                return;
            }
            self.send_message(sent, kept, images, origin, cx);
            return;
        };
        if self.preparing {
            return;
        }
        let files: Vec<PathBuf> = files.into_iter().map(|file| file.path).collect();
        let images: Vec<Picture> = files
            .iter()
            .filter(|path| attachments::is_image(path))
            .cloned()
            .map(Picture::File)
            .collect();
        let commands = self.slash_commands.clone();
        self.preparing = true;
        let prepare = cx.background_spawn({
            let mut message = message.to_string();
            async move {
                for file in files {
                    let there = attachments::upload(&host, &file)?;
                    message = message.replace(&file.display().to_string(), &there);
                }
                Ok::<_, String>(slash::with_skills(&message, &commands))
            }
        });
        self._prepare_task = cx.spawn(async move |this, cx| {
            let prepared = prepare.await;
            this.update(cx, |this, cx| {
                this.preparing = false;
                let still_wanted = match origin {
                    // Edited meanwhile: the person decides again.
                    Origin::Composer => this.composer.read(cx).submit_text() == text,
                    // Taken out of the queue, or pi has other work by now.
                    Origin::Queue { id, steer } => {
                        this.queue.iter().any(|message| message.id == id)
                            && (steer || !this.is_running())
                    }
                };
                match prepared {
                    Ok(_) if !still_wanted => {}
                    Ok((sent, kept)) => {
                        let (sent, kept) = if origin == Origin::Composer {
                            (
                                context_chips::serialize_contexts(&this.composer_contexts, &sent),
                                context_chips::serialize_contexts(&this.composer_contexts, &kept),
                            )
                        } else {
                            (sent, kept)
                        };
                        this.send_message(sent, kept, images, origin, cx);
                    }
                    Err(error) => {
                        this.queue_held |= origin != Origin::Composer;
                        let previous_len = this.rows.len();
                        this.push_notice(Tone::Error, error);
                        this.sync_list(previous_len, Vec::new());
                    }
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn send_message(
        &mut self,
        sent: String,
        kept: String,
        images: Vec<Picture>,
        origin: Origin,
        cx: &mut Context<Self>,
    ) {
        let steering = self.running;
        let mut command = json!({ "type": "prompt", "message": sent });
        let rpc_images: Vec<Value> = images.iter().filter_map(Picture::to_rpc_image).collect();
        if !rpc_images.is_empty() {
            command["images"] = json!(rpc_images);
        }
        if steering {
            command["streamingBehavior"] = json!("steer");
        }

        let previous_len = self.rows.len();
        match self.send(command) {
            Ok(_) => {
                self.capture_turn_checkpoint(previous_len, cx);
                self.rows.push(Row::User {
                    at: Some(now_ms()),
                    text: SharedString::from(kept),
                    steering,
                    images,
                });
                self.pending_prompt = true;
                match origin {
                    Origin::Composer => {
                        self.history_index = None;
                        self.history_recalled = None;
                        self.composer_contexts.clear();
                        self.inspecting_context_id = None;
                        self.composer.update(cx, |composer, cx| composer.clear(cx));
                    }
                    Origin::Queue { id, .. } => {
                        self.queue.retain(|message| message.id != id);
                        self.save_draft(cx);
                    }
                }
                // Sending is an explicit "show me the latest": re-enter follow mode.
                self.reset_display_list();
                cx.emit(ChatEvent::Changed);
            }
            Err(error) => {
                self.queue_held |= origin != Origin::Composer;
                self.push_notice(Tone::Error, error);
                self.sync_list(previous_len, Vec::new());
            }
        }
        cx.notify();
    }

    fn run_shell_command(
        &mut self,
        command: &str,
        exclude_from_context: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let previous_len = self.rows.len();
        if self.running_bash.is_some() {
            self.push_notice(Tone::Info, t!("chat-bash-already-running"));
            self.sync_list(previous_len, Vec::new());
            return false;
        }
        let mut rpc = json!({ "type": "bash", "command": command });
        if exclude_from_context {
            rpc["excludeFromContext"] = json!(true);
        }
        match self.send(rpc) {
            Ok(id) => {
                let row_index = self.rows.len();
                self.rows.push(Row::Tool {
                    name: "bash (manual)".to_string(),
                    detail: tool_detail(&json!({ "command": command })),
                    call: ToolCall::new("bash", &json!({ "command": command })),
                    file: None,
                    status: ToolStatus::Running,
                    output: String::new(),
                    images: Vec::new(),
                    diff_stats: None,
                    codemode_details: None,
                    assistant_speed: None,
                    expanded: Some(true),
                    view: None,
                    log: Box::new(ToolLog {
                        started: Some(Instant::now()),
                        ..ToolLog::default()
                    }),
                    links: Vec::new(),
                });
                self.running_bash = Some(RunningBash {
                    id,
                    row: row_index,
                    output: String::new(),
                });
                self.reset_display_list();
                cx.emit(ChatEvent::Changed);
                true
            }
            Err(error) => {
                self.push_notice(Tone::Error, error);
                self.sync_list(previous_len, Vec::new());
                false
            }
        }
    }

    fn cancel_run(&mut self, _: &CancelRun, window: &mut Window, cx: &mut Context<Self>) {
        if self.composer.read(cx).is_ime_composing_or_just_committed() {
            return;
        }
        if self.quick_annotation.take().is_some() || self.annotation_dialog_handle.is_open() {
            self.annotation_dialog_handle.close(window, cx);
            window.focus(&self.composer_focus_handle(cx), cx);
            cx.notify();
            return;
        }
        if self.lightbox_image.is_some() || self.lightbox_handle.is_open() {
            self.close_lightbox(window, cx);
            return;
        }
        if self.checkpoint_restore.take().is_some() || self.checkpoint_dialog_handle.is_open() {
            self.checkpoint_dialog_handle.close(window, cx);
            cx.notify();
            return;
        }
        if self.inline_edit.is_some() {
            self.cancel_inline_edit(window, cx);
            return;
        }
        if self
            .selection
            .update(cx, TextSelection::dismiss_markdown_menu)
        {
            return;
        }
        if self.inspecting_context_id.is_some() {
            self.inspecting_context_id = None;
            cx.notify();
            return;
        }
        if self.permission_picker_open {
            self.close_permission_picker(cx);
            return;
        }
        if self.project_picker_open || self.branch_picker_open {
            self.close_context_strip_popovers(cx);
            return;
        }
        // Esc first dismisses the question pi waits on, then stops the run.
        if self.dialog.is_some() {
            self.cancel_dialog(cx);
            return;
        }
        self.request_abort(cx);
    }

    fn request_abort(&mut self, cx: &mut Context<Self>) {
        if !self.running && !self.compacting && self.running_bash.is_none() {
            return;
        }
        let mut commands = Vec::new();
        if self.running || self.compacting {
            commands.push(json!({ "type": "abort" }));
        }
        if self.running_bash.is_some() {
            commands.push(json!({ "type": "abort_bash" }));
        }
        for command in commands {
            if let Err(error) = self.send(command) {
                let previous_len = self.rows.len();
                self.push_notice(Tone::Error, error);
                self.sync_list(previous_len, Vec::new());
                cx.notify();
            }
        }
    }

    fn apply_batch(&mut self, batch: Vec<JsonlMessage>, cx: &mut Context<Self>) {
        let previous_len = self.rows.len();
        let summary_before = (
            self.is_running(),
            self.asks(),
            self.pending_permission_count(),
            self.is_suspended,
            self.title(),
            self.session_file.clone(),
        );
        let usage_before = (
            self.model.clone(),
            self.usage_stats.clone(),
            self.usage_extra.clone(),
            self.reported_limits.clone(),
        );
        let mut changed = Vec::new();
        let mut settled = false;
        self.forward_to_plugins(&batch, cx);
        for message in batch {
            match message {
                JsonlMessage::Record(record) => {
                    settled |= record["type"] == "agent_settled";
                    self.apply_record(&record, &mut changed, cx);
                }
                JsonlMessage::Malformed(line) => self.push_notice(
                    Tone::Warning,
                    t!(
                        "chat-unrecognized-line-from-pi",
                        line = truncate_chars(&line, 300)
                    ),
                ),
                JsonlMessage::Exited {
                    status,
                    stderr_tail,
                } => self.on_process_exited(status, stderr_tail, &mut changed, cx),
                JsonlMessage::Link(LinkChange::Lost(reason)) => self.offline = Some(reason),
                JsonlMessage::Link(LinkChange::Back) => self.offline = None,
                JsonlMessage::Link(LinkChange::Gone) => self.come_back(&mut changed, cx),
                JsonlMessage::Link(LinkChange::Missed) => {
                    self.offline = None;
                    self.reload_transcript(cx);
                    self.held.clear();
                    self.catching_up = true;
                }
            }
        }
        self.inspect_new_links(cx);
        // A streamed link definition can change earlier text even off screen.
        if let Some(key) = self.selection.read(cx).group_key()
            && let Some(&index) = changed.iter().find(|index| key == format!("{index}:md"))
            && let Some(Row::Assistant {
                text, streaming, ..
            }) = self.rows.get(index)
        {
            let document = cached_answer(&mut self.markdown_cache, index, text, *streaming);
            self.selection.update(cx, |selection, cx| {
                selection.validate_document(&document.text, cx)
            });
        }
        if std::mem::take(&mut self.needs_list_reset) {
            self.reset_display_list();
            self.apply_reveal();
        } else {
            self.sync_list(previous_len, changed);
        }
        if summary_before
            != (
                self.is_running(),
                self.asks(),
                self.pending_permission_count(),
                self.is_suspended,
                self.title(),
                self.session_file.clone(),
            )
        {
            cx.emit(ChatEvent::Changed);
        }
        if usage_before
            != (
                self.model.clone(),
                self.usage_stats.clone(),
                self.usage_extra.clone(),
                self.reported_limits.clone(),
            )
        {
            cx.emit(ChatEvent::UsageChanged);
        }
        if settled || std::mem::take(&mut self.forked) || std::mem::take(&mut self.bash_settled) {
            cx.emit(ChatEvent::Settled);
        }
        self.send_queued(cx);
        cx.notify();
    }

    /// Rebuilds the folded display projection and resets the list to the bottom.
    fn reset_display_list(&mut self) {
        self.turn_file_summaries = row_footer::compute_turn_modified_files(&self.rows, self.running);
        self.turn_usage_summaries =
            row_footer::compute_turn_usage_summaries(&self.rows, self.running);
        self.display_items = folding::project(&self.rows, self.running);
        self.list_state.reset(self.display_items.len());
    }

    /// Tells the list which display items need re-measuring after `rows` changed.
    /// Never resets scroll position during streaming or group folding.
    fn sync_list(&mut self, _previous_len: usize, changed: Vec<usize>) {
        self.turn_file_summaries = row_footer::compute_turn_modified_files(&self.rows, self.running);
        self.turn_usage_summaries =
            row_footer::compute_turn_usage_summaries(&self.rows, self.running);
        let next = folding::project(&self.rows, self.running);
        let old_len = self.display_items.len();
        let next_len = next.len();

        let same_shape = old_len == next_len
            && self
                .display_items
                .iter()
                .zip(next.iter())
                .all(|(old, new)| old == new);

        if same_shape {
            self.display_items = next;
            let mut disp_changed: Vec<usize> = changed
                .into_iter()
                .filter_map(|row| self.display_index_for_row(row))
                .collect();
            disp_changed.sort_unstable();
            disp_changed.dedup();
            for index in disp_changed {
                self.list_state.splice(index..index + 1, 1);
            }
            return;
        }

        let prefix = self
            .display_items
            .iter()
            .zip(next.iter())
            .take_while(|(old, new)| old == new)
            .count();

        self.display_items = next;
        // Re-measure any changed row inside the unchanged prefix.
        let mut prefix_changed: Vec<usize> = changed
            .into_iter()
            .filter_map(|row| self.display_index_for_row(row))
            .filter(|&disp| disp < prefix)
            .collect();
        prefix_changed.sort_unstable();
        prefix_changed.dedup();
        for index in prefix_changed {
            self.list_state.splice(index..index + 1, 1);
        }
        if prefix < old_len || prefix < next_len {
            self.list_state.splice(prefix..old_len, next_len - prefix);
        }
    }

    fn display_index_for_row(&self, row: usize) -> Option<usize> {
        self.display_items
            .iter()
            .position(|item| item.contains_row(row))
    }

    fn splice_row(&mut self, row: usize) {
        for (index, item) in self.display_items.iter().enumerate() {
            if item.references_row(row) {
                self.list_state.splice(index..index + 1, 1);
            }
        }
    }

    fn ensure_row_unfolded(&mut self, row: usize) {
        let Some((disp_ix, anchor)) = self
            .display_items
            .iter()
            .enumerate()
            .find_map(|(i, item)| {
                item.references_row(row)
                    .then(|| item.group_anchor())
                    .flatten()
                    .map(|anchor| (i, anchor))
            })
        else {
            return;
        };
        if self.fold_overrides.insert(anchor, true) != Some(true) {
            self.list_state.splice(disp_ix..disp_ix + 1, 1);
        }
    }

    fn toggle_group(&mut self, anchor: usize, open: bool, cx: &mut Context<Self>) {
        self.fold_overrides.insert(anchor, !open);
        if let Some(disp_ix) = self
            .display_items
            .iter()
            .position(|item| item.group_anchor() == Some(anchor))
        {
            self.list_state.splice(disp_ix..disp_ix + 1, 1);
        }
        cx.notify();
    }

    /// What happened while the history of a pi that was already working was
    /// on its way. Messages that are in the history came with it.
    fn apply_held(&mut self, history: &[Value], cx: &mut Context<Self>) {
        if self.running {
            // The calls of the last answer that have no result yet.
            let last = history
                .iter()
                .rev()
                .find(|message| message["role"] == "assistant");
            let calls = last.and_then(|message| message["content"].as_array());
            let results: Vec<&Value> = history
                .iter()
                .rev()
                .take_while(|message| message["role"] != "assistant")
                .map(|message| &message["toolCallId"])
                .collect();
            for call in calls.into_iter().flatten() {
                let row = call["id"]
                    .as_str()
                    .filter(|_| !results.contains(&&call["id"]))
                    .and_then(|id| self.tool_rows.get(id));
                if let Some(Row::Tool { status, .. }) = row.and_then(|row| self.rows.get_mut(*row))
                {
                    *status = ToolStatus::Running;
                }
            }
        }
        let mut held = std::mem::take(&mut self.held);
        let known = |message: &Value| {
            let same = |other: &Value| {
                other["role"] == message["role"] && other["timestamp"] == message["timestamp"]
            };
            message["timestamp"].is_i64() && history.iter().rev().take(50).any(same)
        };
        let finished = held
            .iter()
            .rposition(|record| record["type"] == "message_end" && known(&record["message"]));
        if let Some(finished) = finished {
            // Tool calls of the same time update their rows; twice is fine.
            let mut index = 0;
            held.retain(|record| {
                let is_message = record["type"]
                    .as_str()
                    .is_some_and(|kind| kind.starts_with("message_"));
                index += 1;
                !(is_message && index <= finished + 1)
            });
        }
        let mut changed = Vec::new();
        for record in held {
            self.apply_record(&record, &mut changed, cx);
        }
        // The answer in progress began before anyone here looked at a clock.
        self.request_started = None;
        self.answer_clock = None;
    }

    fn apply_record(&mut self, record: &Value, changed: &mut Vec<usize>, cx: &mut Context<Self>) {
        if crate::settings::Settings::get(cx).record_rpc_payloads {
            RpcPayloadLog::set_recording(true);
            RpcPayloadLog::record_global(RpcDirection::In, &self.handle, record);
        }
        let record_type = record["type"].as_str().unwrap_or_default();
        if self.catching_up
            && (record_type.starts_with("message_") || record_type.starts_with("tool_execution_"))
        {
            self.held.push(record.clone());
            return;
        }
        match record_type {
            "response" => self.apply_response(record, changed, cx),
            "agent_start" => {
                self.running = true;
                self.request_started = Some(Instant::now());
                self.pending_prompt = false;
                self.is_suspending = false;
                self.is_suspended = false;
                self.suspend_summary = None;
                self.can_continue_stopped = false;
                self.plan_ready = false;
                self.turn_modified_files.clear();
                self.post_turn_files.clear();
                self.pending_recovery = None;
            }
            "agent_settled" => {
                self.running = false;
                self.request_started = None;
                self.is_suspending = false;
                self.pending_prompt = false;
                let failed = self.rows.iter().rev().find_map(|row| match row {
                    Row::Assistant { error, .. } => Some(error.is_some()),
                    _ => None,
                });
                self.queue_held = record["aborted"].as_bool() == Some(true) || failed == Some(true);
                self.close_dialog(dialog::DialogState::Closed, changed, cx);
                self.queued_dialog_answer = None;
                self.finish_streaming(changed);
                self.request_stats();
                let _ = self.send(json!({ "type": "get_entries" }));
                if !self.turn_modified_files.is_empty() {
                    self.post_turn_files = std::mem::take(&mut self.turn_modified_files);
                    self.post_turn_anchor = self.post_turn_anchor.saturating_add(1);
                }
                if self.current_permission_mode() == permissions::PermissionMode::Plan
                    && self.rows.iter().rev().any(|row| {
                        matches!(row, Row::Assistant { text, .. } if !text.trim().is_empty())
                    })
                {
                    self.plan_ready = true;
                }
                let aborted = record["aborted"].as_bool() == Some(true);
                if aborted {
                    self.push_notice(Tone::Warning, t!("chat-run-stopped"));
                } else {
                    let main_window_active = crate::app_bridge::AppBridge::is_main_window_active(cx);
                    let is_active_chat =
                        crate::app_bridge::AppBridge::is_active_chat(cx.entity_id(), cx);
                    if should_send_desktop_notification(
                        crate::settings::Settings::get(cx).notifications_enabled,
                        self.role == ChatRole::Main,
                        main_window_active,
                        is_active_chat,
                    ) {
                        crate::platform::send_desktop_notification(
                            &self.project_display_name(),
                            &t!("notif-turn-complete"),
                        );
                    }
                }
                if aborted || self.is_suspended {
                    self.send_all([json!({ "type": "get_state" })]);
                }
            }
            "turn_start" => {
                self.request_started = Some(Instant::now());
            }
            "message_start" if record["message"]["role"] == "assistant" => {
                self.finish_streaming(changed);
                self.rows.push(Row::Assistant {
                    at: record["message"]["timestamp"].as_i64().or(Some(now_ms())),
                    text: String::new(),
                    thinking: Vec::new(),
                    streaming: true,
                    error: None,
                    thought_overrides: BTreeMap::new(),
                    speed: None,
                    phase: None,
                    has_sibling_tool_call: false,
                    stop_reason: None,
                    split_prelude: false,
                });
                self.active_assistant = Some(self.rows.len() - 1);
                let now = Instant::now();
                let started = resolve_answer_clock_start(self.request_started.take(), now);
                self.answer_clock = Some((started, None));
            }
            "message_update" => {
                self.apply_message_update(&record["assistantMessageEvent"], changed)
            }
            "message_end" if record["message"]["role"] == "assistant" => {
                self.apply_assistant_end(&record["message"], changed);
            }
            "message_end" => {
                self.request_started = Some(Instant::now());
            }
            // Its row came with the history.
            "tool_execution_start"
                if record["toolCallId"]
                    .as_str()
                    .is_some_and(|call_id| self.tool_rows.contains_key(call_id)) => {}
            "tool_execution_start" => {
                let name = record["toolName"].as_str().unwrap_or("tool").to_string();
                let detail = tool_detail_for(&name, &record["args"]);
                self.rows.push(Row::Tool {
                    file: FileTarget::from_tool(&name, &record["args"]),
                    call: ToolCall::new(&name, &record["args"]),
                    name,
                    detail,
                    status: ToolStatus::Running,
                    output: String::new(),
                    images: Vec::new(),
                    expanded: None,
                    view: None,
                    log: Box::new(ToolLog {
                        started: Some(Instant::now()),
                        ..ToolLog::default()
                    }),
                    links: session_links::collect(
                        self.plugins.read(cx).session_link_rules(),
                        record["toolName"].as_str().unwrap_or_default(),
                        &record["args"],
                        &Value::Null,
                        &self.workspace,
                    ),
                    diff_stats: None,
                    codemode_details: None,
                    assistant_speed: None,
                });
                if let Some(call_id) = record["toolCallId"].as_str() {
                    self.tool_rows
                        .insert(call_id.to_string(), self.rows.len() - 1);
                    self.open_plugin_view(record, call_id, cx);
                    let context = CommandContext {
                        workspace: Some(self.workspace.clone()),
                        session: self.session_file.clone(),
                    };
                    let tool = record["toolName"].as_str().unwrap_or_default();
                    self.plugins.update(cx, |registry, cx| {
                        registry.tool_started(tool, call_id, &record["args"], &context, cx)
                    });
                }
            }
            "bash_execution_update" => {
                if let Some(bash) = &mut self.running_bash
                    && record["id"].as_str() == Some(bash.id.as_str())
                    && let Some(Row::Tool { output, log, .. }) = self.rows.get_mut(bash.row)
                {
                    bash.append(record["delta"].as_str().unwrap_or_default());
                    *output = tail_lines(&bash.output);
                    log.text = Arc::from(bash.output.as_str());
                    changed.push(bash.row);
                }
            }
            "tool_execution_update" | "tool_execution_end" => {
                let finished = record_type == "tool_execution_end";
                let result = if finished {
                    &record["result"]
                } else {
                    &record["partialResult"]
                };
                let index = record["toolCallId"]
                    .as_str()
                    .and_then(|call_id| self.tool_rows.get(call_id).copied());
                let rules = self.plugins.read(cx).session_link_rules().to_vec();
                if let Some(index) = index
                    && let Some(Row::Tool {
                        name,
                        file,
                        status,
                        output,
                        images,
                        log,
                        links,
                        diff_stats,
                        codemode_details,
                        ..
                    }) = self.rows.get_mut(index)
                {
                    for link in session_links::collect(
                        &rules,
                        name,
                        &record["args"],
                        &result["details"],
                        &self.workspace,
                    ) {
                        if !links.contains(&link) {
                            links.push(link);
                        }
                    }
                    if let Some(file) = file {
                        file.set_changed_line(&result["details"]);
                    }
                    let text = tool_result_text(name, result);
                    if let Some(stats) = codemode::extract_diff_stats(name, &text, &result["details"])
                        .or_else(|| codemode::extract_diff_stats(name, &text, &record["args"]))
                    {
                        *diff_stats = Some(stats);
                    }
                    if codemode::is_codemode(name)
                        && let Some(cm) = codemode::parse_codemode_details(result)
                    {
                        for nested in &cm.nested_calls {
                            if let Some(path) = nested.path.as_deref()
                                && nested.diff_stats.is_some()
                                && !self.turn_modified_files.iter().any(|p| p == path)
                            {
                                self.turn_modified_files.push(path.to_string());
                            }
                        }
                        *codemode_details = Some(Box::new(cm));
                    }
                    // Live output shows its newest lines; a finished bash
                    // too, since the end (errors, exit code) matters most.
                    *output = if !finished || is_shell(name) {
                        tail_lines(&text)
                    } else {
                        preview_lines(&text)
                    };
                    log.text = Arc::from(text);
                    if let Some(file) = result["details"]["fullOutputPath"].as_str() {
                        log.file = Some(remote_path::beside(&self.workspace, file));
                    }
                    if finished {
                        log.duration_ms = record["durationMs"].as_u64().or_else(|| {
                            log.started
                                .map(|started| started.elapsed().as_millis() as u64)
                        });
                        if self
                            .log_viewer
                            .as_ref()
                            .is_some_and(|viewer| viewer.row == index)
                        {
                            self.log_finished = Some(index);
                        }
                    }
                    // Partial results may carry images too (a live preview, frames).
                    let pictures = Picture::from_content(&result["content"]);
                    if finished || !pictures.is_empty() {
                        *images = pictures;
                    }
                    if finished {
                        let is_error = record["isError"].as_bool() == Some(true);
                        *status = if is_error {
                            ToolStatus::Failed
                        } else {
                            ToolStatus::Done
                        };
                        if !is_error
                            && matches!(
                                name.as_str(),
                                "edit" | "write" | "create_file" | "patch" | "multi_edit"
                            )
                            && let Some(path) = record["args"]["path"]
                                .as_str()
                                .or_else(|| record["args"]["file_path"].as_str())
                                .or_else(|| record["args"]["file"].as_str())
                        {
                            let path = path.to_string();
                            if !self.turn_modified_files.contains(&path) {
                                self.turn_modified_files.push(path);
                            }
                        }
                    }
                    changed.push(index);
                }
                if finished && let Some(call_id) = record["toolCallId"].as_str() {
                    self.close_call_prompts(call_id, cx);
                }
            }
            "auto_retry_start" => self.push_notice(
                Tone::Warning,
                t!(
                    "chat-retry",
                    attempt = record["attempt"],
                    attempts = record["maxAttempts"],
                    error = record["errorMessage"]
                        .as_str()
                        .map_or_else(|| t!("chat-provider-error-short"), str::to_string)
                ),
            ),
            "auto_retry_end" if record["success"].as_bool() == Some(false) => self.push_notice(
                Tone::Error,
                record["finalError"]
                    .as_str()
                    .map_or_else(|| t!("chat-retries-did-not-help"), str::to_string),
            ),
            "compaction_start" => {
                self.compacting = true;
                if self.running_summary().is_none() {
                    self.rows.push(Row::Summary {
                        kind: SummaryKind::Compaction,
                        state: SummaryState::Running,
                        summary: String::new(),
                        tokens_before: None,
                        tokens_after: None,
                        expanded: false,
                    });
                }
            }
            "compaction_end" => {
                self.compacting = false;
                self.request_stats();
                let state = if record["result"].is_object() {
                    SummaryState::Done
                } else if record["aborted"].as_bool() == Some(true) {
                    SummaryState::Aborted
                } else {
                    SummaryState::Failed(
                        record["errorMessage"]
                            .as_str()
                            .map_or_else(|| t!("chat-compaction-failed"), str::to_string),
                    )
                };
                if let Some(index) = self.finish_summary(state, &record["result"]) {
                    changed.push(index);
                }
            }
            "extension_error" => self.push_notice(
                Tone::Error,
                t!(
                    "chat-extension-error",
                    extension = record["extensionPath"].as_str().unwrap_or("?"),
                    error = record["error"].as_str().unwrap_or("?")
                ),
            ),
            "extension_ui_request" => self.apply_extension_request(record, changed, cx),
            "permission_request" => {
                if let Some(req) = permissions::PermissionRequest::from_record(record)
                    && !self
                        .pending_permissions
                        .iter()
                        .any(|existing| existing.id == req.id)
                {
                    let main_window_active = crate::app_bridge::AppBridge::is_main_window_active(cx);
                    let is_active_chat =
                        crate::app_bridge::AppBridge::is_active_chat(cx.entity_id(), cx);
                    if should_send_desktop_notification(
                        crate::settings::Settings::get(cx).notifications_enabled,
                        self.role == ChatRole::Main,
                        main_window_active,
                        is_active_chat,
                    ) {
                        crate::platform::send_desktop_notification(
                            &self.project_display_name(),
                            &t!("notif-permission-needed", tool = req.tool_name),
                        );
                    }
                    self.pending_permissions.push(req);
                }
            }
            "permission_mode_changed" => {
                if let Some(mode) = record["mode"]
                    .as_str()
                    .or_else(|| record["permissionMode"].as_str())
                {
                    self.permission_mode = Some(mode.to_string());
                    if permissions::PermissionMode::from_wire(mode)
                        != Some(permissions::PermissionMode::Plan)
                    {
                        self.plan_ready = false;
                    }
                }
            }
            "queue_update" => {
                let extract = |value: &Value| -> Vec<String> {
                    value
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|item| {
                            item.as_str()
                                .or_else(|| item["message"].as_str())
                                .or_else(|| item["text"].as_str())
                                .map(str::to_string)
                        })
                        .collect()
                };
                self.steering_queue = extract(&record["steering"]);
                self.follow_up_queue = extract(&record["followUp"]);
            }
            "suspend_requested" => {
                self.is_suspending = true;
            }
            "session_suspended" => {
                self.is_suspending = false;
                self.is_suspended = true;
                self.running = false;
                self.suspend_summary = record["reason"]["summary"]
                    .as_str()
                    .or_else(|| record["reason"].as_str())
                    .map(str::to_string);
            }
            _ => {}
        }
    }

    fn apply_response(&mut self, record: &Value, changed: &mut Vec<usize>, cx: &mut Context<Self>) {
        if self.finish_plugin_call(record, cx) {
            return;
        }
        let command = record["command"].as_str().unwrap_or("?");
        // Only "started" leads to agent_start; anything else ends the wait here.
        if command == "prompt" && record["data"]["disposition"] != "started" {
            self.pending_prompt = false;
        }
        if command == "set_model" {
            self.switching_model = false;
        }
        let is_navigation = self
            .navigating
            .as_ref()
            .is_some_and(|(id, _)| record["id"].as_str() == Some(id.as_str()));
        let bash_row = (command == "bash")
            .then(|| {
                let matches_id = self
                    .running_bash
                    .as_ref()
                    .is_some_and(|bash| record["id"].as_str().is_none_or(|id| id == bash.id));
                matches_id
                    .then(|| self.running_bash.take().map(|bash| bash.row))
                    .flatten()
            })
            .flatten();
        if record["success"].as_bool() == Some(false) {
            if let Some(index) = bash_row {
                let error = record["error"]
                    .as_str()
                    .map_or_else(|| t!("chat-unknown-error"), str::to_string);
                if let Some(Row::Tool {
                    status,
                    output,
                    log,
                    ..
                }) = self.rows.get_mut(index)
                {
                    *status = ToolStatus::Failed;
                    *output = tail_lines(&error);
                    log.text = Arc::from(error);
                    log.duration_ms = log.started.map(|s| s.elapsed().as_millis() as u64);
                    changed.push(index);
                }
                return;
            }
            if matches!(command, "get_fork_messages" | "fork" | "clone") {
                self.forking = None;
                self.pending_inline_resend = None;
            }
            if command == "get_entries" && self.jumping.take().is_some() {
                self.pending_inline_resend = None;
            }
            if is_navigation {
                self.navigating = None;
                self.pending_inline_resend = None;
            }
            if command == "compact" {
                self.compacting = false;
                let error = record["error"]
                    .as_str()
                    .map_or_else(|| t!("chat-unknown-error"), str::to_string);
                self.finish_summary(SummaryState::Failed(error), &Value::Null);
                return;
            }
            let error = record["error"]
                .as_str()
                .map_or_else(|| t!("chat-unknown-error"), str::to_string);
            self.push_notice(Tone::Error, format!("{command}: {error}"));
            return;
        }
        let data = &record["data"];
        match command {
            "get_state" => {
                self.model = ModelInfo::from_value(&data["model"]);
                self.thinking_level = data["thinkingLevel"].as_str().map(str::to_string);
                self.running = data["isStreaming"].as_bool().unwrap_or(false);
                self.is_suspending = data["isSuspending"].as_bool().unwrap_or(false);
                self.is_suspended = data["isSuspended"].as_bool().unwrap_or(false);
                self.can_continue_stopped = data["canContinueStopped"].as_bool().unwrap_or(false);
                self.pending_recovery = tray::PendingRecovery::from_value(&data["pendingRecovery"]);
                if !self.has_urgent_tray_prompt() {
                    self.secondary_tray_expanded = false;
                }
                if data["capabilities"].is_object() {
                    self.capabilities = Capabilities::from_value(&data["capabilities"]);
                }
                if let Some(mode) = data["permissionMode"].as_str() {
                    self.permission_mode = Some(mode.to_string());
                }
                if let Some(rules) = data["permissionRules"].as_object() {
                    let extract = |key: &str| -> Vec<String> {
                        rules
                            .get(key)
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    };
                    self.permission_rules = crate::pi_config::permissions::PermissionRuleSet {
                        deny: extract("deny"),
                        ask: extract("ask"),
                        allow: extract("allow"),
                    };
                    self.permission_rule_count = self.permission_rules.deny.len()
                        + self.permission_rules.ask.len()
                        + self.permission_rules.allow.len();
                }
                if let Some(mode) = data["steeringMode"]
                    .as_str()
                    .and_then(crate::pi_config::modes::QueueMode::from_wire)
                {
                    self.session_modes.steering_mode = mode;
                }
                if let Some(mode) = data["followUpMode"]
                    .as_str()
                    .and_then(crate::pi_config::modes::QueueMode::from_wire)
                {
                    self.session_modes.follow_up_mode = mode;
                }
                if let Some(enabled) = data["autoCompactionEnabled"].as_bool() {
                    self.session_modes.compaction_enabled = enabled;
                }
                if let Some(enabled) = data["autoRetryEnabled"].as_bool() {
                    self.session_modes.retry_enabled = enabled;
                }
                self.workspace_preset_name = data["workspacePresetName"]
                    .as_str()
                    .or_else(|| data["workspace"]["presetName"].as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                self.session_name = data["sessionName"].as_str().map(str::to_string);
                if let Some(file) = data["sessionFile"].as_str() {
                    let file = remote_path::beside(&self.workspace, file);
                    self.session_file = Some(file.clone());
                    if let drafts::Owner::Session(session) = &mut self.draft_owner {
                        *session = file;
                    }
                }
                self.flush_pending_first_send(cx);
            }
            "get_messages" if self.loading_history => {
                self.loading_history = false;
                let messages = data["messages"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                // Notices that arrived during startup stay after the history.
                let rules = self.plugins.read(cx).session_link_rules().to_vec();
                let (mut rows, tool_rows) = history_rows(messages, &rules, &self.workspace);
                rows.append(&mut self.rows);
                self.rows = rows;
                if std::mem::take(&mut self.continues_after_gap) && was_cut_off(messages) {
                    self.push_notice(Tone::Warning, t!("remote-chat-cut-off"));
                }
                if std::mem::take(&mut self.catching_up) {
                    self.tool_rows = tool_rows;
                    self.apply_held(messages, cx);
                }
                self.needs_list_reset = true;
                self.history_loaded = true;
                self.sync_composer_vertical_passthrough(cx);
                // A fork that has messages keeps its text like any session.
                self.save_draft(cx);
                self.request_stats();
                let _ = self.send(json!({ "type": "get_entries" }));
                if let Some(edited) = self.pending_inline_resend.take() {
                    let (sent, kept) = slash::with_skills(&edited, &self.slash_commands);
                    self.send_message(sent, kept, Vec::new(), Origin::Composer, cx);
                }
            }
            "get_permission_rules" => {
                let source = data.get("rules").unwrap_or(data);
                if let Some(rules) = source.as_object() {
                    let extract = |key: &str| -> Vec<String> {
                        rules
                            .get(key)
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    };
                    self.permission_rules = crate::pi_config::permissions::PermissionRuleSet {
                        deny: extract("deny"),
                        ask: extract("ask"),
                        allow: extract("allow"),
                    };
                    self.permission_rule_count = self.permission_rules.deny.len()
                        + self.permission_rules.ask.len()
                        + self.permission_rules.allow.len();
                }
            }
            "get_available_models" => {
                let mut models: Vec<ModelInfo> = data["models"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(ModelInfo::from_value)
                    .collect();
                // Group by provider, keeping pi's order inside each group.
                models.sort_by(|left, right| left.provider.cmp(&right.provider));
                self.available_models = Some(models);
            }
            "set_model" => {
                if let Some(model) = ModelInfo::from_value(data) {
                    eprintln!("pi-gpui: switched model to {}/{}", model.provider, model.id);
                    self.model = Some(model);
                }
                // The new model may support other thinking levels.
                self.send_all([
                    json!({ "type": "get_available_thinking_levels" }),
                    json!({ "type": "get_state" }),
                    json!({ "type": "get_session_stats" }),
                ]);
            }
            "get_available_thinking_levels" => {
                self.thinking_levels = data["levels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|level| level.as_str())
                    .map(|level| SharedString::from(level.to_string()))
                    .collect();
            }
            "set_thinking_level" => self.send_all([json!({ "type": "get_state" })]),
            "get_fork_messages" => self.continue_fork(data),
            "fork" | "clone" => self.finish_fork(data, cx),
            "prompt" | "navigate_tree" if is_navigation => {
                if let Some((_, text)) = self.navigating.take() {
                    if self.pending_inline_resend.is_none()
                        && let Some(text) = text
                    {
                        let text = sessions::typed_text(&text);
                        self.composer
                            .update(cx, |composer, cx| composer.set_text(text, cx));
                    }
                    self.reload_transcript(cx);
                }
            }
            "get_commands" => {
                self.slash_commands = slash::builtin();
                self.slash_commands
                    .extend(slash::from_pi(data, &self.workspace));
            }
            "get_entries" => {
                self.branch_siblings = tree::compute_user_branch_siblings(data);
                if let Some(jump) = self.jumping.take() {
                    let previous_len = self.rows.len();
                    match tree::jump_target(data, jump.kind, jump.from_end, &jump.text) {
                        Some(line) => self.navigate_to(&line, false),
                        None => {
                            self.pending_inline_resend = None;
                            self.push_notice(Tone::Error, t!("chat-go-back-not-in-tree").to_string());
                        }
                    }
                    self.sync_list(previous_len, Vec::new());
                }
                if let Some(view) = &mut self.tree {
                    let (lines, current) = tree::flatten(data);
                    view.selected = current.unwrap_or(lines.len().saturating_sub(1));
                    view.lines = Some(lines);
                    view.scroll_to_selected = true;
                }
            }
            "compact" => {
                self.compacting = false;
                self.finish_summary(SummaryState::Done, data);
            }
            "set_session_name" => self.send_all([json!({ "type": "get_state" })]),
            "get_session_stats" => {
                self.usage_stats = Some(usage::Stats::from_session_stats(data));
                self.read_compaction_reserve(cx);
                if !std::mem::take(&mut self.stats_notice) {
                    return;
                }
                let context = match (
                    data["contextUsage"]["tokens"].as_u64(),
                    data["contextUsage"]["contextWindow"].as_u64(),
                ) {
                    (Some(tokens), Some(window)) => t!(
                        "chat-info-context",
                        tokens = format_tokens(tokens),
                        window = format_tokens(window),
                        percent = data["contextUsage"]["percent"]
                            .as_f64()
                            .unwrap_or_default()
                            .round()
                    ),
                    _ => t!("chat-info-context-unknown"),
                };
                self.push_notice(
                    Tone::Info,
                    t!(
                        "chat-info",
                        file = data["sessionFile"]
                            .as_str()
                            .map_or_else(|| t!("chat-info-not-saved"), str::to_string),
                        from_you = data["userMessages"],
                        answers = data["assistantMessages"],
                        tool_calls = data["toolCalls"],
                        input = format_tokens(data["tokens"]["input"].as_u64().unwrap_or_default()),
                        output =
                            format_tokens(data["tokens"]["output"].as_u64().unwrap_or_default()),
                        cache_read =
                            format_tokens(data["tokens"]["cacheRead"].as_u64().unwrap_or_default()),
                        cost = format!("{:.2}", data["cost"].as_f64().unwrap_or_default()),
                        context = context
                    ),
                );
            }
            "get_last_assistant_text" => match data["text"].as_str() {
                Some(text) if !text.is_empty() => {
                    crate::platform::write_clipboard(cx, text.to_string());
                    self.push_notice(Tone::Info, t!("chat-copied-the-last-answer"));
                }
                _ => self.push_notice(Tone::Info, t!("chat-nothing-to-copy")),
            },
            "export_html" => {
                if let Some(path) = data["path"].as_str() {
                    self.push_notice(Tone::Info, t!("chat-exported-to", path = path));
                    cx.open_with_system(Path::new(path));
                }
            }
            "bash" => {
                if let Some(index) = bash_row
                    && let Some(Row::Tool {
                        status,
                        output,
                        log,
                        ..
                    }) = self.rows.get_mut(index)
                {
                    let text = data["output"].as_str().unwrap_or_default();
                    let cancelled = data["cancelled"].as_bool() == Some(true);
                    let exit_code = data["exitCode"].as_i64();
                    *status = if !cancelled && exit_code == Some(0) {
                        ToolStatus::Done
                    } else {
                        ToolStatus::Failed
                    };
                    *output = if text.is_empty() && cancelled {
                        t!("chat-bash-cancelled")
                    } else if text.is_empty()
                        && let Some(code) = exit_code.filter(|&code| code != 0)
                    {
                        t!("chat-bash-exit-code", code = code)
                    } else {
                        tail_lines(text)
                    };
                    log.text = Arc::from(text);
                    log.file = data["fullOutputPath"]
                        .as_str()
                        .map(|file| remote_path::beside(&self.workspace, file));
                    log.duration_ms = log.started.map(|s| s.elapsed().as_millis() as u64);
                    if self
                        .log_viewer
                        .as_ref()
                        .is_some_and(|viewer| viewer.row == index)
                    {
                        self.log_finished = Some(index);
                    }
                    changed.push(index);
                } else if !self.loading_history {
                    // The transcript was read again while the command ran:
                    // its row is in the session now.
                    self.reload_transcript(cx);
                }
                self.bash_settled = true;
            }
            _ => {}
        }
    }

    fn send_all(&mut self, commands: impl IntoIterator<Item = Value>) {
        for command in commands {
            if let Err(error) = self.send(command) {
                self.push_notice(Tone::Error, error);
                return;
            }
        }
    }

    /// Refreshes the numbers behind the context ring (silently).
    fn request_stats(&mut self) {
        if matches!(self.connection, Connection::Ready(_)) {
            let _ = self.send(json!({ "type": "get_session_stats" }));
        }
    }

    pub fn usage_snapshot(&self) -> Option<UsageSnapshot> {
        let model = self.model.as_ref()?;
        let stats = self.usage_stats.as_ref();
        let context = stats.and_then(usage::Stats::context_fraction);
        let now = usage::now_ms();
        Some(UsageSnapshot {
            model: model.name.clone(),
            provider: model.provider.clone(),
            is_local: model.is_local,
            subscription: self
                .usage_extra
                .as_ref()
                .is_some_and(|extra| extra.subscription),
            context,
            context_is_short: context.is_some_and(|used| self.context_is_short(used)),
            limits: self
                .plan_limits()
                .iter()
                // A window that has started again: how much is used is unknown.
                .filter(|limit| limit.resets_at.is_none_or(|at| at > now))
                .map(|limit| (limit.short_name(), limit.used_percent))
                .collect(),
            cost: stats.map_or(0., |stats| stats.cost),
        })
    }

    /// The plan limits of the model in use. An extension that asks the
    /// provider knows more than the headers of the last answer.
    fn plan_limits(&self) -> &[usage::PlanLimit] {
        let reported = self
            .reported_limits
            .as_ref()
            .filter(|reported| {
                self.model
                    .as_ref()
                    .is_some_and(|model| model.provider.as_ref() == reported.provider)
            })
            .map(|reported| reported.limits.as_slice())
            .filter(|limits| !limits.is_empty());
        let from_headers = || {
            self.usage_extra
                .as_ref()
                .map_or(&[][..], |extra| &extra.limits)
        };
        reported.unwrap_or_else(from_headers)
    }

    pub fn toggle_usage(&mut self, cx: &mut Context<Self>) {
        if self.usage_open {
            self.close_usage(cx);
            return;
        }
        // The click that closed it via "mouse down outside" must not reopen it.
        if self
            .usage_closed_at
            .is_some_and(|closed| closed.elapsed() < PICKER_REOPEN_GUARD)
        {
            return;
        }
        self.usage_open = true;
        self.request_stats();
        self._usage_tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        cx.notify();
    }

    fn close_usage(&mut self, cx: &mut Context<Self>) {
        if self.usage_open {
            self.usage_open = false;
            self.usage_closed_at = Some(Instant::now());
            self._usage_tick = Task::ready(());
            cx.notify();
        }
    }

    /// Matching commands while a `/name` is being typed in the composer.
    fn slash_matches(&self, cx: &App) -> Vec<usize> {
        self.slash_typed(cx)
            .map(|(_, matches)| matches)
            .unwrap_or_default()
    }

    /// The `/name` being typed at the cursor, as its range in the composer's
    /// text, and the commands it matches: any command at the start of the
    /// message, skills anywhere after.
    fn slash_typed(&self, cx: &App) -> Option<(std::ops::Range<usize>, Vec<usize>)> {
        if self.tree.is_some() || self.model_picker.is_some() || self.history_index.is_some() {
            return None;
        }
        let composer = self.composer.read(cx);
        let text = composer.text();
        if self.slash_dismissed.as_ref() == Some(&text) {
            return None;
        }
        let cursor = composer.cursor()?;
        let (start, query) = slash::typed_token(&text, cursor)?;
        Some((
            start..cursor,
            slash::matching_at(&self.slash_commands, start, query),
        ))
    }

    fn move_slash_highlight(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.slash_matches(cx).len();
        if count == 0 {
            if self.move_mention_highlight(delta, cx) {
                return;
            }
            if self.move_github_ref_highlight(delta, cx) {
                return;
            }
            cx.propagate();
            return;
        }
        self.slash_highlight =
            (self.slash_highlight as isize + delta).rem_euclid(count as isize) as usize;
        self.slash_scroll.scroll_to_item(self.slash_highlight);
        cx.notify();
    }

    fn slash_up(&mut self, _: &SlashUp, _: &mut Window, cx: &mut Context<Self>) {
        self.move_slash_highlight(-1, cx);
    }

    fn slash_down(&mut self, _: &SlashDown, _: &mut Window, cx: &mut Context<Self>) {
        self.move_slash_highlight(1, cx);
    }

    fn slash_complete(&mut self, _: &SlashComplete, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(&index) = self.slash_matches(cx).get(self.slash_highlight) {
            self.accept_slash(index, false, window, cx);
            return;
        }
        if let Some(&index) = self.mention_matches(cx).get(self.mention_highlight) {
            self.accept_mention(index, cx);
            return;
        }
        if let Some(&index) = self.github_ref_matches(cx).get(self.github_ref_highlight) {
            self.accept_github_ref(index, cx);
            return;
        }
        cx.propagate();
    }

    fn slash_dismiss(&mut self, _: &SlashDismiss, _: &mut Window, cx: &mut Context<Self>) {
        if !self.slash_matches(cx).is_empty() {
            self.slash_dismissed = Some(self.composer.read(cx).text());
            self.sync_composer_vertical_passthrough(cx);
            cx.notify();
            return;
        }
        if !self.mention_matches(cx).is_empty() || self.mention_loading_visible(cx) {
            self.mention_dismissed = Some(self.composer.read(cx).text());
            self.sync_composer_vertical_passthrough(cx);
            cx.notify();
            return;
        }
        if !self.github_ref_matches(cx).is_empty() || self.github_ref_loading_visible(cx) {
            self.github_ref_dismissed = Some(self.composer.read(cx).text());
            self.sync_composer_vertical_passthrough(cx);
            cx.notify();
            return;
        }
        cx.propagate();
    }

    /// The `@query` being typed at the cursor, as its range and query string.
    pub(super) fn mention_token(&self, cx: &App) -> Option<(std::ops::Range<usize>, String)> {
        // A recalled message keeps Up and Down for history, like the slash menu.
        if self.tree.is_some() || self.model_picker.is_some() || self.history_index.is_some() {
            return None;
        }
        let composer = self.composer.read(cx);
        let text = composer.text();
        if self.mention_dismissed.as_ref() == Some(&text) {
            return None;
        }
        let cursor = composer.cursor()?;
        if composer.has_committed_mention_ending_at(cursor) {
            return None;
        }
        let (start, query) = mention::typed_token(&text, cursor)?;
        Some((start..cursor, query.to_string()))
    }

    fn mention_matches(&self, cx: &App) -> Vec<usize> {
        let mention::IndexState::Loaded {
            entries, matches, ..
        } = &self.mention_state
        else {
            return Vec::new();
        };
        let Some((_, query)) = self.mention_token(cx) else {
            return Vec::new();
        };
        matches.matching(entries, &query)
    }

    fn mention_loading_visible(&self, cx: &App) -> bool {
        matches!(self.mention_state, mention::IndexState::Loading)
            && self.mention_token(cx).is_some()
    }

    fn ensure_mention_index(&mut self, cx: &mut Context<Self>) {
        match &mut self.mention_state {
            mention::IndexState::Loading => return,
            mention::IndexState::Loaded {
                loaded_at,
                refreshing,
                ..
            } => {
                if *refreshing || loaded_at.elapsed() < mention::INDEX_TTL {
                    return;
                }
                *refreshing = true;
            }
            mention::IndexState::Unloaded => {
                self.mention_state = mention::IndexState::Loading;
            }
        }
        let workspace = self.workspace.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let load = cx.background_spawn({
            let cancel = cancel.clone();
            async move { mention::list_workspace_files(&workspace, &cancel) }
        });
        self._mention_task = cx.spawn(async move |this, cx| {
            let _cancel = mention::CancelOnDrop(cancel);
            let entries = load.await;
            this.update(cx, |this, cx| {
                let was_loading = matches!(this.mention_state, mention::IndexState::Loading);
                this.mention_state = mention::IndexState::Loaded {
                    entries,
                    loaded_at: Instant::now(),
                    refreshing: false,
                    matches: mention::MatchCache::default(),
                };
                if was_loading {
                    this.mention_highlight = 0;
                }
                this.sync_composer_vertical_passthrough(cx);
                cx.notify();
            })
            .ok();
        });
    }

    fn move_mention_highlight(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        let count = self.mention_matches(cx).len();
        if count == 0 {
            return false;
        }
        self.mention_highlight =
            (self.mention_highlight as isize + delta).rem_euclid(count as isize) as usize;
        self.mention_scroll.scroll_to_item(self.mention_highlight);
        cx.notify();
        true
    }

    pub(super) fn accept_mention(&mut self, index: usize, cx: &mut Context<Self>) {
        let mention::IndexState::Loaded { entries, .. } = &self.mention_state else {
            return;
        };
        let Some(entry) = entries.get(index) else {
            return;
        };
        let is_dir = entry.is_dir;
        let token = mention::format_token(entry);
        let text = mention::format_insertion(entry);
        let typed = self.mention_token(cx).map(|(range, _)| range);
        self.composer.update(cx, |composer, cx| {
            if is_dir {
                match typed {
                    Some(range) => composer.replace_range(range, &text, cx),
                    None => composer.insert_text(&text, false, true, cx),
                }
            } else {
                composer.replace_with_mention(typed, &token, cx);
            }
        });
        self.mention_highlight = 0;
        self.mention_scroll.scroll_to_item(0);
        cx.notify();
    }

    /// Keeps the unsent text for the next time this session is opened.
    fn save_draft(&mut self, cx: &mut Context<Self>) {
        // Sidecar threads are ephemeral and never overwrite main-session drafts.
        if self.role != ChatRole::Main {
            return;
        }
        // An answer to a question and an old message brought back with Up are
        // not drafts.
        if self.composer_answers_dialog() || self.history_index.is_some() {
            return;
        }
        // pi writes the file of a new session with its first message.
        if self.is_unsent_session()
            && self.has_prompt_history()
            && let Some(file) = self.session_file.clone()
        {
            drafts::remove(&self.draft_owner, cx);
            self.draft_owner = drafts::Owner::Session(file);
        }
        // Messages that wait are only here, so they are kept like a draft.
        let draft = self
            .queue
            .iter()
            .rev()
            .fold(self.composer.read(cx).draft(), |rest, message| {
                message.draft.clone().followed_by(rest)
            });
        drafts::set(&self.draft_owner, draft, cx);
    }

    fn is_unsent_session(&self) -> bool {
        matches!(self.draft_owner, drafts::Owner::NewSession { .. })
    }

    /// A new session continues the text of one that was open, but had no
    /// message yet, when the app quit.
    pub fn take_over_draft(&mut self, cx: &mut Context<Self>) {
        if let Some(draft) = drafts::take_over(&self.draft_owner, cx) {
            self.composer
                .update(cx, |composer, cx| composer.set_draft(draft, cx));
        }
    }

    /// The user closes this session: without a message in it there is no way
    /// back to it, so its text goes too.
    pub fn discard_unsent_session(&self, cx: &mut Context<Self>) {
        if self.is_unsent_session() {
            drafts::remove(&self.draft_owner, cx);
        }
    }

    /// Whether pi goes on when this tab is closed: it is on another machine
    /// and there is a session to come back to.
    pub fn outlives_its_tab(&self) -> bool {
        remote_path::is_remote(&self.workspace)
            && self.session_file.is_some()
            && (!self.is_unsent_session() || self.has_prompt_history())
            && matches!(self.connection, Connection::Ready(_))
    }

    /// The tab closes; pi goes on. The view must not be used after this.
    pub fn leave_running(&mut self) {
        self._events_task = Task::ready(());
        let closed = Connection::Exited(String::new());
        if let Connection::Ready(process) = std::mem::replace(&mut self.connection, closed) {
            process.go_on();
        }
    }

    /// An extension dialog or a `pi-rs` permission approval waits for the user.
    pub fn asks(&self) -> bool {
        self.dialog.is_some() || !self.pending_permissions.is_empty()
    }

    pub fn pending_permission_count(&self) -> usize {
        self.pending_permissions.len()
    }

    fn has_prompt_history(&self) -> bool {
        self.rows.iter().any(|row| match row {
            Row::User { text, .. } => !sessions::typed_text(text).trim().is_empty(),
            _ => false,
        })
    }

    fn history_passthrough(&self, cx: &App) -> bool {
        if self.tree.is_some() || self.model_picker.is_some() || self.dialog.is_some() {
            return false;
        }
        if self.history_index.is_some() {
            return true;
        }
        self.composer.read(cx).text().is_empty() && self.has_prompt_history()
    }

    /// Up and Down go to the slash or `@` menu while it is open; prompt history only
    /// gets them at the first and last row, so a recalled multi-line message
    /// can still be walked line by line.
    fn sync_composer_vertical_passthrough(&mut self, cx: &mut Context<Self>) {
        let menu_open = !self.slash_matches(cx).is_empty()
            || !self.mention_matches(cx).is_empty()
            || !self.github_ref_matches(cx).is_empty();
        let history = !menu_open && self.history_passthrough(cx);
        self.composer.update(cx, |composer, _| {
            composer.set_vertical_passthrough(menu_open);
            composer.set_edge_passthrough(history);
        });
    }

    fn history_up(&mut self, _: &HistoryUp, _: &mut Window, cx: &mut Context<Self>) {
        self.step_prompt_history(-1, cx);
    }

    fn history_down(&mut self, _: &HistoryDown, _: &mut Window, cx: &mut Context<Self>) {
        self.step_prompt_history(1, cx);
    }

    fn step_prompt_history(&mut self, delta: isize, cx: &mut Context<Self>) {
        if !self.slash_matches(cx).is_empty()
            || !self.mention_matches(cx).is_empty()
            || !self.github_ref_matches(cx).is_empty()
            || self.tree.is_some()
            || self.model_picker.is_some()
            || self.dialog.is_some()
        {
            cx.propagate();
            return;
        }
        let entries = collect_prompt_history(&self.rows);
        let next = step_history_index(self.history_index, entries.len(), delta);
        if next == self.history_index {
            return;
        }
        self.history_index = next;
        match next {
            Some(index) => {
                let normalized: SharedString = entries[index].replace("\r\n", "\n").into();
                self.history_recalled = Some(normalized.clone());
                // Like pi's terminal: the cursor lands where the next press
                // in the same direction leaves the message.
                self.composer.update(cx, |composer, cx| {
                    composer.set_text(normalized, cx);
                    if delta < 0 {
                        composer.move_cursor_to_start(cx);
                    }
                });
            }
            None => {
                self.history_recalled = None;
                self.composer.update(cx, |composer, cx| composer.clear(cx));
            }
        }
        self.sync_composer_vertical_passthrough(cx);
        cx.notify();
    }

    /// Enter on a menu entry runs app commands whose arguments are optional;
    /// Tab, and every other command, completes the name so arguments can follow.
    fn accept_slash(
        &mut self,
        index: usize,
        run: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(command) = self.slash_commands.get(index).cloned() else {
            return;
        };
        let runs_now = run
            && command.source == slash::Source::App
            && command.arguments.is_none_or(|arguments| arguments.optional);
        if runs_now {
            self.composer.update(cx, |composer, cx| composer.clear(cx));
            self.run_builtin(&command.name, "", window, cx);
        } else {
            // Only the name being typed is replaced: the rest of the message
            // stays, wherever in it the name is.
            let text = format!("/{} ", command.name);
            let typed = self.slash_typed(cx).map(|(range, _)| range);
            self.composer.update(cx, |composer, cx| match typed {
                Some(range) => composer.replace_range(range, &text, cx),
                None => composer.set_text(text, cx),
            });
        }
        cx.notify();
    }

    /// Runs one of the app's commands. `false` when `name` is not one of
    /// them: the text then goes to pi, which knows its own commands.
    fn run_builtin(
        &mut self,
        name: &str,
        arguments: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let previous_len = self.rows.len();
        match name {
            "compact" => self.start_compaction(arguments),
            "tree" | "fork" => self.open_tree(window, cx),
            "clone" => {
                if self.can_fork() {
                    self.forking = Some(Forking::Switching { edit: false });
                    if let Err(error) = self.send(json!({ "type": "clone" })) {
                        self.forking = None;
                        self.push_notice(Tone::Error, error);
                    }
                } else {
                    self.push_notice(Tone::Info, t!("chat-wait-to-clone"));
                }
            }
            "model" => self.toggle_model_picker(&ToggleModelPicker, window, cx),
            "login" => cx.emit(ChatEvent::Login {
                provider: Some(arguments.to_string())
                    .filter(|provider| !provider.trim().is_empty()),
            }),
            "logout" => cx.emit(ChatEvent::Login { provider: None }),
            "new" => cx.emit(ChatEvent::NewSession),
            "name" if arguments.is_empty() => self.push_notice(Tone::Info, t!("chat-name-usage")),
            "name" => self.send_all([json!({ "type": "set_session_name", "name": arguments })]),
            "session" => {
                self.stats_notice = true;
                self.send_all([json!({ "type": "get_session_stats" })]);
            }
            "copy" => self.send_all([json!({ "type": "get_last_assistant_text" })]),
            "export" => self.send_all([json!({ "type": "export_html" })]),
            _ => return false,
        }
        self.sync_list(previous_len, Vec::new());
        true
    }

    /// The "+" of the message field: files to attach, or only folders.
    fn prompt_attach(&mut self, directories_only: bool, cx: &mut Context<Self>) {
        let prompt = t!("chat-attach-prompt");
        #[cfg(target_os = "macos")]
        let picker = crate::platform::pick_paths(prompt, !directories_only);
        #[cfg(not(target_os = "macos"))]
        let picker = {
            let paths = cx.prompt_for_paths(attach_prompt_options(directories_only, prompt));
            async move {
                match paths.await {
                    Ok(Ok(paths)) => Ok(paths),
                    Ok(Err(error)) => Err(error.to_string()),
                    Err(_) => Ok(None),
                }
            }
        };
        self._attach_task = cx.spawn(async move |this, cx| {
            let picked = picker.await;
            this.update(cx, |this, cx| {
                match picked {
                    Ok(Some(paths)) => {
                        this.composer
                            .update(cx, |composer, cx| composer.attach_paths(&paths, cx));
                        this.focus_composer = true;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let previous_len = this.rows.len();
                        this.push_notice(Tone::Error, t!("hub-picker-failed", error = error));
                        this.sync_list(previous_len, Vec::new());
                    }
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// ⌘⇧C and the composer button: `/compact` without instructions.
    fn compact(&mut self, _: &Compact, _: &mut Window, cx: &mut Context<Self>) {
        if !self.can_compact() {
            return;
        }
        let previous_len = self.rows.len();
        self.start_compaction("");
        self.sync_list(previous_len, Vec::new());
        cx.notify();
    }

    fn can_compact(&self) -> bool {
        matches!(self.connection, Connection::Ready(_))
            && !self.compacting
            && !self.is_running()
            && !self.loading_history
            && !self.rows.is_empty()
    }

    fn start_compaction(&mut self, instructions: &str) {
        if self.compacting {
            return;
        }
        if self.is_running() || self.loading_history {
            self.push_notice(Tone::Info, t!("chat-wait-to-compact"));
            return;
        }
        let mut command = json!({ "type": "compact" });
        if !instructions.is_empty() {
            command["customInstructions"] = json!(instructions);
        }
        match self.send(command) {
            Ok(_) => {
                self.compacting = true;
                self.rows.push(Row::Summary {
                    kind: SummaryKind::Compaction,
                    state: SummaryState::Running,
                    summary: String::new(),
                    tokens_before: None,
                    tokens_after: None,
                    expanded: false,
                });
            }
            Err(error) => self.push_notice(Tone::Error, error),
        }
    }

    fn running_summary(&self) -> Option<usize> {
        self.rows.iter().rposition(|row| {
            matches!(
                row,
                Row::Summary {
                    state: SummaryState::Running,
                    ..
                }
            )
        })
    }

    /// Completes the running compaction row from a `compaction_end` result
    /// or the `compact` response, whichever comes first.
    fn finish_summary(&mut self, new_state: SummaryState, result: &Value) -> Option<usize> {
        let index = self.running_summary()?;
        if let Some(Row::Summary {
            state,
            summary,
            tokens_before,
            tokens_after,
            ..
        }) = self.rows.get_mut(index)
        {
            *state = new_state;
            *summary = result["summary"].as_str().unwrap_or_default().to_string();
            *tokens_before = result["tokensBefore"].as_u64();
            *tokens_after = result["estimatedTokensAfter"].as_u64();
        }
        self.splice_row(index);
        Some(index)
    }

    fn toggle_summary(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(Row::Summary { expanded, .. }) = self.rows.get_mut(row) {
            *expanded = !*expanded;
            self.splice_row(row);
            cx.notify();
        }
    }

    /// Reloads the transcript after pi moved to another point or session.
    fn reload_transcript(&mut self, cx: &mut Context<Self>) {
        self.log_viewer = None;
        self.inline_edit = None;
        self.running_bash = None;
        self.is_suspending = false;
        self.is_suspended = false;
        self.suspend_summary = None;
        self.can_continue_stopped = false;
        self.pending_recovery = None;
        self.plan_ready = false;
        self.post_turn_files.clear();
        self.expanded_user_rows.clear();
        self.expanded_user_contexts.clear();
        self.expanded_turn_file_footers.clear();
        self.expanded_codemode_lists.clear();
        self.expanded_codemode_calls.clear();
        self.expanded_codemode_scripts.clear();
        self.expanded_codemode_outputs.clear();
        self.rows.clear();
        self.fold_overrides.clear();
        self.tool_rows.clear();
        self.active_assistant = None;
        self.markdown_cache.clear();
        self.selection
            .update(cx, |selection, cx| selection.clear(cx));
        self.loading_history = true;
        self.needs_list_reset = true;
        self.forked = true;
        self.send_all([
            json!({ "type": "get_state" }),
            json!({ "type": "get_messages" }),
        ]);
    }

    /// Opens or closes the session tree (also from the title bar).
    pub fn toggle_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tree.is_some() {
            self.close_tree(window, cx);
        } else {
            self.open_tree(window, cx);
        }
    }

    fn toggle_tree_action(&mut self, _: &ToggleTree, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_tree(window, cx);
    }

    fn open_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.connection, Connection::Ready(_)) || self.tree.is_some() {
            return;
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.tree = Some(TreeView {
            lines: None,
            selected: 0,
            scroll: ScrollHandle::new(),
            scroll_to_selected: false,
            focus,
            preview_scroll: ScrollHandle::new(),
            preview_height: cx
                .try_global::<TreePreviewHeight>()
                .and_then(|height| height.0),
            preview_drag: None,
        });
        self.send_all([json!({ "type": "get_entries" })]);
        cx.notify();
    }

    /// The preview's top edge was pressed: remember where, and how much room
    /// the list and the preview have between them.
    fn start_tree_preview_drag(&mut self, y: gpui::Pixels, cx: &mut Context<Self>) {
        let Some(view) = &mut self.tree else {
            return;
        };
        let preview = f32::from(view.preview_scroll.bounds().size.height);
        let list = f32::from(view.scroll.bounds().size.height);
        view.preview_drag = Some((f32::from(y), preview, list + preview));
        cx.notify();
    }

    /// Follows the pointer while the button is down. The hub saves the
    /// height when the drag ends.
    fn drag_tree_preview(&mut self, y: gpui::Pixels, pressed: bool, cx: &mut Context<Self>) {
        let Some(view) = &mut self.tree else {
            return;
        };
        let Some((start_y, start_height, shared)) = view.preview_drag else {
            return;
        };
        if !pressed {
            view.preview_drag = None;
            cx.set_global(TreePreviewHeight(view.preview_height));
            cx.notify();
            return;
        }
        let largest = (shared - TREE_LIST_MIN).max(TREE_PREVIEW_MIN);
        let height = start_height + start_y - f32::from(y);
        view.preview_height = Some(height.clamp(TREE_PREVIEW_MIN, largest));
        cx.notify();
    }

    fn close_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.tree.take() {
            // A drag whose release happened outside the chat never ended.
            if view.preview_drag.is_some() {
                cx.set_global(TreePreviewHeight(view.preview_height));
            }
            window.focus(&self.composer.read(cx).focus_handle(cx), cx);
            cx.notify();
        }
    }

    fn tree_close(&mut self, _: &TreeClose, window: &mut Window, cx: &mut Context<Self>) {
        self.close_tree(window, cx);
    }

    fn select_tree_line(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(view) = &mut self.tree
            && let Some(lines) = &view.lines
            && index < lines.len()
        {
            view.selected = index;
            view.scroll_to_selected = true;
            cx.notify();
        }
    }

    fn tree_target(
        &self,
        step: impl Fn(&[tree::TreeLine], usize) -> Option<usize>,
    ) -> Option<usize> {
        let view = self.tree.as_ref()?;
        step(view.lines.as_deref()?, view.selected)
    }

    fn tree_up(&mut self, _: &TreeUp, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.tree_target(|_, selected| selected.checked_sub(1)) {
            self.select_tree_line(index, cx);
        }
    }

    fn tree_down(&mut self, _: &TreeDown, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.tree_target(|_, selected| Some(selected + 1)) {
            self.select_tree_line(index, cx);
        }
    }

    fn tree_first(&mut self, _: &TreeFirst, _: &mut Window, cx: &mut Context<Self>) {
        self.select_tree_line(0, cx);
    }

    fn tree_last(&mut self, _: &TreeLast, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.tree_target(|lines, _| lines.len().checked_sub(1)) {
            self.select_tree_line(index, cx);
        }
    }

    fn tree_previous_branch(
        &mut self,
        _: &TreePreviousBranch,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) =
            self.tree_target(|lines, selected| Some(tree::branch_start(lines, selected)))
        {
            self.select_tree_line(index, cx);
        }
    }

    fn tree_next_branch(&mut self, _: &TreeNextBranch, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.tree_target(tree::next_branch) {
            self.select_tree_line(index, cx);
        }
    }

    fn selected_tree_line(&self) -> Option<tree::TreeLine> {
        let view = self.tree.as_ref()?;
        view.lines.as_ref()?.get(view.selected).cloned()
    }

    fn tree_go(&mut self, _: &TreeGo, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate_to_selected(false, window, cx);
    }

    fn tree_go_with_summary(
        &mut self,
        _: &TreeGoWithSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigate_to_selected(true, window, cx);
    }

    /// Moves the session to the selected entry, as pi's `/tree` does: on a
    /// user message the session continues from before it and the message
    /// returns to the composer; on anything else it continues after it.
    fn navigate_to_selected(
        &mut self,
        summarize: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(line) = self.selected_tree_line() else {
            return;
        };
        let previous_len = self.rows.len();
        self.navigate_to(&line, summarize);
        self.sync_list(previous_len, Vec::new());
        self.close_tree(window, cx);
    }

    /// Sends the move to `line`; the caller syncs the list for the notices.
    fn navigate_to(&mut self, line: &tree::TreeLine, summarize: bool) {
        // Already there. A user message still moves: to before it.
        if line.current && line.kind != tree::NodeKind::User {
            return;
        }
        if !self.can_fork() {
            self.push_notice(Tone::Info, t!("chat-wait-to-move"));
        } else if self.capabilities.navigate_tree {
            // `pi-rs`'s native `navigate_tree` checks out *at* `entryId`. For a
            // user message ("go back to this message and edit"), check out the
            // anchor parent *before* that message so it is removed from the
            // active branch instead of remaining as a dangling unanswered turn
            // (which would trigger `canContinueStopped`). If the user message
            // has no parent entry at all, fall back to `fork` (before it).
            if line.kind == tree::NodeKind::User {
                if let Some(anchor_id) = line.parent_id.as_deref() {
                    match self.send(json!({
                        "type": "navigate_tree",
                        "entryId": anchor_id,
                        "summarize": summarize,
                    })) {
                        Ok(id) => {
                            self.navigating = Some((id, Some(line.text.clone())));
                        }
                        Err(error) => {
                            self.pending_inline_resend = None;
                            self.push_notice(Tone::Error, error);
                        }
                    }
                } else {
                    let edit = self.pending_inline_resend.is_none();
                    self.forking = Some(Forking::Switching { edit });
                    if let Err(error) = self.send(json!({ "type": "fork", "entryId": line.id })) {
                        self.forking = None;
                        self.pending_inline_resend = None;
                        self.push_notice(Tone::Error, error);
                    }
                }
            } else {
                match self.send(json!({
                    "type": "navigate_tree",
                    "entryId": line.id,
                    "summarize": summarize,
                })) {
                    Ok(id) => {
                        self.navigating = Some((id, None));
                    }
                    Err(error) => self.push_notice(Tone::Error, error),
                }
            }
        } else if pi::bridge_extension().is_none() {
            self.push_notice(Tone::Error, t!("chat-move-needs-extension"));
        } else {
            let mut message = format!("/{} {}", pi::NAVIGATE_COMMAND, line.id);
            if summarize {
                message.push_str(" summarize");
            }
            match self.send(json!({ "type": "prompt", "message": message })) {
                Ok(id) => {
                    let text = (line.kind == tree::NodeKind::User).then(|| line.text.clone());
                    self.navigating = Some((id, text));
                }
                Err(error) => self.push_notice(Tone::Error, error),
            }
        }
    }

    /// What the "go back here" button of `row` moves to: your messages and
    /// pi's answers with text, the entries the tree shows. The last answer
    /// is where the session already is.
    fn jump_kind(&self, row: usize) -> Option<tree::NodeKind> {
        match self.rows.get(row)? {
            Row::User { .. } => Some(tree::NodeKind::User),
            Row::Assistant { text, .. } if !text.trim().is_empty() => self.rows[row + 1..]
                .iter()
                .any(|later| {
                    matches!(
                        later,
                        Row::User { .. } | Row::Assistant { .. } | Row::Tool { .. }
                    )
                })
                .then_some(tree::NodeKind::Assistant),
            _ => None,
        }
    }

    /// Moves the session to the message in `row`, as picking it in the tree
    /// does: a user message returns to the composer and the session
    /// continues from before it; after an answer it continues from there.
    /// The branch that is left stays in the tree.
    fn jump_to_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let Some(kind) = self.jump_kind(row) else {
            return;
        };
        if !self.can_fork() {
            return;
        }
        let same_kind = |row: &Row| match (kind, row) {
            (tree::NodeKind::User, Row::User { .. }) => true,
            (
                tree::NodeKind::Assistant,
                Row::Assistant {
                    text,
                    split_prelude,
                    ..
                },
            ) => !split_prelude && !text.trim().is_empty(),
            _ => false,
        };
        let text = match &self.rows[row] {
            Row::User { text, .. } => text.to_string(),
            Row::Assistant { text, .. } => text.clone(),
            _ => return,
        };
        self.jumping = Some(Jumping {
            kind,
            from_end: self.rows[row + 1..]
                .iter()
                .filter(|row| same_kind(row))
                .count(),
            text,
        });
        if let Err(error) = self.send(json!({ "type": "get_entries" })) {
            self.jumping = None;
            let previous_len = self.rows.len();
            self.push_notice(Tone::Error, error);
            self.sync_list(previous_len, Vec::new());
        }
        cx.notify();
    }

    /// Forks a new session from the selected user message.
    fn tree_fork(&mut self, _: &TreeFork, window: &mut Window, cx: &mut Context<Self>) {
        let Some(line) = self.selected_tree_line() else {
            return;
        };
        if line.kind != tree::NodeKind::User || !self.can_fork() {
            return;
        }
        self.forking = Some(Forking::Switching { edit: true });
        if let Err(error) = self.send(json!({ "type": "fork", "entryId": line.id })) {
            self.forking = None;
            let previous_len = self.rows.len();
            self.push_notice(Tone::Error, error);
            self.sync_list(previous_len, Vec::new());
        }
        self.close_tree(window, cx);
    }

    /// Forks are possible only while pi is idle and the transcript is final.
    fn can_fork(&self) -> bool {
        matches!(self.connection, Connection::Ready(_))
            && !self.is_running()
            && !self.loading_history
            && self.forking.is_none()
            && self.jumping.is_none()
            && !self.compacting
            && self.navigating.is_none()
    }

    /// Starts a fork at `row`: from a user message, the new session ends just
    /// before it and the message returns to the composer, like pi's `/fork`.
    /// From any other item, the new session keeps everything up to the end of
    /// that item's turn.
    fn fork_from_row(&mut self, row: usize, cx: &mut Context<Self>) {
        if !self.can_fork() {
            return;
        }
        let user_rows: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, Row::User { .. }))
            .map(|(index, _)| index)
            .collect();
        let (target, edit) = if matches!(self.rows.get(row), Some(Row::User { .. })) {
            (Some(row), true)
        } else {
            (user_rows.iter().copied().find(|index| *index > row), false)
        };
        let command = match target {
            Some(target) => {
                let Some(Row::User { text, .. }) = self.rows.get(target) else {
                    return;
                };
                let position = user_rows.iter().position(|index| *index == target);
                self.forking = Some(Forking::Resolving {
                    from_end: user_rows.len() - 1 - position.unwrap_or_default(),
                    text: text.to_string(),
                    edit,
                });
                json!({ "type": "get_fork_messages" })
            }
            // The last turn: the fork is a copy of the whole branch.
            None => {
                self.forking = Some(Forking::Switching { edit: false });
                json!({ "type": "clone" })
            }
        };
        if let Err(error) = self.send(command) {
            self.forking = None;
            let previous_len = self.rows.len();
            self.push_notice(Tone::Error, error);
            self.sync_list(previous_len, Vec::new());
        }
        cx.notify();
    }

    /// Maps the chosen user row to pi's entry id and sends `fork`. Rows are
    /// matched from the end (history before a compaction is not in the
    /// transcript) and checked by text.
    fn continue_fork(&mut self, data: &Value) {
        let Some(Forking::Resolving {
            from_end,
            text,
            edit,
        }) = self.forking.take()
        else {
            return;
        };
        let messages: Vec<(&str, &str)> = data["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|message| {
                Some((
                    message["entryId"].as_str()?,
                    message["text"].as_str().unwrap_or_default(),
                ))
            })
            .collect();
        let same = |candidate: &str| candidate.trim() == text.trim();
        let expected = messages
            .len()
            .checked_sub(from_end + 1)
            .and_then(|index| messages.get(index))
            .filter(|(_, candidate)| same(candidate));
        let entry = expected
            .or_else(|| messages.iter().rev().find(|(_, candidate)| same(candidate)))
            .map(|(entry, _)| entry.to_string());
        let Some(entry) = entry else {
            self.push_notice(Tone::Error, t!("chat-fork-not-a-point"));
            return;
        };
        self.forking = Some(Forking::Switching { edit });
        if let Err(error) = self.send(json!({ "type": "fork", "entryId": entry })) {
            self.forking = None;
            self.push_notice(Tone::Error, error);
        }
    }

    /// pi now runs the new session: reload its transcript and state.
    fn finish_fork(&mut self, data: &Value, cx: &mut Context<Self>) {
        let Some(Forking::Switching { edit }) = self.forking.take() else {
            return;
        };
        if data["cancelled"].as_bool() == Some(true) {
            self.pending_inline_resend = None;
            self.push_notice(Tone::Warning, t!("chat-fork-cancelled"));
            return;
        }
        // What was typed before stays with the session it was typed in.
        self.draft_owner = drafts::Owner::new_session(&self.workspace, &self.handle, cx);
        if self.pending_inline_resend.is_none() {
            let text = sessions::typed_text(data["text"].as_str().unwrap_or_default());
            self.composer.update(cx, |composer, cx| {
                if edit && !text.is_empty() {
                    composer.set_text(text, cx);
                } else {
                    composer.clear(cx);
                }
            });
        }
        self.reload_transcript(cx);
    }

    fn toggle_thought(&mut self, row: usize, thought: usize, cx: &mut Context<Self>) {
        let default = details_expanded(cx);
        if let Some(Row::Assistant {
            thought_overrides, ..
        }) = self.rows.get_mut(row)
        {
            let open = thought_overrides.get(&thought).copied().unwrap_or(default);
            thought_overrides.insert(thought, !open);
            self.splice_row(row);
            cx.notify();
        }
    }

    fn toggle_all_thoughts(&mut self, row: usize, count: usize, open: bool, cx: &mut Context<Self>) {
        if let Some(Row::Assistant {
            thought_overrides, ..
        }) = self.rows.get_mut(row)
        {
            for position in 0..count {
                thought_overrides.insert(position, !open);
            }
            self.splice_row(row);
            cx.notify();
        }
    }

    /// `open` is what the row shows now: a running command opens by itself.
    fn toggle_tool(&mut self, row: usize, open: bool, cx: &mut Context<Self>) {
        if let Some(Row::Tool { expanded, .. }) = self.rows.get_mut(row) {
            *expanded = Some(!open);
            self.splice_row(row);
            cx.notify();
        }
    }

    /// The whole command, or the arguments, above the output.
    fn render_tool_call(
        &self,
        row: usize,
        call: &ToolCall,
        colors: &crate::ui::ThemeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let spans =
            crate::highlight::highlight(&call.preview, call.language.as_deref(), &colors.syntax)
                .map(|highlights| highlight_spans(&highlights))
                .unwrap_or_default();
        div()
            .px(px(8.))
            .py(px(6.))
            .border_t_1()
            .border_color(colors.border_variant)
            .child(
                SelectableText::new(
                    SharedString::from(format!("{row}:call")),
                    call.preview.clone(),
                    &self.selection,
                )
                .spans(spans)
                .size(LabelSize::XSmall)
                .monospace(),
            )
            .when(call.is_cut(), |this| {
                this.child(h_flex().pt(px(4.)).ml(px(-8.)).child(
                    Button::new(("tool-call-full", row), t!("chat-show-in-full")).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.open_log(row, log_viewer::LogPart::Call, window, cx)
                        }),
                    ),
                ))
            })
            .into_any_element()
    }

    fn copy_selection(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.selection.read(cx).selected_text() {
            crate::platform::write_clipboard(cx, text);
        }
    }

    pub fn toggle_model_picker(
        &mut self,
        _: &ToggleModelPicker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.model_picker.is_some() {
            self.close_model_picker(window, cx);
            return;
        }
        if self
            .picker_closed_at
            .is_some_and(|closed| closed.elapsed() < PICKER_REOPEN_GUARD)
            || !matches!(self.connection, Connection::Ready(_))
        {
            return;
        }
        let filter = cx.new(|cx| TextInput::single_line(t!("chat-search-models"), cx));
        let filter_subscription = cx.observe(&filter, |this, _, cx| {
            if let Some(picker) = &mut this.model_picker {
                picker.highlighted = 0;
                picker.scroll_to_highlight = true;
            }
            cx.notify();
        });
        window.focus(&filter.read(cx).focus_handle(cx), cx);
        self.model_picker = Some(ModelPicker {
            filter,
            highlighted: self.current_model_index(cx).unwrap_or(0),
            scroll: ScrollHandle::new(),
            scroll_to_highlight: true,
            _filter_subscription: filter_subscription,
        });
        let mut commands = vec![json!({ "type": "get_available_thinking_levels" })];
        if self.available_models.is_none() {
            commands.push(json!({ "type": "get_available_models" }));
        }
        self.send_all(commands);
        cx.notify();
    }

    /// Re-fetches available models from the running `pi` process (e.g. after editing `models.json`).
    pub fn refresh_available_models(&mut self, cx: &mut Context<Self>) {
        self.available_models = None;
        self.send_all(vec![json!({ "type": "get_available_models" })]);
        cx.notify();
    }

    fn dismiss_model_picker(
        &mut self,
        _: &DismissModelPicker,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_model_picker(window, cx);
    }

    fn close_model_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model_picker.take().is_some() {
            self.model_provider_filter = None;
            self.picker_closed_at = Some(Instant::now());
            window.focus(&self.composer_focus_handle(cx), cx);
            cx.notify();
        }
    }

    fn filtered_models(&self, cx: &App) -> Vec<ModelInfo> {
        let query = self
            .model_picker
            .as_ref()
            .map(|picker| picker.filter.read(cx).text())
            .unwrap_or_default();
        self.available_models
            .iter()
            .flatten()
            .filter(|model| {
                self.model_provider_filter
                    .as_ref()
                    .is_none_or(|provider| &model.provider == provider)
                    && model.matches(&query)
            })
            .cloned()
            .collect()
    }

    fn current_model_index(&self, cx: &App) -> Option<usize> {
        let current = self.model.as_ref()?;
        self.filtered_models(cx)
            .iter()
            .position(|model| model.provider == current.provider && model.id == current.id)
    }

    fn move_model_highlight(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.filtered_models(cx).len();
        if let Some(picker) = &mut self.model_picker
            && count > 0
        {
            let next = (picker.highlighted as isize + delta).rem_euclid(count as isize);
            picker.highlighted = next as usize;
            picker.scroll_to_highlight = true;
            cx.notify();
        }
    }

    fn confirm_model(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = &self.model_picker else {
            return;
        };
        let highlighted = picker.highlighted;
        if let Some(model) = self.filtered_models(cx).get(highlighted).cloned() {
            self.select_model(model, window, cx);
        }
    }

    fn select_model(&mut self, model: ModelInfo, window: &mut Window, cx: &mut Context<Self>) {
        self.close_model_picker(window, cx);
        if self.model.as_ref() == Some(&model) {
            return;
        }
        self.switching_model = true;
        self.send_all([json!({
            "type": "set_model",
            "provider": model.provider,
            "modelId": model.id,
        })]);
        cx.notify();
    }

    fn select_thinking_level(&mut self, level: SharedString, cx: &mut Context<Self>) {
        self.thinking_level = Some(level.to_string());
        self.send_all([json!({ "type": "set_thinking_level", "level": level })]);
        cx.notify();
    }

    fn apply_message_update(&mut self, event: &Value, changed: &mut Vec<usize>) {
        let Some(index) = self.active_assistant else {
            return;
        };
        // Stamp on the first content event (never on stream open / metadata).
        if let Some((_, first_output @ None)) = &mut self.answer_clock
            && matches!(
                event["type"].as_str(),
                Some(
                    "text_start"
                        | "text_delta"
                        | "text_end"
                        | "thinking_start"
                        | "thinking_delta"
                        | "thinking_end"
                        | "toolcall_start"
                        | "toolcall_delta"
                        | "toolcall_end"
                )
            )
        {
            *first_output = Some(Instant::now());
        }
        let Some(Row::Assistant {
            text,
            thinking,
            has_sibling_tool_call,
            ..
        }) = self.rows.get_mut(index)
        else {
            return;
        };
        let delta = event["delta"].as_str().unwrap_or_default();
        match event["type"].as_str() {
            Some("text_delta") => text.push_str(delta),
            Some("thinking_start") => thinking.push(String::new()),
            Some("thinking_delta") => match thinking.last_mut() {
                Some(block) => block.push_str(delta),
                None => thinking.push(delta.to_string()),
            },
            Some("toolcall_start" | "toolcall_end") => {
                *has_sibling_tool_call = true;
            }
            _ => return,
        }
        changed.push(index);
    }

    /// `message_end` carries the authoritative message; it replaces whatever
    /// was reconstructed from deltas.
    fn apply_assistant_end(&mut self, message: &Value, changed: &mut Vec<usize>) {
        let Some(index) = self.active_assistant.take() else {
            return;
        };
        let clock = self.answer_clock.take();
        let parsed = parse_assistant_message(message);
        let live_clock = clock.map(|(started, first_output)| (started, first_output, Instant::now()));
        let measured_speed =
            AnswerMetrics::from_message(message, !parsed.thinking.is_empty(), live_clock);
        if measured_speed.and_then(|m| m.rate()).is_some() {
            self.last_speed = measured_speed;
        }
        let final_error = stop_error(message);

        if !parsed.commentary_prelude.is_empty() && index + 1 == self.rows.len() {
            let row_at = match self.rows.get_mut(index) {
                Some(Row::Assistant {
                    at,
                    text,
                    thinking,
                    streaming,
                    error,
                    speed,
                    phase,
                    has_sibling_tool_call,
                    stop_reason,
                    split_prelude,
                    ..
                }) => {
                    *text = parsed.commentary_prelude;
                    if !parsed.thinking.is_empty() {
                        *thinking = parsed.thinking;
                    }
                    *streaming = false;
                    *error = None;
                    *speed = None;
                    *phase = Some(AssistantPhase::Commentary);
                    *has_sibling_tool_call = parsed.has_sibling_tool_call;
                    *stop_reason = parsed.stop_reason;
                    *split_prelude = true;
                    *at
                }
                _ => return,
            };
            self.rows.push(Row::Assistant {
                at: row_at,
                text: parsed.text,
                thinking: Vec::new(),
                streaming: false,
                error: final_error,
                thought_overrides: BTreeMap::new(),
                speed: measured_speed,
                phase: parsed.phase,
                has_sibling_tool_call: parsed.has_sibling_tool_call,
                stop_reason: parsed.stop_reason,
                split_prelude: false,
            });
            changed.push(index);
            changed.push(index + 1);
            return;
        }

        let Some(Row::Assistant {
            text,
            thinking,
            streaming,
            error,
            speed,
            phase,
            has_sibling_tool_call,
            stop_reason,
            ..
        }) = self.rows.get_mut(index)
        else {
            return;
        };
        *speed = measured_speed;
        let combined_text = if parsed.commentary_prelude.is_empty() {
            parsed.text
        } else if parsed.text.is_empty() {
            parsed.commentary_prelude
        } else {
            format!("{}\n\n{}", parsed.commentary_prelude, parsed.text)
        };
        if !combined_text.is_empty() || message["content"].is_array() {
            *text = combined_text;
        }
        if !parsed.thinking.is_empty() {
            *thinking = parsed.thinking;
        }
        *streaming = false;
        *error = final_error;
        *phase = parsed.phase;
        *has_sibling_tool_call |= parsed.has_sibling_tool_call;
        *stop_reason = parsed.stop_reason;
        changed.push(index);
    }

    fn finish_streaming(&mut self, changed: &mut Vec<usize>) {
        self.request_started = None;
        self.answer_clock = None;
        if let Some(index) = self.active_assistant.take()
            && let Some(Row::Assistant { streaming, .. }) = self.rows.get_mut(index)
        {
            *streaming = false;
            changed.push(index);
        }
    }

    fn apply_extension_request(
        &mut self,
        record: &Value,
        changed: &mut Vec<usize>,
        cx: &mut Context<Self>,
    ) {
        if self.open_dialog(record, changed, cx) {
            return;
        }
        let method = record["method"].as_str().unwrap_or_default();
        match method {
            "notify" => {
                let tone = match record["notifyType"].as_str() {
                    Some("error") => Tone::Error,
                    Some("warning") => Tone::Warning,
                    _ => Tone::Info,
                };
                let text = record["message"].as_str().unwrap_or_default().to_string();
                self.push_notice(tone, text);
            }
            "set_editor_text" => {
                if let Some(text) = record["text"].as_str() {
                    let text = text.to_string();
                    self.composer
                        .update(cx, |composer, cx| composer.set_text(text, cx));
                }
            }
            "setStatus" if record["statusKey"] == usage::STATUS_KEY => {
                if let Some(extra) = record["statusText"].as_str().and_then(usage::Extra::parse) {
                    self.usage_extra = Some(extra);
                }
            }
            "setStatus" if record["statusKey"] == usage::LIMITS_KEY => {
                self.reported_limits = record["statusText"]
                    .as_str()
                    .and_then(usage::Reported::parse);
            }
            "setWidget" => {
                let key = record["widgetKey"]
                    .as_str()
                    .or_else(|| record["key"].as_str())
                    .unwrap_or_default()
                    .trim();
                if !key.is_empty() {
                    let lines: Vec<String> = record["widgetLines"]
                        .as_array()
                        .or_else(|| record["lines"].as_array())
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect();
                    if lines.is_empty() {
                        self.extension_widgets.remove(key);
                    } else {
                        self.extension_widgets.insert(key.to_string(), lines);
                    }
                }
            }
            // Other statuses and setTitle: no dedicated UI yet.
            _ => {}
        }
    }

    fn on_process_exited(
        &mut self,
        status: Option<Ending>,
        stderr_tail: String,
        changed: &mut Vec<usize>,
        cx: &mut Context<Self>,
    ) {
        self.running = false;
        self.pending_permissions.clear();
        self.permission_picker_open = false;
        self.permission_details_open = false;
        self.permission_reject_reason_open = false;
        self.is_suspending = false;
        self.is_suspended = false;
        self.suspend_summary = None;
        self.can_continue_stopped = false;
        self.steering_queue.clear();
        self.follow_up_queue.clear();
        self.plan_ready = false;
        self.turn_modified_files.clear();
        self.post_turn_files.clear();
        self.pending_recovery = None;
        self.extension_widgets.clear();
        self.secondary_tray_expanded = false;
        self.inspecting_context_id = None;
        self.hovered_budget_category = None;
        self.permission_trust_expanded = false;
        self.model_provider_filter = None;
        self.inline_edit = None;
        self.pending_inline_resend = None;
        self.checkpoint_restore = None;
        self.lightbox_image = None;
        self.lightbox_state = None;
        self.pending_prompt = false;
        if let Some(RunningBash { row: index, .. }) = self.running_bash.take()
            && let Some(Row::Tool { status, .. }) = self.rows.get_mut(index)
        {
            *status = ToolStatus::Failed;
            changed.push(index);
        }
        self.finish_streaming(changed);
        changed.extend(interrupt_tools(&mut self.rows));
        self.close_dialog(dialog::DialogState::Closed, changed, cx);
        self.queued_dialog_answer = None;
        self.fail_plugin_calls(cx);
        let stderr_tail = stderr_tail.trim();
        let text = match status {
            // Another machine: nobody saw how pi ended, the reason says it all.
            None if remote_path::is_remote(&self.workspace) && !stderr_tail.is_empty() => {
                stderr_tail.to_string()
            }
            status => {
                let status = status.map_or_else(|| t!("chat-unknown-status"), |status| status.text);
                let mut text = t!("chat-pi-exited", status = status);
                if !stderr_tail.is_empty() {
                    text.push('\n');
                    text.push_str(stderr_tail);
                }
                text
            }
        };
        self.offline = None;
        self.connection = Connection::Exited(text.clone());
        self.push_notice(Tone::Error, text);
    }

    /// The connection is back and pi has ended meanwhile, mostly because it
    /// had nothing to do for long. The session is on the machine: go on with
    /// a new pi instead of asking the person to.
    fn come_back(&mut self, changed: &mut Vec<usize>, cx: &mut Context<Self>) {
        if self.pending_prompt {
            // A message that never arrived must not vanish with the restart.
            self.on_process_exited(None, t!("machine-pi-gone"), changed, cx);
            return;
        }
        // Not from here: the restart ends the task this runs in.
        cx.spawn(async move |this, cx| {
            this.update(cx, |this, cx| {
                this.restart(this.installation.clone(), cx);
                this.continues_after_gap = true;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn push_notice(&mut self, tone: Tone, text: String) {
        if tone != Tone::Info {
            eprintln!("pi-gpui: {text}");
        }
        if !text.trim().is_empty() {
            self.rows.push(Row::Notice { tone, text });
        }
    }

    /// What pi is doing right now, shown above the composer.
    fn activity(&self) -> Option<String> {
        if self.offline.is_some() {
            let host = remote_path::host(&self.workspace).unwrap_or_default();
            return Some(t!("remote-chat-offline", host = host));
        }
        if self.preparing {
            return Some(t!("remote-chat-sending"));
        }
        if self.promoting_worktree {
            return Some(t!("context-worktree-promoting"));
        }
        if self.forking.is_some() {
            return Some(t!("chat-status-forking"));
        }
        if self.navigating.is_some() || self.jumping.is_some() {
            return Some(t!("chat-status-moving"));
        }
        if self.compacting {
            return Some(t!("chat-status-compacting"));
        }
        if self.loading_history {
            return Some(t!("chat-status-loading"));
        }
        if !self.running {
            if self.running_bash.is_some() {
                return Some(t!("chat-status-running", tool = "bash"));
            }
            return self.pending_prompt.then(|| t!("chat-status-sending"));
        }
        if self.dialog.is_some() {
            return Some(t!("chat-status-waiting"));
        }
        let running_tool = self.rows.iter().rev().take(64).find_map(|row| match row {
            Row::Tool {
                name,
                status: ToolStatus::Running,
                ..
            } => Some(name.clone()),
            _ => None,
        });
        if let Some(name) = running_tool {
            return Some(t!("chat-status-running", tool = name));
        }
        let streaming = self.active_assistant.and_then(|index| self.rows.get(index));
        Some(match streaming {
            Some(Row::Assistant { text, .. }) if !text.is_empty() => t!("chat-status-writing"),
            Some(Row::Assistant { thinking, .. })
                if thinking.iter().any(|block| !block.is_empty()) =>
            {
                t!("chat-status-thinking")
            }
            _ => t!("chat-status-working"),
        })
    }

    pub(super) fn effective_row_gutter(&self, settings: &crate::settings::Settings) -> Pixels {
        if self.role != ChatRole::Main {
            px(12.)
        } else {
            row_gutter(settings)
        }
    }

    pub fn latest_assistant_reply_text(&self) -> Option<String> {
        self.latest_assistant_reply()
    }

    pub fn session_info_snapshot(&self) -> crate::inspector::SessionInfoSnapshot {
        let stats = self.usage_stats.clone().unwrap_or_default();
        let budget_categories = stats
            .context_budget
            .as_ref()
            .map(|b| {
                b.categories
                    .iter()
                    .map(|c| (c.label(), c.tokens))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let mut turns = 0usize;
        let mut messages = 0usize;
        let mut tool_calls = 0usize;
        for row in &self.rows {
            match row {
                Row::User { .. } => {
                    turns += 1;
                    messages += 1;
                }
                Row::Assistant { .. } => messages += 1,
                Row::Tool { .. } => tool_calls += 1,
                _ => {}
            }
        }

        let commands = self
            .slash_commands
            .iter()
            .map(|cmd| crate::inspector::SessionCommandInfo {
                name: cmd.name.to_string(),
                description: cmd.description.to_string(),
                is_skill: cmd.source == slash::Source::Skill,
            })
            .collect();

        crate::inspector::SessionInfoSnapshot {
            title: self.title(),
            workspace: self.workspace.clone(),
            session_file: self.session_file.clone(),
            status: self.status(),
            model_label: self.model_label(),
            thinking_level: self.thinking_level.clone(),
            permission_label: self.current_permission_mode().title(),
            pending_permissions: self.pending_permissions.len(),
            context_tokens: stats.context_tokens,
            context_window: stats.context_window,
            input_tokens: stats.input,
            output_tokens: stats.output,
            cache_read_tokens: stats.cache_read,
            cache_write_tokens: stats.cache_write,
            cost: stats.cost,
            budget_categories,
            turns,
            messages,
            tool_calls,
            capabilities: vec![
                ("Permissions", self.capabilities.permissions),
                ("Cooperative Suspend", self.capabilities.suspend),
                ("Workspace Context", self.capabilities.workspace),
                ("Session Inspect", self.capabilities.session_inspect),
                ("Tree Navigation", self.capabilities.navigate_tree),
            ],
            commands,
        }
    }

    pub fn model_label(&self) -> String {
        match (&self.model, &self.thinking_level) {
            (Some(model), Some(level)) => format!("{} · {level}", model.name),
            (Some(model), None) => model.name.to_string(),
            _ => t!("chat-model"),
        }
    }

    /// Clean, compact model name for the composer chip: strips verbose plan /
    /// billing suffixes (`· Ark Agent Plan`, `0.6x`) while the full name and
    /// effort level stay in the tooltip.
    pub(super) fn compact_model_label(&self) -> String {
        match &self.model {
            Some(model) => compact_model_name(&model.name),
            None => t!("chat-model"),
        }
    }

    /// Coarse state for the window title bar.
    pub fn status(&self) -> ChatStatus {
        match &self.connection {
            Connection::Failed(_) | Connection::Exited(_) => ChatStatus::Stopped,
            Connection::Ready(_) if self.running || self.pending_prompt || self.loading_history => {
                ChatStatus::Busy
            }
            Connection::Ready(_) => ChatStatus::Ready,
        }
    }

    fn render_connection_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let message = match &self.connection {
            Connection::Failed(message) | Connection::Exited(message) => message.clone(),
            Connection::Ready(_) => return None,
        };
        let chat = cx.entity().downgrade();
        Some(
            div()
                .mx(px(16.))
                .mt(px(12.))
                .child(
                    gpuicn::alert::Alert::new("chat-connection-alert")
                        .variant(gpuicn::alert::AlertVariant::Destructive)
                        .description(message)
                        .child(
                            gpuicn::Button::new("restart-pi")
                                .variant(gpuicn::ButtonVariant::Outline)
                                .size(gpuicn::ButtonSize::Sm)
                                .label(t!("chat-restart-pi"))
                                .on_click(move |_, _, cx| {
                                    let _ = chat.update(cx, |this, cx| {
                                        if remote_path::is_remote(&this.workspace) {
                                            let installation = this.installation.clone();
                                            this.restart(installation, cx);
                                        } else {
                                            this.start_process(cx);
                                        }
                                    });
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_display_item(
        &mut self,
        display_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(item) = self.display_items.get(display_index).cloned() else {
            return div().into_any_element();
        };
        let is_last = display_index + 1 == self.display_items.len();
        let rendered = match item {
            folding::DisplayItem::Row(index) => {
                let hide_thinking = display_index > 0
                    && matches!(
                        self.display_items.get(display_index - 1),
                        Some(folding::DisplayItem::Group(prev))
                            if prev.trailing_thought_row == Some(index)
                    );
                self.render_row(index, hide_thinking, window, cx)
            }
            folding::DisplayItem::Group(group) => self.render_work_group(group, window, cx),
        };
        if is_last {
            div().w_full().pb(px(6.)).child(rendered).into_any_element()
        } else {
            rendered
        }
    }

    fn render_work_group(
        &mut self,
        group: folding::WorkGroup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let default_open = details_expanded(cx);
        let open = self
            .fold_overrides
            .get(&group.anchor)
            .copied()
            .unwrap_or(default_open || group.live);
        let anchor = group.anchor;
        let wall_ms = match (group.live, group.started_at, group.settled_at) {
            (true, Some(start), _) => u64::try_from(now_ms() - start).unwrap_or(0),
            (false, Some(start), Some(end)) => u64::try_from(end - start).unwrap_or(0),
            _ => 0,
        };
        let elapsed_ms = if wall_ms > 0 {
            wall_ms
        } else {
            group.duration_ms
        };

        let header: AnyElement = if group.turn_summary && !group.live {
            // Pie `headerStyle: "turnSummary"` — quiet duration disclosure right
            // above the completed final answer (`用时 1分钟 39秒 >` / `Worked for 1m 39s >`).
            let title = narrator::turn_fold_summary_title(
                group.thinking_only,
                (elapsed_ms >= 500).then_some(elapsed_ms),
                group.step_count,
            );
            h_flex()
                .w_full()
                .child(
                    h_flex()
                        .id(("work-group-header", anchor))
                        .gap(px(5.))
                        .h(ui_px(24., cx))
                        .px(px(4.))
                        .mx(px(-4.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.ghost_element_hover))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.toggle_group(anchor, open, cx)),
                        )
                        .child(
                            Label::new(title)
                                .size(LabelSize::Small)
                                .color(Color::Placeholder),
                        )
                        .child(
                            div().flex_none().child(
                                Icon::new(if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(IconSize::XSmall)
                                .color(Color::Placeholder),
                            ),
                        ),
                )
                .into_any_element()
        } else {
            let include_thinking = crate::settings::Settings::get(cx).thinking_display
                != crate::settings::ThinkingDisplayMode::Hidden;
            let summary = narrator::summarize_work_group(
                &self.rows,
                &group,
                &self.workspace,
                include_thinking,
            );
            let duration_label = (elapsed_ms >= 800)
                .then(|| narrator::format_compact_duration(elapsed_ms));
            let diff_badge = summary.diff_stats.map(|stats| {
                self.render_diff_stats_badge(
                    ("work-group-diff", anchor).into(),
                    stats,
                    summary.diff_paths.clone(),
                    None,
                    cx,
                )
            });
            let badge = render_focus_badge(
                summary.icon,
                group.live,
                group.failed_count > 0,
                &colors,
                cx,
            );

            let title_el: AnyElement = if group.live {
                let live_file_icon = summary
                    .file_icon_path
                    .as_deref()
                    .map(|p| crate::ui::file_icon::icon_name_for_path(p))
                    .or_else(|| first_inline_file_icon(&summary.title));
                let label = LoadingLabel::new(summary.title)
                    .size(LabelSize::Small)
                    .color(Color::Muted)
                    .truncate();
                match live_file_icon {
                    Some(stem) => h_flex()
                        .gap(px(4.))
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(FileTypeIcon::from_stem(stem).size(IconSize::XSmall))
                        .child(div().min_w(px(0.)).overflow_hidden().child(label))
                        .into_any_element(),
                    None => label.into_any_element(),
                }
            } else {
                let inline = render_inline_file_preview(
                    &summary.title,
                    Color::Muted,
                    FontWeight::NORMAL,
                );
                if first_inline_file_icon(&summary.title).is_none()
                    && let Some(path) = summary.file_icon_path.as_deref()
                {
                    h_flex()
                        .gap(px(4.))
                        .min_w(px(0.))
                        .overflow_hidden()
                        .child(FileTypeIcon::from_path(path).size(IconSize::XSmall))
                        .child(inline)
                        .into_any_element()
                } else {
                    inline
                }
            };

            h_flex()
                .id(("work-group-header", anchor))
                .w_full()
                .gap(px(7.))
                .h(ui_px(28., cx))
                .px(px(4.))
                .mx(px(-4.))
                .rounded(px(7.))
                .cursor_pointer()
                .hover(|style| style.bg(colors.ghost_element_hover))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_group(anchor, open, cx)))
                .child(badge)
                .child(
                    div()
                        .min_w(px(0.))
                        .flex_shrink(1.)
                        .overflow_hidden()
                        .child(title_el),
                )
                .when_some(summary.subtitle, |this, subtitle| {
                    this.child(
                        div()
                            .min_w(px(0.))
                            .flex_shrink(2.)
                            .overflow_hidden()
                            .child(render_inline_file_preview(
                                &format!("· {subtitle}"),
                                Color::Placeholder,
                                FontWeight::NORMAL,
                            )),
                    )
                })
                .when_some(duration_label, |this, dur| {
                    this.child(
                        div().flex_none().child(
                            Label::new(dur)
                                .size(LabelSize::XSmall)
                                .color(Color::Placeholder),
                        ),
                    )
                })
                .child(
                    div().flex_none().child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .size(IconSize::XSmall)
                        .color(Color::Placeholder),
                    ),
                )
                .when(group.failed_count > 0, |this| {
                    this.child(
                        div()
                            .flex_none()
                            .px(px(6.))
                            .py(px(1.))
                            .rounded(px(999.))
                            .bg(colors.error_background)
                            .text_size(ui_px(10.5, cx))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.error)
                            .child(t!("chat-group-failed", count = group.failed_count)),
                    )
                })
                .child(div().flex_1())
                .children(diff_badge)
                .into_any_element()
        };

        let mut members: Vec<AnyElement> = if open {
            group
                .members
                .iter()
                .filter_map(|&member_index| {
                    let is_commentary = matches!(
                        self.rows.get(member_index),
                        Some(Row::Assistant { text, .. }) if !text.trim().is_empty()
                    );
                    let member = self.render_row_body(member_index, false, window, cx)?;
                    Some(
                        div()
                            .py(px(if is_commentary { 4. } else { 2. }))
                            .child(member)
                            .into_any_element(),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        if open
            && let Some(thought_row) = group.trailing_thought_row
            && let Some(trailing) = self.render_row_thinking_only(thought_row, window, cx)
        {
            members.push(div().py(px(2.)).child(trailing).into_any_element());
        }

        div()
            .id(("work-group", anchor))
            .w_full()
            .flex()
            .justify_center()
            .px(self.effective_row_gutter(crate::settings::Settings::get(cx)))
            .py(px(4.))
            .child(
                div()
                    .w_full()
                    .when_some(
                        crate::settings::Settings::get(cx).content_max_width,
                        |this, width| this.max_w(px(width)),
                    )
                    .child(header)
                    .when(open && !members.is_empty(), |this| {
                        this.child(
                            div()
                                .ml(px(7.))
                                .pl(px(12.))
                                .mt(px(4.))
                                .border_l_1()
                                .border_color(colors.border_variant)
                                .children(members),
                        )
                    }),
            )
            .into_any_element()
    }

    /// Renders only the thinking blocks of a completed `Row::Assistant` whose
    /// thinking was absorbed into the preceding expanded `WorkGroup`.
    fn render_row_thinking_only(
        &self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Some(Row::Assistant {
            thinking,
            thought_overrides,
            ..
        }) = self.rows.get(index)
        else {
            return None;
        };
        let thinking_mode = crate::settings::Settings::get(cx).thinking_display;
        if thinking_mode == crate::settings::ThinkingDisplayMode::Hidden {
            return None;
        }
        let thoughts = split_thoughts(thinking);
        if thoughts.is_empty() {
            return None;
        }
        let default_open = details_expanded(cx)
            || thinking_mode == crate::settings::ThinkingDisplayMode::Expanded;
        Some(self.render_thoughts(
            index,
            &thoughts,
            thought_overrides,
            default_open,
            false,
            window,
            cx,
        ))
    }

    fn render_row_body(
        &mut self,
        index: usize,
        hide_thinking: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if let Some(find) = &mut self.find {
            find.drawn.push(index);
        }
        let row = self.rows.get(index)?;
        let colors = cx.theme().colors.clone();
        let answer = match row {
            Row::Assistant {
                text, streaming, ..
            } if !text.is_empty() => {
                Some(cached_answer(&mut self.markdown_cache, index, text, *streaming).clone())
            }
            _ => None,
        };

        let default_open = details_expanded(cx);
        let key = |part: &str| SharedString::from(format!("{index}:{part}"));

        let content = match row {
            Row::User {
                text,
                steering,
                images,
                ..
            } => self.render_user_row(index, text, *steering, images, window, cx),
            Row::Assistant {
                text,
                thinking,
                streaming,
                error,
                thought_overrides,
                ..
            } => {
                let thinking_mode = crate::settings::Settings::get(cx).thinking_display;
                let thoughts = if hide_thinking
                    || thinking_mode == crate::settings::ThinkingDisplayMode::Hidden
                {
                    Vec::new()
                } else {
                    split_thoughts(thinking)
                };
                if text.is_empty() && thoughts.is_empty() && error.is_none() {
                    // Nothing to show yet; the activity line says what pi is doing.
                    return None;
                }
                let thinking_live = *streaming && text.is_empty();
                let thinking_default_open = default_open
                    || thinking_mode == crate::settings::ThinkingDisplayMode::Expanded;
                let has_after_thoughts = answer.is_some() || error.is_some();
                let has_error = error.is_some();
                div()
                    .w_full()
                    .when(!thoughts.is_empty(), |this| {
                        this.child(
                            div()
                                .when(has_after_thoughts, |d| d.mb(px(6.)))
                                .child(self.render_thoughts(
                                    index,
                                    &thoughts,
                                    thought_overrides,
                                    thinking_default_open,
                                    thinking_live,
                                    window,
                                    cx,
                                )),
                        )
                    })
                    .when_some(answer, |this, blocks| {
                        this.child(
                            div()
                                .when(has_error, |d| d.mb(px(6.)))
                                .child(markdown::render(
                                    &format!("{index}:md"),
                                    blocks,
                                    &self.selection,
                                    window,
                                    cx,
                                )),
                        )
                    })
                    .when_some(error.clone(), |this, error| {
                        this.child(
                            h_flex()
                                .items_start()
                                .gap(px(6.))
                                .px(px(10.))
                                .py(px(6.))
                                .rounded(px(6.))
                                .bg(colors.error_background)
                                .child(
                                    div().pt(px(2.)).child(
                                        Icon::new(IconName::Warning)
                                            .size(IconSize::XSmall)
                                            .color(Color::Error),
                                    ),
                                )
                                .child(
                                    SelectableText::new(key("error"), error, &self.selection)
                                        .size(LabelSize::Small),
                                ),
                        )
                    })
                    .into_any_element()
            }
            Row::Tool { .. } => return self.render_tool_row(index, window, cx),
            Row::Summary {
                kind,
                state,
                summary,
                tokens_before,
                tokens_after,
                expanded,
            } => {
                let headline = match (kind, state) {
                    (SummaryKind::Branch, _) => t!("chat-summary-branch"),
                    (_, SummaryState::Running) => t!("chat-status-compacting"),
                    (_, SummaryState::Done) => t!("chat-summary-compacted"),
                    (_, SummaryState::Aborted) => t!("chat-summary-stopped"),
                    (_, SummaryState::Failed(error)) => {
                        let reason = error.strip_prefix("Compaction failed: ").unwrap_or(error);
                        t!("chat-summary-failed", reason = reason)
                    }
                };
                let detail = match (tokens_before, tokens_after) {
                    (Some(before), Some(after)) => {
                        t!(
                            "chat-summary-tokens",
                            before = format_tokens(*before),
                            after = format_tokens(*after)
                        )
                    }
                    (Some(before), None) => {
                        t!("chat-summary-from-tokens", before = format_tokens(*before))
                    }
                    _ => String::new(),
                };
                let icon = match state {
                    SummaryState::Running => Spinner::new()
                        .size(IconSize::XSmall)
                        .color(Color::Accent)
                        .into_any_element(),
                    SummaryState::Failed(_) => Icon::new(IconName::Warning)
                        .size(IconSize::XSmall)
                        .color(Color::Error)
                        .into_any_element(),
                    _ => Icon::new(IconName::Archive)
                        .size(IconSize::XSmall)
                        .color(Color::Muted)
                        .into_any_element(),
                };
                let has_summary = !summary.is_empty();
                let open = *expanded && has_summary;
                let body = open.then(|| {
                    let nodes = markdown::Document::new(summary);
                    div()
                        .px(px(14.))
                        .py(px(10.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(colors.border_variant)
                        .bg(colors.elevated_surface_background)
                        .child(markdown::render(
                            &format!("{index}:summary"),
                            nodes,
                            &self.selection,
                            window,
                            cx,
                        ))
                });
                let rule = || div().flex_1().h(px(1.)).bg(colors.border_variant);
                v_flex()
                    .gap(px(8.))
                    .child(
                        h_flex()
                            .gap(px(10.))
                            .child(rule())
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .flex_none()
                                    .child(icon)
                                    .child(Label::new(headline).size(LabelSize::Small).color(
                                        match state {
                                            SummaryState::Failed(_) => Color::Error,
                                            _ => Color::Muted,
                                        },
                                    ))
                                    .when(!detail.is_empty(), |this| {
                                        this.child(
                                            Label::new(detail)
                                                .size(LabelSize::XSmall)
                                                .color(Color::Placeholder),
                                        )
                                    })
                                    .when(has_summary, |this| {
                                        this.child(disclosure_button(
                                            ("summary-disclosure", index),
                                            open,
                                            Disclosed::Summary,
                                            cx.listener(move |this, _, _, cx| {
                                                this.toggle_summary(index, cx)
                                            }),
                                        ))
                                    }),
                            )
                            .child(rule()),
                    )
                    .children(body)
                    .into_any_element()
            }
            Row::Dialog(dialog) => self.render_dialog(index, dialog, cx),
            Row::Notice { tone, text } => {
                let (icon, color) = match tone {
                    Tone::Info => (IconName::Info, Color::Muted),
                    Tone::Warning => (IconName::Warning, Color::Warning),
                    Tone::Error => (IconName::Warning, Color::Error),
                };
                h_flex()
                    .items_start()
                    .gap(px(6.))
                    .child(
                        div()
                            .pt(px(2.))
                            .child(Icon::new(icon).size(IconSize::XSmall).color(color)),
                    )
                    .child(
                        SelectableText::new(
                            key("notice"),
                            SharedString::from(text.clone()),
                            &self.selection,
                        )
                        .size(LabelSize::Small)
                        .color(color),
                    )
                    .into_any_element()
            }
        };
        Some(content)
    }

    fn render_row(
        &mut self,
        index: usize,
        hide_thinking: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(content) = self.render_row_body(index, hide_thinking, window, cx) else {
            return div().into_any_element();
        };
        let Some(row) = self.rows.get(index) else {
            return div().into_any_element();
        };

        let is_user = matches!(row, Row::User { .. });
        let is_assistant = matches!(row, Row::Assistant { .. });
        let (show_turn_metadata, density, gutter) = {
            let settings = crate::settings::Settings::get(cx);
            (
                settings.show_turn_metadata,
                settings.transcript_density,
                self.effective_row_gutter(settings),
            )
        };
        let turn_files = (is_assistant && show_turn_metadata)
            .then(|| self.render_turn_files_footer(index, cx))
            .flatten();
        let action_footer = self.render_row_action_footer(index, cx);
        let row_py = match density {
            crate::settings::TranscriptDensity::Comfortable => {
                if is_user || is_assistant { 5. } else { 3. }
            }
            crate::settings::TranscriptDensity::Compact => {
                if is_user || is_assistant { 2. } else { 1. }
            }
        };

        div()
            .id(("row", index))
            .group(ROW_GROUP)
            .w_full()
            .flex()
            .justify_center()
            .px(gutter)
            .py(px(row_py))
            .child(
                div()
                    .relative()
                    .w_full()
                    .when_some(
                        crate::settings::Settings::get(cx).content_max_width,
                        |this, width| this.max_w(px(width)),
                    )
                    .child(content)
                    .children(turn_files)
                    .children(action_footer),
            )
            .into_any_element()
    }

    /// Pie-style borderless Thought disclosure rows: collapsed multi-step thoughts
    /// compress into `Thought · N steps · Heading 1 · Heading 2 >`, while single
    /// or expanded thoughts reveal calm indented reasoning prose.
    fn render_thoughts(
        &self,
        row: usize,
        thoughts: &[Thought],
        overrides: &BTreeMap<usize, bool>,
        default_open: bool,
        thinking_live: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let count = thoughts.len();
        let any_open = (0..count).any(|position| {
            thoughts[position].is_expandable()
                && overrides.get(&position).copied().unwrap_or(default_open)
        });

        if !thinking_live && count >= 2 && !any_open {
            let joined = thoughts
                .iter()
                .map(|thought| thought.preview(false))
                .collect::<Vec<_>>()
                .join(" · ");
            return h_flex()
                .id(("thought-summary", row))
                .w_full()
                .gap(px(5.))
                .h(ui_px(24., cx))
                .px(px(4.))
                .mx(px(-4.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|style| style.bg(colors.ghost_element_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_all_thoughts(row, count, false, cx)
                }))
                .child(
                    Icon::new(IconName::Thought)
                        .size(IconSize::XSmall)
                        .color(Color::Placeholder),
                )
                .child(
                    div().flex_none().child(
                        Label::new(t!("chat-thought-label"))
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                    ),
                )
                .child(
                    div()
                        .flex_none()
                        .px(px(5.))
                        .py(px(1.))
                        .rounded(px(4.))
                        .bg(colors.element_background)
                        .text_size(ui_px(10.5, cx))
                        .text_color(colors.text_muted)
                        .child(t!("chat-thought-steps", count = count)),
                )
                .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(
                    render_inline_file_preview(&joined, Color::Placeholder, FontWeight::NORMAL),
                ))
                .child(
                    Icon::new(IconName::ChevronRight)
                        .size(IconSize::XSmall)
                        .color(Color::Placeholder),
                )
                .into_any_element();
        }

        let last = count - 1;
        let items: Vec<AnyElement> = thoughts
            .iter()
            .enumerate()
            .map(|(position, thought)| {
                let expandable = thought.is_expandable();
                let open = expandable && overrides.get(&position).copied().unwrap_or(default_open);
                let live = thinking_live && position == last;
                let preview = thought.preview(live);

                let preview_el: AnyElement = if live && !open {
                    let icon = first_inline_file_icon(&preview);
                    let label = LoadingLabel::new(preview)
                        .size(LabelSize::Small)
                        .color(Color::Placeholder)
                        .truncate();
                    match icon {
                        Some(stem) => h_flex()
                            .gap(px(4.))
                            .min_w(px(0.))
                            .overflow_hidden()
                            .child(FileTypeIcon::from_stem(stem).size(IconSize::XSmall))
                            .child(div().min_w(px(0.)).overflow_hidden().child(label))
                            .into_any_element(),
                        None => label.into_any_element(),
                    }
                } else {
                    render_inline_file_preview(&preview, Color::Placeholder, FontWeight::NORMAL)
                };

                let header = h_flex()
                    .id(ElementId::Name(
                        format!("thought-header:{row}:{position}").into(),
                    ))
                    .w_full()
                    .gap(px(5.))
                    .h(ui_px(24., cx))
                    .px(px(4.))
                    .mx(px(-4.))
                    .rounded(px(6.))
                    .when(expandable, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.bg(colors.ghost_element_hover))
                            .tooltip(Tooltip::text(if open {
                                t!("chat-hide-thought")
                            } else {
                                t!("chat-show-thought")
                            }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_thought(row, position, cx)
                            }))
                    })
                    .child(
                        Icon::new(IconName::Thought)
                            .size(IconSize::XSmall)
                            .color(if live {
                                Color::Muted
                            } else {
                                Color::Placeholder
                            }),
                    )
                    .child(
                        div().flex_none().child(
                            Label::new(t!("chat-thought-label"))
                                .size(LabelSize::Small)
                                .color(Color::Muted),
                        ),
                    )
                    .child(
                        div().flex_none().child(
                            Label::new("·")
                                .size(LabelSize::Small)
                                .color(Color::Placeholder),
                        ),
                    )
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(preview_el))
                    .when(expandable, |this| {
                        this.child(
                            Icon::new(if open {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(IconSize::XSmall)
                            .color(Color::Placeholder),
                        )
                    });

                let expanded_body = open.then(|| {
                    let doc = if live {
                        markdown::Document::new_streaming(&thought.body)
                    } else {
                        markdown::Document::new(&thought.body)
                    };
                    let rendered = markdown::render_thought(
                        &format!("{row}:thought:{position}"),
                        doc,
                        &self.selection,
                        window,
                        cx,
                    );
                    v_flex()
                        .ml(px(7.))
                        .pl(px(10.))
                        .py(px(4.))
                        .gap(px(3.))
                        .border_l_1()
                        .border_color(colors.border_variant)
                        .when_some(thought.title.clone(), |this, title| {
                            this.child(render_inline_file_preview(
                                &title,
                                Color::Muted,
                                FontWeight::SEMIBOLD,
                            ))
                        })
                        .child(rendered)
                });

                v_flex()
                    .gap(px(2.))
                    .child(header)
                    .children(expanded_body)
                    .into_any_element()
            })
            .collect();

        v_flex().gap(px(2.)).children(items).into_any_element()
    }

    fn render_model_picker(&self, picker: &ModelPicker, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let models = self.filtered_models(cx);
        let highlighted = picker.highlighted.min(models.len().saturating_sub(1));

        // Build provider filter pills when models span more than one provider.
        let mut provider_counts: BTreeMap<SharedString, usize> = BTreeMap::new();
        for model in self.available_models.iter().flatten() {
            *provider_counts.entry(model.provider.clone()).or_default() += 1;
        }
        let provider_pills = (provider_counts.len() > 1).then(|| {
            let total: usize = provider_counts.values().sum();
            let active_all = self.model_provider_filter.is_none();
            h_flex()
                .flex_wrap()
                .gap(px(4.))
                .px(px(8.))
                .py(px(6.))
                .border_b_1()
                .border_color(colors.border_variant)
                .child(
                    Button::new(
                        "model-provider-all",
                        format!("{} ({total})", t!("model-provider-all")),
                    )
                    .size(ButtonSize::Compact)
                    .toggle_state(active_all)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model_provider_filter = None;
                        if let Some(picker) = &mut this.model_picker {
                            picker.highlighted = 0;
                            picker.scroll_to_highlight = true;
                        }
                        cx.notify();
                    })),
                )
                .children(provider_counts.into_iter().enumerate().map(
                    |(idx, (provider, count))| {
                        let selected = self.model_provider_filter.as_ref() == Some(&provider);
                        let provider_click = provider.clone();
                        Button::new(
                            ("model-provider-pill", idx),
                            format!("{provider} ({count})"),
                        )
                        .size(ButtonSize::Compact)
                        .toggle_state(selected)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.model_provider_filter = Some(provider_click.clone());
                            if let Some(picker) = &mut this.model_picker {
                                picker.highlighted = 0;
                                picker.scroll_to_highlight = true;
                            }
                            cx.notify();
                        }))
                    },
                ))
        });

        let mut rows: Vec<AnyElement> = Vec::new();
        let mut highlighted_child = 0;
        let mut provider: Option<SharedString> = None;
        for (index, model) in models.iter().enumerate() {
            if provider.as_ref() != Some(&model.provider) {
                provider = Some(model.provider.clone());
                rows.push(
                    div()
                        .px(px(8.))
                        .pt(px(if index == 0 { 2. } else { 8. }))
                        .pb(px(2.))
                        .child(
                            Label::new(model.provider.to_uppercase())
                                .size(LabelSize::XSmall)
                                .color(Color::Placeholder),
                        )
                        .into_any_element(),
                );
            }
            if index == highlighted {
                highlighted_child = rows.len();
            }
            let is_current = self.model.as_ref().is_some_and(|current| {
                current.provider == model.provider && current.id == model.id
            });
            let selected = model.clone();
            rows.push(
                ListItem::new(ElementId::Name(
                    format!("model:{}/{}", model.provider, model.id).into(),
                ))
                .toggle_state(index == highlighted)
                .start_slot(
                    div()
                        // The check mark's column: as wide as the icon gets.
                        .w(ui_px(14., cx))
                        .flex()
                        .justify_center()
                        .when(is_current, |this| {
                            this.child(
                                Icon::new(IconName::Check)
                                    .size(IconSize::XSmall)
                                    .color(Color::Accent),
                            )
                        }),
                )
                .child(
                    Label::new(model.name.clone())
                        .size(LabelSize::Small)
                        .truncate(),
                )
                .when_some(model.context_window.map(format_tokens), |this, context| {
                    this.end_slot(
                        Label::new(context)
                            .size(LabelSize::XSmall)
                            .color(Color::Placeholder),
                    )
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.select_model(selected.clone(), window, cx)
                }))
                .into_any_element(),
            );
        }
        if picker.scroll_to_highlight {
            picker.scroll.scroll_to_item(highlighted_child);
        }

        let body = if self.available_models.is_none() {
            h_flex()
                .gap(px(6.))
                .px(px(10.))
                .py(px(10.))
                .child(Spinner::new().size(IconSize::XSmall))
                .child(LoadingLabel::new(t!("chat-loading-models")).size(LabelSize::Small))
                .into_any_element()
        } else if rows.is_empty() {
            div()
                .px(px(10.))
                .py(px(10.))
                .child(
                    Label::new(t!("chat-no-models-match"))
                        .size(LabelSize::Small)
                        .color(Color::Placeholder),
                )
                .into_any_element()
        } else {
            div()
                .id("model-list")
                .max_h(px(300.))
                .overflow_y_scroll()
                .track_scroll(&picker.scroll)
                .p(px(4.))
                .children(rows)
                .into_any_element()
        };

        let current_level = self.thinking_level.clone().unwrap_or_default();
        gpuicn::theme::primitives::surface::popover(
            v_flex()
                .id("model-picker")
                .key_context(MODEL_PICKER_CONTEXT)
                .w(px(380.))
                .mb(px(6.))
                .occlude(),
            cx.ui_theme(),
        )
            .on_action(cx.listener(Self::confirm_model))
            .on_action(cx.listener(Self::dismiss_model_picker))
            .on_action(
                cx.listener(|this, _: &text_input::Up, _, cx| this.move_model_highlight(-1, cx)),
            )
            .on_action(
                cx.listener(|this, _: &text_input::Down, _, cx| this.move_model_highlight(1, cx)),
            )
            .on_mouse_down_out(
                cx.listener(|this, _, window, cx| this.close_model_picker(window, cx)),
            )
            .child(
                div()
                    .border_b_1()
                    .border_color(colors.border_variant)
                    .child(picker.filter.clone()),
            )
            .children(provider_pills)
            .child(body)
            .when(self.thinking_levels.len() > 1, |this| {
                this.child(
                    v_flex()
                        .gap(px(5.))
                        .px(px(10.))
                        .py(px(8.))
                        .border_t_1()
                        .border_color(colors.border_variant)
                        .child(
                            h_flex()
                                .w_full()
                                .gap(px(6.))
                                .child(
                                    Label::new(t!("chat-thinking-level"))
                                        .size(LabelSize::XSmall)
                                        .color(Color::Muted),
                                )
                                .child(div().flex_1())
                                .child(render_thinking_bars(
                                    self.thinking_level.as_deref(),
                                    &colors,
                                    cx,
                                )),
                        )
                        .child(
                            h_flex()
                                .w_full()
                                .p(px(2.))
                                .gap(px(2.))
                                .rounded(px(6.))
                                .bg(colors.panel_background)
                                .border_1()
                                .border_color(colors.border_variant)
                                .children(self.thinking_levels.iter().enumerate().map(
                                    |(position, level)| {
                                        let active = current_level == level.as_ref();
                                        let (_, tint) =
                                            thinking_intensity(Some(level.as_ref()), &colors);
                                        let level_click = level.clone();
                                        h_flex()
                                            .id(("thinking-level", position))
                                            .flex_1()
                                            .justify_center()
                                            .h(ui_px(22., cx))
                                            .px(px(5.))
                                            .rounded(px(4.))
                                            .cursor_pointer()
                                            .when(active, |this| {
                                                this.bg(tint.opacity(0.16))
                                                    .border_1()
                                                    .border_color(tint.opacity(0.4))
                                            })
                                            .hover(|style| style.bg(colors.element_hover))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.select_thinking_level(level_click.clone(), cx)
                                            }))
                                            .child(
                                                div()
                                                    .text_size(ui_px(11., cx))
                                                    .font_weight(if active {
                                                        FontWeight::SEMIBOLD
                                                    } else {
                                                        FontWeight::NORMAL
                                                    })
                                                    .text_color(if active {
                                                        tint
                                                    } else {
                                                        colors.text_muted
                                                    })
                                                    .child(level.clone()),
                                            )
                                    },
                                )),
                        ),
                )
            })
            .into_any_element()
    }

    fn render_model_chip(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let open = self.model_picker.is_some();
        let show_bars = self.thinking_level.is_some();
        let chip = h_flex()
            .id("model-chip")
            .gap(px(5.))
            .h(ui_px(22., cx))
            .px(px(6.))
            .min_w(px(0.))
            .rounded(px(5.))
            .cursor_pointer()
            .when(open, |this| this.bg(colors.ghost_element_selected))
            .hover(|style| style.bg(colors.ghost_element_hover))
            .active(|style| style.bg(colors.ghost_element_active))
            // Keep focus in the composer; the picker focuses its own filter.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_model_picker(&ToggleModelPicker, window, cx)
            }))
            .tooltip(Tooltip::with_keys(
                format!("{} — {}", t!("chat-change-model"), self.model_label()),
                "⌘⇧M",
            ))
            .when(self.switching_model, |this| {
                this.child(Spinner::new().size(IconSize::XSmall).color(Color::Accent))
            })
            .when(show_bars && !self.switching_model, |this| {
                this.child(render_thinking_bars(
                    self.thinking_level.as_deref(),
                    &colors,
                    cx,
                ))
            })
            .child(
                Label::new(self.compact_model_label())
                    .size(LabelSize::XSmall)
                    .color(Color::Muted)
                    .truncate(),
            )
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(IconSize::XSmall)
                    .color(Color::Placeholder),
            );

        let picker = self
            .model_picker
            .as_ref()
            .map(|picker| self.render_model_picker(picker, cx));
        div()
            .relative()
            .flex()
            .min_w(px(0.))
            .child(chip)
            .when_some(picker, |this, picker| {
                // Anchored at the chip's top-left corner, opening upwards.
                this.child(
                    div().absolute().top_0().left_0().child(
                        deferred(
                            anchored()
                                .anchor(Anchor::BottomLeft)
                                .snap_to_window_with_margin(px(8.))
                                .child(picker),
                        )
                        .with_priority(1),
                    ),
                )
            })
            .into_any_element()
    }

    // `render_composer` lives in `src/chat/composer.rs`.

    /// The messages that wait, above the message field.
    pub(super) fn render_queue(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.queue.is_empty() {
            return None;
        }
        let colors = cx.theme().colors.clone();
        let ready = matches!(self.connection, Connection::Ready(_));
        let title = if self.queue_held && !self.is_running() {
            t!("chat-queue-held", count = self.queue.len())
        } else {
            t!("chat-queued-header", count = self.queue.len())
        };
        let send = if self.running {
            t!("chat-queue-steer-now")
        } else {
            t!("chat-queue-send-now")
        };
        let button = |name: &str, id: u64, icon: IconName, tooltip: String| {
            IconButton::new(ElementId::Name(format!("queue-{name}:{id}").into()), icon)
                .size(ButtonSize::Compact)
                .icon_size(IconSize::XSmall)
                .tooltip(Tooltip::text(tooltip))
        };
        let rows = self.queue.iter().map(|message| {
            let id = message.id;
            h_flex()
                .gap(px(4.))
                .pl(px(8.))
                .pr(px(4.))
                .py(px(3.))
                .rounded(px(5.))
                .bg(colors.element_background)
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        Label::new(sessions::one_line(&message.draft.text, 200))
                            .size(LabelSize::Small)
                            .truncate(),
                    ),
                )
                .child(
                    button("send", id, IconName::ArrowUp, send.clone())
                        .disabled(!ready || self.preparing)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.send_from_queue(id, true, cx)),
                        ),
                )
                .child(
                    button("edit", id, IconName::Pencil, t!("chat-queue-edit")).on_click(
                        cx.listener(move |this, _, window, cx| this.edit_queued(id, window, cx)),
                    ),
                )
                .child(
                    button("remove", id, IconName::Close, t!("chat-queue-remove"))
                        .on_click(cx.listener(move |this, _, _, cx| this.remove_queued(id, cx))),
                )
        });
        Some(
            v_flex()
                .id("message-queue")
                .w_full()
                .max_h(ui_px(180., cx))
                .overflow_y_scroll()
                .gap(px(4.))
                .p(px(6.))
                .rounded(px(8.))
                .border_1()
                .border_color(colors.border_variant)
                .child(
                    div().px(px(2.)).child(
                        Label::new(title)
                            .size(LabelSize::XSmall)
                            .color(Color::Muted),
                    ),
                )
                .children(rows)
                .into_any_element(),
        )
    }

}

impl Focusable for ChatView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((item_ix, share)) = self.reveal_within.take() {
            let list = self.list_state.clone();
            window.on_next_frame(move |window, _| {
                if let Some(bounds) = list.bounds_for_item(item_ix) {
                    let offset = (bounds.size.height * share - px(80.)).max(px(0.));
                    list.scroll_to(gpui::ListOffset {
                        item_ix,
                        offset_in_item: offset,
                    });
                    window.refresh();
                }
            });
            window.request_animation_frame();
        }
        self.find_before_render(window, cx);
        self.focus_pending_dialog(window, cx);
        let checkpoint_open = self.checkpoint_restore.is_some();
        if checkpoint_open != self.checkpoint_dialog_handle.is_open() {
            if checkpoint_open {
                self.checkpoint_dialog_handle.open(window, cx);
            } else {
                self.checkpoint_dialog_handle.close(window, cx);
            }
        }
        let annotation_open = self.quick_annotation.is_some();
        if annotation_open != self.annotation_dialog_handle.is_open() {
            if annotation_open {
                self.annotation_dialog_handle.open(window, cx);
            } else {
                self.annotation_dialog_handle.close(window, cx);
            }
        }
        self.focus_pending_quick_annotation(window, cx);
        self.focus_new_prompt(window, cx);
        if std::mem::take(&mut self.focus_composer) {
            let fh = self.composer_focus_handle(cx);
            window.focus(&fh, cx);
        }
        self.sync_plugin_view_focus(window, cx);
        let colors = cx.theme().colors.clone();
        let is_landing = self.is_empty_landing();
        let composer_el = self.render_composer(window, cx);
        let main_content: AnyElement = if is_landing {
            v_flex()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .justify_center()
                .items_center()
                .child(self.render_landing_hero(cx))
                .child(composer_el)
                .into_any_element()
        } else {
            let body: AnyElement = if self.rows.is_empty() {
                let content = match &self.connection {
                    Connection::Ready(_) if self.loading_history => v_flex()
                        .items_center()
                        .gap(px(10.))
                        .child(Spinner::new().size(IconSize::Large).color(Color::Muted))
                        .child(LoadingLabel::new(t!("chat-loading-session-history"))),
                    Connection::Ready(_) if self.promoting_worktree => v_flex()
                        .items_center()
                        .gap(px(10.))
                        .child(Spinner::new().size(IconSize::Large).color(Color::Accent))
                        .child(LoadingLabel::new(t!("context-worktree-promoting"))),
                    Connection::Ready(_) if self.role != ChatRole::Main => {
                        use gpuicn::empty::{
                            Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant,
                            EmptyTitle,
                        };
                        v_flex().child(
                            Empty::new().header(
                                EmptyHeader::new()
                                    .media(
                                        EmptyMedia::new()
                                            .with_variant(EmptyMediaVariant::Icon)
                                            .child(
                                                Icon::new(IconName::Sparkle)
                                                    .size(IconSize::Medium)
                                                    .color(Color::Accent),
                                            ),
                                    )
                                    .title(EmptyTitle::new().child(t!("panel-sidecar")))
                                    .description(
                                        EmptyDescription::new().child(t!("sidecar-empty-hint")),
                                    ),
                            ),
                        )
                    }
                    _ => v_flex(),
                };
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(content)
                    .into_any_element()
            } else {
                let jump_to_latest = self.render_jump_to_latest(window, cx);
                let minimap = (self.role == ChatRole::Main)
                    .then(|| self.render_turn_minimap(window, cx))
                    .flatten();
                let width_cell = self.transcript_pane_width.clone();
                let width_probe = gpui::canvas(
                    move |bounds, _, _| {
                        width_cell.set(f32::from(bounds.size.width));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(0.));
                let fade_bg = colors.editor_background;
                let fade_sample = gpuicn::theme::presence(
                    "chat-bottom-fade-presence",
                    self.distance_from_bottom() > px(2.),
                    window,
                    cx,
                );
                let bottom_fade = fade_sample.should_render().then(|| {
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(ui_px(32., cx))
                        .opacity(fade_sample.progress)
                        .bg(gpui::linear_gradient(
                            180.,
                            gpui::linear_color_stop(fade_bg.opacity(0.), 0.),
                            gpui::linear_color_stop(fade_bg, 1.),
                        ))
                });
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(width_probe)
                    .child(
                        list(
                            self.list_state.clone(),
                            cx.processor(|this, index, window, cx| {
                                this.render_display_item(index, window, cx)
                            }),
                        )
                        .size_full(),
                    )
                    .children(bottom_fade)
                    .child(Scrollbar::new("chat-scrollbar", self.list_state.clone()))
                    .children(minimap)
                    .children(self.render_find_bar(cx))
                    .children(jump_to_latest)
                    .when(self.selection.read(cx).markdown_menu().is_some(), |this| {
                        // Keep trackpad momentum from moving the row behind the open menu.
                        this.child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .on_scroll(|_, _, cx| cx.stop_propagation()),
                        )
                    })
                    .into_any_element()
            };
            v_flex()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .child(body)
                .child(composer_el)
                .into_any_element()
        };

        // Spinners and loading labels only move while pi is busy.
        let animating = self.running
            || self.pending_prompt
            || self.promoting_worktree
            || self.running_bash.is_some()
            || self.loading_history
            || self.switching_model
            || self.compacting
            || self.navigating.is_some()
            || self.forking.is_some()
            || self.tree.as_ref().is_some_and(|view| view.lines.is_none())
            || self.mention_loading_visible(cx)
            || self.github_ref_loading_visible(cx);
        self.animation.set_active(animating, cx);
        // The picker scrolled to its highlight during this render's layout.
        if let Some(picker) = &mut self.model_picker {
            picker.scroll_to_highlight = false;
        }

        if let Some(view) = &mut self.tree
            && view.scroll_to_selected
        {
            view.scroll.scroll_to_item(view.selected);
            view.scroll_to_selected = false;
        }
        let tree_overlay = self.tree.as_ref().map(|view| self.render_tree(view, cx));
        let log_overlay = self.render_log_viewer(cx);
        let checkpoint_overlay = self.render_checkpoint_restore_overlay(window, cx);
        let lightbox_overlay = self.render_lightbox(window, cx);
        let selection_bar = self.render_selection_floating_bar(cx);
        let quick_annotation_overlay = self.render_quick_annotation_overlay(window, cx);

        let key_context = if self.dialog_takes_keys() {
            format!("{KEY_CONTEXT} {}", dialog::DIALOG_CONTEXT)
        } else {
            KEY_CONTEXT.to_string()
        };
        v_flex()
            .relative()
            .key_context(key_context.as_str())
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::dialog_up))
            .on_action(cx.listener(Self::dialog_down))
            .on_action(cx.listener(Self::dialog_confirm))
            .on_action(cx.listener(Self::release_plugin_view))
            .on_key_down(cx.listener(|this, event, window, cx| {
                if this.handle_permission_quick_key(event, window, cx) {
                    cx.stop_propagation();
                    return;
                }
                // Only while the card has the keys, not while typing in the composer.
                if this.focus_handle.is_focused(window) {
                    this.dialog_key_down(event, cx);
                }
            }))
            .on_action(cx.listener(Self::toggle_tree_action))
            .on_action(cx.listener(Self::compact))
            .on_action(cx.listener(Self::tree_up))
            .on_action(cx.listener(Self::tree_down))
            .on_action(cx.listener(Self::tree_first))
            .on_action(cx.listener(Self::tree_last))
            .on_action(cx.listener(Self::tree_previous_branch))
            .on_action(cx.listener(Self::tree_next_branch))
            .on_action(cx.listener(Self::tree_go))
            .on_action(cx.listener(Self::tree_go_with_summary))
            .on_action(cx.listener(Self::tree_fork))
            .on_action(cx.listener(Self::tree_close))
            .on_action(cx.listener(Self::log_close))
            .on_action(cx.listener(Self::slash_up))
            .on_action(cx.listener(Self::slash_down))
            .on_action(cx.listener(Self::slash_complete))
            .on_action(cx.listener(Self::slash_dismiss))
            .on_action(cx.listener(Self::history_up))
            .on_action(cx.listener(Self::history_down))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::submit_mod))
            .on_action(cx.listener(Self::submit_follow_up))
            .on_action(cx.listener(Self::queue_message))
            .on_action(cx.listener(Self::cancel_run))
            .on_action(cx.listener(Self::pause_run))
            .on_action(cx.listener(Self::force_abort))
            .on_action(cx.listener(Self::toggle_permission_picker))
            .on_action(cx.listener(Self::approve_once_shortcut))
            .on_action(cx.listener(Self::approve_session_shortcut))
            .on_action(cx.listener(Self::reject_permission_shortcut))
            .on_action(cx.listener(Self::toggle_model_picker))
            .on_action(cx.listener(Self::copy_selection))
            .on_action(cx.listener(Self::open_find))
            .on_action(
                cx.listener(|this, _: &FindNext, _, cx| this.find_step(find::Step::Next, cx)),
            )
            .on_action(
                cx.listener(|this, _: &FindPrevious, _, cx| {
                    this.find_step(find::Step::Previous, cx)
                }),
            )
            .size_full()
            .bg(colors.editor_background)
            .text_color(colors.text)
            // "Message size", which the interface scale leaves alone. Your
            // own messages inherit it; an answer's markdown sets the same
            // size itself, and interface text here has sizes of its own.
            .text_size(px(crate::settings::Settings::get(cx).agent_font_size))
            .line_height(px(crate::settings::Settings::get(cx).agent_line_height()))
            .children(self.render_sidecar_header(cx))
            .children(self.render_connection_banner(cx))
            .child(main_content)
            .children(tree_overlay)
            .children(log_overlay)
            .child(checkpoint_overlay)
            .children(lightbox_overlay)
            .children(selection_bar)
            .child(quick_annotation_overlay)
    }
}

async fn pump_events(
    this: WeakEntity<ChatView>,
    mut receiver: mpsc::Receiver<JsonlMessage>,
    cx: &mut AsyncApp,
) {
    while let Some(first) = receiver.next().await {
        let mut batch = vec![first];
        while batch.len() < MAX_RECORDS_PER_UPDATE {
            match receiver.try_recv() {
                Ok(message) => batch.push(message),
                Err(_) => break,
            }
        }
        if this
            .update(cx, |this, cx| this.apply_batch(batch, cx))
            .is_err()
        {
            return;
        }
    }
}

/// Trims verbose plan/billing metadata from a model display name for the
/// compact composer chip (e.g. `deepseek-v4.1-flash-1214 0.6x · Ark Agent Plan`
/// -> `deepseek-v4.1-flash-1214`).
fn compact_model_name(raw: &str) -> String {
    let head = raw.split(" · ").next().unwrap_or(raw).trim();
    let head = head.split(" | ").next().unwrap_or(head).trim();
    // Strip trailing pricing multiplier token like `0.6x`, `1x`, `2.5x`.
    let cleaned = match head.rsplit_once(' ') {
        Some((prefix, tail))
            if tail.ends_with('x')
                && tail.len() >= 2
                && tail[..tail.len() - 1]
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '.') =>
        {
            prefix.trim_end()
        }
        _ => head,
    };
    if cleaned.is_empty() {
        raw.trim().to_string()
    } else {
        cleaned.to_string()
    }
}

/// Maps a thinking/effort level name to a 0..=4 bar count and restrained
/// accent tint (avoiding red so high effort never clashes with permission risk
/// or error indicators).
fn thinking_intensity(level: Option<&str>, colors: &crate::ui::ThemeColors) -> (u8, gpui::Hsla) {
    match level
        .map(str::trim)
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "" | "off" | "none" => (0, colors.text_muted),
        "minimal" | "low" => (1, colors.text_muted),
        "medium" | "med" => (2, colors.text_accent.opacity(0.72)),
        "high" => (3, colors.text_accent.opacity(0.88)),
        "xhigh" | "max" | "ultra" => (4, colors.text_accent),
        _ => (2, colors.text_accent.opacity(0.72)),
    }
}

/// Scans a compact single-line preview string (e.g. collapsed `Thought` or
/// `WorkGroup` title/subtitle) for backtick-wrapped or bare file references,
/// returning `(byte_range, display_text, icon_stem)` in source order.
fn preview_file_ref_spans(text: &str) -> Vec<(std::ops::Range<usize>, &str, &'static str)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if let Some(rel_tick) = text[cursor..].find('`') {
            let tick_start = cursor + rel_tick;
            if tick_start > cursor {
                for (r, _, stem) in markdown::find_inline_file_refs_in_prose(&text[cursor..tick_start]) {
                    let abs = (cursor + r.start)..(cursor + r.end);
                    out.push((abs.clone(), &text[abs], stem));
                }
            }
            if let Some(close_rel) = text[tick_start + 1..].find('`') {
                let inner_start = tick_start + 1;
                let inner_end = inner_start + close_rel;
                let inner = &text[inner_start..inner_end];
                if crate::ui::file_icon::looks_like_file_ref(inner) {
                    let stem = crate::ui::file_icon::icon_name_for_path(inner);
                    out.push((tick_start..inner_end + 1, inner.trim(), stem));
                }
                cursor = inner_end + 1;
                continue;
            }
            cursor = tick_start + 1;
            continue;
        }
        for (r, _, stem) in markdown::find_inline_file_refs_in_prose(&text[cursor..]) {
            let abs = (cursor + r.start)..(cursor + r.end);
            out.push((abs.clone(), &text[abs], stem));
        }
        break;
    }
    out
}

fn first_inline_file_icon(text: &str) -> Option<&'static str> {
    preview_file_ref_spans(text).first().map(|&(_, _, stem)| stem)
}

/// Renders a single-line header/preview string with inline `FileTypeIcon`
/// glyphs directly in front of any referenced file names while letting the
/// enclosing row handle click-to-toggle without swallowing pointer events.
fn render_inline_file_preview(text: &str, color: Color, weight: FontWeight) -> AnyElement {
    let refs = preview_file_ref_spans(text);
    if refs.is_empty() {
        return Label::new(text.to_string())
            .size(LabelSize::Small)
            .color(color)
            .weight(weight)
            .truncate()
            .into_any_element();
    }
    let mut row = h_flex().gap(px(3.)).min_w(px(0.)).overflow_hidden();
    let mut cursor = 0;
    for (idx, (range, display, stem)) in refs.iter().enumerate() {
        if range.start > cursor {
            let chunk = text[cursor..range.start].trim_matches(' ');
            if !chunk.is_empty() {
                row = row.child(
                    div().flex_none().child(
                        Label::new(chunk.to_string())
                            .size(LabelSize::Small)
                            .color(color)
                            .weight(weight),
                    ),
                );
            }
        }
        let is_last_token = idx + 1 == refs.len() && text[range.end..].trim().is_empty();
        let file_chip = h_flex()
            .gap(px(3.))
            .min_w(px(0.))
            .when(!is_last_token, |this| this.flex_none())
            .child(FileTypeIcon::from_stem(*stem).size(IconSize::XSmall))
            .child(
                div().min_w(px(0.)).child(
                    Label::new((*display).to_string())
                        .size(LabelSize::Small)
                        .color(color)
                        .weight(weight)
                        .truncate(),
                ),
            );
        row = row.child(file_chip);
        cursor = range.end;
    }
    if cursor < text.len() {
        let tail = text[cursor..].trim_start_matches(' ');
        if !tail.is_empty() {
            row = row.child(
                div().min_w(px(0.)).overflow_hidden().child(
                    Label::new(tail.to_string())
                        .size(LabelSize::Small)
                        .color(color)
                        .weight(weight)
                        .truncate(),
                ),
            );
        }
    }
    row.into_any_element()
}

/// Pie-style tinted 22px rounded square icon badge for folded work-group headers.
fn render_focus_badge(
    icon: narrator::FocusIcon,
    live: bool,
    failed: bool,
    colors: &crate::ui::ThemeColors,
    cx: &App,
) -> AnyElement {
    let icon_name = match icon {
        narrator::FocusIcon::Thinking => IconName::Lightbulb,
        narrator::FocusIcon::Edit => IconName::Pencil,
        narrator::FocusIcon::Read => IconName::File,
        narrator::FocusIcon::Command | narrator::FocusIcon::Script => IconName::Terminal,
        narrator::FocusIcon::Search => IconName::Search,
        narrator::FocusIcon::Tool => IconName::Tool,
    };
    let (bg, border, icon_color) = if failed {
        (
            colors.error.opacity(0.10),
            colors.error.opacity(0.32),
            Color::Error,
        )
    } else {
        match icon {
            narrator::FocusIcon::Thinking => (
                colors.warning.opacity(if live { 0.14 } else { 0.09 }),
                colors.warning.opacity(if live { 0.42 } else { 0.28 }),
                Color::Warning,
            ),
            narrator::FocusIcon::Edit | narrator::FocusIcon::Search => (
                colors.info.opacity(if live { 0.14 } else { 0.08 }),
                colors.info.opacity(if live { 0.36 } else { 0.24 }),
                Color::Accent,
            ),
            narrator::FocusIcon::Command
            | narrator::FocusIcon::Script
            | narrator::FocusIcon::Read
            | narrator::FocusIcon::Tool => (
                colors.element_background,
                if live {
                    colors.border_focused.opacity(0.45)
                } else {
                    colors.border_variant
                },
                Color::Muted,
            ),
        }
    };

    h_flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(ui_px(22., cx))
        .h(ui_px(22., cx))
        .rounded(px(6.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .child(Icon::new(icon_name).size(IconSize::XSmall).color(icon_color))
        .into_any_element()
}

/// 4-bar ascending cognitive intensity indicator (`▁▃▅▇`) matching Pie's Effort bars.
fn render_thinking_bars(
    level: Option<&str>,
    colors: &crate::ui::ThemeColors,
    cx: &App,
) -> AnyElement {
    let (active_bars, tint) = thinking_intensity(level, colors);
    let heights = [4., 6., 8., 10.];
    h_flex()
        .items_end()
        .gap(px(1.5))
        .h(ui_px(11., cx))
        .children(heights.into_iter().enumerate().map(|(idx, height)| {
            let filled = (idx as u8) < active_bars;
            div()
                .w(px(2.5))
                .h(ui_px(height, cx))
                .rounded(px(1.))
                .bg(if filled {
                    tint
                } else {
                    colors.border
                })
        }))
        .into_any_element()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|age| age.as_millis() as i64)
        .unwrap_or_default()
}

/// Local time of a Unix ms timestamp: "14:05" today, "12 Nov 14:05" on other
/// days (with the year when it is not this one); `full` always gives the
/// date with seconds.
fn format_time(at: i64, full: bool) -> String {
    let at = crate::platform::local_time(at);
    let today = crate::platform::local_time(now_ms());
    let time = format!("{:02}:{:02}", at.hour, at.minute);
    let (day, month, year) = (at.day, at.month.clamp(1, 12), at.year.to_string());
    if full {
        let time = format!("{time}:{:02}", at.second);
        return t!(
            "time-full",
            day = day,
            month = month,
            year = year,
            time = time
        );
    }
    if (at.year, at.month, at.day) == (today.year, today.month, today.day) {
        time
    } else if at.year == today.year {
        t!("time-this-year", day = day, month = month, time = time)
    } else {
        t!(
            "time-other-year",
            day = day,
            month = month,
            year = year,
            time = time
        )
    }
}

/// Rebuilds rows from `get_messages`. Tool calls come from the assistant's
/// `toolCall` blocks and are completed by the matching `toolResult` message,
/// the same shape the live stream produces from `tool_execution_*` events.
/// The rows of a session and the row of each tool call.
fn history_rows(
    messages: &[Value],
    link_rules: &[SessionLinkRule],
    workspace: &Path,
) -> (Vec<Row>, HashMap<String, usize>) {
    let mut rows = Vec::new();
    let mut tool_rows = HashMap::new();
    for message in messages {
        match message["role"].as_str().unwrap_or_default() {
            "user" => {
                let text = sessions::message_text(message);
                rows.push(Row::User {
                    at: message["timestamp"].as_i64(),
                    // Not the paths a skill's instructions mention.
                    images: Picture::of_message(
                        &message["content"],
                        sessions::split_skill_blocks(&text).1,
                    ),
                    text: SharedString::from(text),
                    steering: false,
                })
            }
            "assistant" => {
                let parsed = parse_assistant_message(message);
                let error = stop_error(message);
                let at = message["timestamp"].as_i64();
                let metrics =
                    AnswerMetrics::from_message(message, !parsed.thinking.is_empty(), None);
                let mut unattached_metrics = metrics;
                if !parsed.commentary_prelude.is_empty() {
                    unattached_metrics = None;
                    let has_tail = !parsed.text.is_empty() || error.is_some();
                    rows.push(Row::Assistant {
                        at,
                        text: parsed.commentary_prelude,
                        thinking: parsed.thinking,
                        streaming: false,
                        error: None,
                        thought_overrides: BTreeMap::new(),
                        speed: if has_tail { None } else { metrics },
                        phase: Some(AssistantPhase::Commentary),
                        has_sibling_tool_call: parsed.has_sibling_tool_call,
                        stop_reason: parsed.stop_reason,
                        split_prelude: true,
                    });
                    if has_tail {
                        rows.push(Row::Assistant {
                            at,
                            text: parsed.text,
                            thinking: Vec::new(),
                            streaming: false,
                            error,
                            thought_overrides: BTreeMap::new(),
                            speed: metrics,
                            phase: parsed.phase,
                            has_sibling_tool_call: parsed.has_sibling_tool_call,
                            stop_reason: parsed.stop_reason,
                            split_prelude: false,
                        });
                    }
                } else if !parsed.text.is_empty() || !parsed.thinking.is_empty() || error.is_some()
                {
                    unattached_metrics = None;
                    rows.push(Row::Assistant {
                        at,
                        text: parsed.text,
                        thinking: parsed.thinking,
                        streaming: false,
                        error,
                        thought_overrides: BTreeMap::new(),
                        speed: metrics,
                        phase: parsed.phase,
                        has_sibling_tool_call: parsed.has_sibling_tool_call,
                        stop_reason: parsed.stop_reason,
                        split_prelude: false,
                    });
                }
                for block in message["content"].as_array().into_iter().flatten() {
                    if !matches!(block["type"].as_str(), Some("toolCall" | "tool_call")) {
                        continue;
                    }
                    let name = block["name"].as_str().unwrap_or("tool").to_string();
                    rows.push(Row::Tool {
                        links: session_links::collect(
                            link_rules,
                            &name,
                            &block["arguments"],
                            &Value::Null,
                            workspace,
                        ),
                        file: FileTarget::from_tool(&name, &block["arguments"]),
                        call: ToolCall::new(&name, &block["arguments"]),
                        detail: tool_detail_for(&name, &block["arguments"]),
                        name,
                        status: ToolStatus::Running,
                        output: String::new(),
                        images: Vec::new(),
                        expanded: None,
                        view: None,
                        log: Box::new(ToolLog::default()),
                        diff_stats: None,
                        codemode_details: None,
                        assistant_speed: unattached_metrics.take(),
                    });
                    if let Some(id) = block["id"].as_str() {
                        tool_rows.insert(id.to_string(), rows.len() - 1);
                    }
                }
            }
            "toolResult" => {
                let index = message["toolCallId"]
                    .as_str()
                    .and_then(|id| tool_rows.get(id).copied());
                if let Some(index) = index
                    && let Some(Row::Tool {
                        name,
                        file,
                        status,
                        output,
                        images,
                        log,
                        links,
                        diff_stats,
                        codemode_details,
                        ..
                    }) = rows.get_mut(index)
                {
                    for link in session_links::collect(
                        link_rules,
                        name,
                        &Value::Null,
                        &message["details"],
                        workspace,
                    ) {
                        if !links.contains(&link) {
                            links.push(link);
                        }
                    }
                    if let Some(file) = file {
                        file.set_changed_line(&message["details"]);
                    }
                    let text = tool_result_text(name, message);
                    if let Some(stats) =
                        codemode::extract_diff_stats(name, &text, &message["details"])
                    {
                        *diff_stats = Some(stats);
                    }
                    if codemode::is_codemode(name) {
                        *codemode_details = codemode::parse_codemode_details(message).map(Box::new);
                    }
                    *output = if is_shell(name) {
                        tail_lines(&text)
                    } else {
                        preview_lines(&text)
                    };
                    log.text = Arc::from(text);
                    if let Some(ms) = message["durationMs"].as_u64() {
                        log.duration_ms = Some(ms);
                    }
                    log.file = message["details"]["fullOutputPath"]
                        .as_str()
                        .map(|file| remote_path::beside(workspace, file));
                    *images = Picture::from_content(&message["content"]);
                    *status = if message["isError"].as_bool() == Some(true) {
                        ToolStatus::Failed
                    } else {
                        ToolStatus::Done
                    };
                }
            }
            "bashExecution" => {
                let text = message["output"].as_str().unwrap_or_default();
                rows.push(Row::Tool {
                    name: "bash (manual)".to_string(),
                    detail: tool_detail(&json!({ "command": message["command"] })),
                    call: ToolCall::new("bash", &json!({ "command": message["command"] })),
                    file: None,
                    status: if message["exitCode"].as_i64() == Some(0) {
                        ToolStatus::Done
                    } else {
                        ToolStatus::Failed
                    },
                    output: tail_lines(text),
                    images: Vec::new(),
                    expanded: None,
                    view: None,
                    log: Box::new(ToolLog {
                        text: Arc::from(text),
                        file: message["fullOutputPath"]
                            .as_str()
                            .map(|file| remote_path::beside(workspace, file)),
                        ..ToolLog::default()
                    }),
                    links: Vec::new(),
                    diff_stats: None,
                    codemode_details: None,
                    assistant_speed: None,
                })
            }
            "compactionSummary" => rows.push(Row::Summary {
                kind: SummaryKind::Compaction,
                state: SummaryState::Done,
                summary: message["summary"].as_str().unwrap_or_default().to_string(),
                tokens_before: message["tokensBefore"].as_u64(),
                tokens_after: None,
                expanded: false,
            }),
            "branchSummary" => rows.push(Row::Summary {
                kind: SummaryKind::Branch,
                state: SummaryState::Done,
                summary: message["summary"].as_str().unwrap_or_default().to_string(),
                tokens_before: None,
                tokens_after: None,
                expanded: false,
            }),
            "custom" if message["display"].as_bool() == Some(true) => rows.push(Row::Notice {
                tone: Tone::Info,
                text: sessions::message_text(message),
            }),
            _ => {}
        }
    }
    // `apply_held` knows better about a pi that is at work.
    interrupt_tools(&mut rows);
    (rows, tool_rows)
}

/// Marks the calls that will never get a result: they must not look as if they
/// still ran. Returns the rows that changed.
fn interrupt_tools(rows: &mut [Row]) -> Vec<usize> {
    let mut changed = Vec::new();
    for (index, row) in rows.iter_mut().enumerate() {
        if let Row::Tool { status, .. } = row
            && *status == ToolStatus::Running
        {
            *status = ToolStatus::Failed;
            changed.push(index);
        }
    }
    changed
}

fn tool_icon(name: &str) -> IconName {
    match name {
        "bash" | "bash (manual)" => IconName::Terminal,
        "read" | "write" | "edit" | "ls" | "find" | "grep" => IconName::File,
        _ => IconName::Tool,
    }
}

fn stop_error(message: &Value) -> Option<String> {
    match message["stopReason"].as_str() {
        Some("error") => Some(
            message["errorMessage"]
                .as_str()
                .map_or_else(|| t!("chat-provider-error"), str::to_string),
        ),
        Some("aborted") => Some(t!("chat-response-interrupted")),
        _ => None,
    }
}

struct ParsedAssistantMessage {
    /// Commentary text blocks split ahead of an explicit `final_answer` block
    /// inside the same assistant message.
    commentary_prelude: String,
    text: String,
    thinking: Vec<String>,
    phase: Option<AssistantPhase>,
    has_sibling_tool_call: bool,
    stop_reason: Option<StopReason>,
}

fn parse_phase_str(raw: &str) -> Option<AssistantPhase> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "commentary" => Some(AssistantPhase::Commentary),
        "final_answer" | "finalanswer" => Some(AssistantPhase::FinalAnswer),
        _ => None,
    }
}

pub(super) fn parse_block_phase(block: &Value) -> Option<AssistantPhase> {
    if let Some(phase) = block["phase"].as_str().and_then(parse_phase_str) {
        return Some(phase);
    }
    let sig = block
        .get("textSignature")
        .or_else(|| block.get("text_signature"))?;
    if let Some(phase) = sig["phase"].as_str().and_then(parse_phase_str) {
        return Some(phase);
    }
    let raw = sig.as_str()?.trim();
    if !raw.starts_with('{') || !raw.contains("phase") {
        return None;
    }
    let parsed: Value = serde_json::from_str(raw).ok()?;
    parsed["phase"].as_str().and_then(parse_phase_str)
}

pub(super) fn parse_stop_reason(message: &Value) -> Option<StopReason> {
    let raw = message["stopReason"]
        .as_str()
        .or_else(|| message["stop_reason"].as_str())?
        .trim();
    if raw.is_empty() {
        return None;
    }
    Some(match raw.to_ascii_lowercase().as_str() {
        "stop" | "end_turn" | "end" | "stop_sequence" | "length" | "max_tokens" => {
            StopReason::Stop
        }
        "tooluse" | "tool_use" | "tool_calls" | "function_call" => StopReason::ToolUse,
        "error" => StopReason::Error,
        "aborted" => StopReason::Aborted,
        _ => StopReason::Other,
    })
}

pub(super) fn message_has_tool_call(message: &Value) -> bool {
    message["content"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|block| matches!(block["type"].as_str(), Some("toolCall" | "tool_call")))
}

fn parse_assistant_message(message: &Value) -> ParsedAssistantMessage {
    let stop_reason = parse_stop_reason(message);
    let has_sibling_tool_call = message_has_tool_call(message);

    if let Some(text) = message["content"].as_str() {
        return ParsedAssistantMessage {
            commentary_prelude: String::new(),
            text: text.to_string(),
            thinking: Vec::new(),
            phase: None,
            has_sibling_tool_call,
            stop_reason,
        };
    }

    let mut thinking = Vec::new();
    let mut text_blocks: Vec<(&str, Option<AssistantPhase>)> = Vec::new();
    for block in message["content"].as_array().into_iter().flatten() {
        match block["type"].as_str() {
            Some("text") => {
                if let Some(text) = block["text"].as_str() {
                    text_blocks.push((text, parse_block_phase(block)));
                }
            }
            Some("thinking") => thinking.extend(
                block["thinking"]
                    .as_str()
                    .filter(|thought| !thought.trim().is_empty())
                    .map(str::to_string),
            ),
            _ => {}
        }
    }

    let mut commentary = Vec::new();
    let mut final_or_unphased = Vec::new();
    let mut has_explicit_final = false;
    let mut has_unphased = false;
    for &(text, phase) in &text_blocks {
        if text.trim().is_empty() {
            continue;
        }
        match phase {
            Some(AssistantPhase::Commentary) => commentary.push(text),
            Some(AssistantPhase::FinalAnswer) => {
                has_explicit_final = true;
                final_or_unphased.push(text);
            }
            None => {
                has_unphased = true;
                final_or_unphased.push(text);
            }
        }
    }

    if !has_sibling_tool_call
        && !commentary.is_empty()
        && (has_explicit_final
            || (!final_or_unphased.is_empty() && stop_reason == Some(StopReason::Stop)))
    {
        return ParsedAssistantMessage {
            commentary_prelude: commentary.join("\n\n"),
            text: final_or_unphased.join("\n\n"),
            thinking,
            phase: Some(AssistantPhase::FinalAnswer),
            has_sibling_tool_call,
            stop_reason,
        };
    }

    let text = text_blocks
        .iter()
        .map(|&(text, _)| text)
        .collect::<Vec<_>>()
        .join("\n\n");
    let phase = if has_explicit_final {
        Some(AssistantPhase::FinalAnswer)
    } else if !commentary.is_empty() && !has_unphased {
        Some(AssistantPhase::Commentary)
    } else {
        None
    };

    ParsedAssistantMessage {
        commentary_prelude: String::new(),
        text,
        thinking,
        phase,
        has_sibling_tool_call,
        stop_reason,
    }
}

/// Text and thinking blocks of an assistant message.
#[cfg(test)]
fn assistant_blocks(message: &Value) -> (String, Vec<String>) {
    if let Some(text) = message["content"].as_str() {
        return (text.to_string(), Vec::new());
    }
    let mut text = Vec::new();
    let mut thinking = Vec::new();
    for block in message["content"].as_array().into_iter().flatten() {
        match block["type"].as_str() {
            Some("text") => text.extend(block["text"].as_str()),
            Some("thinking") => thinking.extend(
                block["thinking"]
                    .as_str()
                    .filter(|thought| !thought.trim().is_empty())
                    .map(str::to_string),
            ),
            _ => {}
        }
    }
    (text.join("\n\n"), thinking)
}

struct Thought {
    /// From a `**Heading**` line; untitled thoughts preview their first line.
    title: Option<String>,
    body: String,
}

impl Thought {
    fn preview(&self, live: bool) -> String {
        if let Some(title) = &self.title {
            return title.clone();
        }
        let extracted = if live {
            narrator::latest_thinking_focus(&self.body, 78)
        } else {
            narrator::settled_thinking_focus([self.body.as_str()], 78)
        };
        extracted.unwrap_or_else(|| sessions::one_line(&self.body, 120))
    }

    /// Worth a disclosure button: there is more text than the one-line preview.
    fn is_expandable(&self) -> bool {
        if self.title.is_some() {
            !self.body.is_empty()
        } else {
            self.body
                .lines()
                .filter(|line| !line.trim().is_empty())
                .count()
                > 1
                || self.body.chars().count() > 90
        }
    }
}

fn cached_answer<'a>(
    cache: &'a mut HashMap<usize, (u64, markdown::Document)>,
    index: usize,
    text: &str,
    streaming: bool,
) -> &'a markdown::Document {
    let hash = text_hash(text) ^ if streaming { 0x9e37_79b9_7f4a_7c15 } else { 0 };
    let build = || {
        if streaming {
            markdown::Document::new_streaming(text)
        } else {
            markdown::Document::new(text)
        }
    };
    let entry = cache.entry(index).or_insert_with(|| (hash, build()));
    if entry.0 != hash {
        *entry = (hash, build());
    }
    &entry.1
}

fn text_hash(text: &str) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// What a disclosure button opens.
#[derive(Clone, Copy)]
enum Disclosed {
    /// The call and its output.
    Details,
    Output,
    Summary,
}

/// A small chevron button that opens or closes a detail section.
fn disclosure_button(
    id: impl Into<ElementId>,
    open: bool,
    what: Disclosed,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> IconButton {
    IconButton::new(
        id,
        if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        },
    )
    .size(ButtonSize::Compact)
    .icon_size(IconSize::XSmall)
    .tooltip(Tooltip::text(match (what, open) {
        (Disclosed::Details, true) => t!("chat-hide-details"),
        (Disclosed::Details, false) => t!("chat-show-details"),
        (Disclosed::Output, true) => t!("chat-hide-output"),
        (Disclosed::Output, false) => t!("chat-show-output"),
        (Disclosed::Summary, true) => t!("chat-hide-summary"),
        (Disclosed::Summary, false) => t!("chat-show-summary"),
    }))
    .on_click(on_click)
}

/// Splits thinking into separate thoughts: every block is a thought, and
/// inside a block a line that is entirely `**Title**` starts a new one (the
/// format reasoning summaries use). Untitled thoughts take their first line.
fn split_thoughts(blocks: &[String]) -> Vec<Thought> {
    let mut thoughts = Vec::new();
    for block in blocks {
        let mut current: Option<Thought> = None;
        for line in block.lines() {
            let trimmed = line.trim();
            let heading = trimmed
                .strip_prefix("**")
                .and_then(|rest| rest.strip_suffix("**"))
                .filter(|title| !title.is_empty() && !title.contains("**"));
            if let Some(title) = heading {
                thoughts.extend(current.take());
                current = Some(Thought {
                    title: Some(title.trim().to_string()),
                    body: String::new(),
                });
            } else {
                let thought = current.get_or_insert_with(|| Thought {
                    title: None,
                    body: String::new(),
                });
                thought.body.push_str(line);
                thought.body.push('\n');
            }
        }
        thoughts.extend(current.take());
    }
    thoughts
        .into_iter()
        .filter_map(|mut thought| {
            thought.body = thought.body.trim().to_string();
            (thought.title.is_some() || !thought.body.is_empty()).then_some(thought)
        })
        .collect()
}

/// `200000` → `200K`, `1000000` → `1M`.
/// "850", "128k", "7.9M", "155M".
fn format_tokens(tokens: u64) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..1_000_000 => format!("{}k", tokens / 1_000),
        1_000_000..10_000_000 => {
            let tenths = tokens / 100_000;
            if tenths.is_multiple_of(10) {
                format!("{}M", tenths / 10)
            } else {
                format!("{}.{}M", tenths / 10, tenths % 10)
            }
        }
        _ => format!("{}M", tokens / 1_000_000),
    }
}

fn content_text(result: &Value) -> String {
    if let Some(text) = result.as_str() {
        return text.to_string();
    }
    result["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Text shown for a tool call result: includes `details.diff` (or `details.patch`)
/// for `edit` results when not already present in `content`.
fn tool_result_text(name: &str, result: &Value) -> String {
    let text = content_text(result);
    if name == "edit"
        && let Some(diff) = result["details"]["diff"]
            .as_str()
            .or_else(|| result["details"]["patch"].as_str())
            .filter(|diff| !diff.trim().is_empty())
        && !text.contains(diff)
    {
        if text.is_empty() {
            return diff.to_string();
        }
        return format!("{text}\n{diff}");
    }
    text
}

/// Language token inferred from a file-oriented tool's detail string (e.g.
/// `src/chat.rs` or `src/chat.rs:10-40`). The detail is the whole path, which
/// may contain spaces.
fn tool_output_language(detail: &str) -> Option<&str> {
    let trimmed = detail.trim().trim_matches(['"', '\'']);
    let without_lines = match trimmed.rsplit_once(':') {
        Some((head, tail))
            if !head.is_empty()
                && tail
                    .chars()
                    .all(|character| character.is_ascii_digit() || character == '-') =>
        {
            head
        }
        _ => trimmed,
    };
    let path = Path::new(without_lines);
    if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
        return Some(extension);
    }
    match path.file_name().and_then(|name| name.to_str()) {
        Some("Makefile" | "GNUmakefile") => Some("makefile"),
        Some("Dockerfile") => Some("dockerfile"),
        _ => None,
    }
}

/// Whether a session ends in the middle of pi's work.
fn was_cut_off(messages: &[Value]) -> bool {
    messages
        .iter()
        .rev()
        .find_map(|message| match message["role"].as_str() {
            Some("user" | "toolResult") => Some(true),
            Some("assistant") => Some(message["stopReason"] == "toolUse"),
            // A command of the person, a summary: look further back.
            _ => None,
        })
        .unwrap_or(false)
}

/// Syntax or diff highlights for a tool call's output preview.
fn highlight_spans(
    highlights: &[(std::ops::Range<usize>, gpui::Hsla)],
) -> Vec<(std::ops::Range<usize>, crate::selectable::SpanStyle)> {
    highlights
        .iter()
        .map(|(range, color)| {
            (
                range.clone(),
                crate::selectable::SpanStyle {
                    color: Some(*color),
                    ..Default::default()
                },
            )
        })
        .collect()
}

fn tool_output_spans(
    name: &str,
    detail: &str,
    output: &str,
    colors: &crate::ui::ThemeColors,
) -> Vec<(std::ops::Range<usize>, crate::selectable::SpanStyle)> {
    if crate::highlight::looks_like_diff(output, name == "edit") {
        return crate::highlight::highlight_diff(output, colors)
            .iter()
            .map(|(range, color, background)| {
                (
                    range.clone(),
                    crate::selectable::SpanStyle {
                        color: Some(*color),
                        background: *background,
                        ..Default::default()
                    },
                )
            })
            .collect();
    }
    // Only `read` shows file content; `write` answers with a status line.
    if name != "read" {
        return Vec::new();
    }
    // A longer preview ends with a "… N more lines" note, which is not code.
    let code = if output.lines().count() > TOOL_OUTPUT_PREVIEW_LINES {
        output.rsplit_once('\n').map_or(output, |(code, _)| code)
    } else {
        output
    };
    if let Some(language) = tool_output_language(detail)
        && let Some(highlights) = crate::highlight::highlight(code, Some(language), &colors.syntax)
    {
        return highlight_spans(&highlights);
    }
    Vec::new()
}

/// The argument that says best what a call does.
const PREFERRED_KEYS: [&str; 7] = [
    "command",
    "path",
    "file_path",
    "pattern",
    "query",
    "url",
    "task",
];

fn tool_detail_for(tool: &str, args: &Value) -> String {
    if codemode::is_codemode(tool)
        && let Some(code) = codemode::extract_code(args)
    {
        return truncate_chars(&codemode::summarize_js(&code), 160);
    }
    tool_detail(args)
}

fn tool_detail(args: &Value) -> String {
    let detail = PREFERRED_KEYS
        .iter()
        .find_map(|key| args[*key].as_str())
        .map(|value| match value.trim_end().split_once('\n') {
            // There is more than this line.
            Some((first, _)) => format!("{} …", first.trim_end()),
            None => value.trim_end().to_string(),
        })
        .unwrap_or_else(|| {
            if args.is_null() {
                String::new()
            } else {
                args.to_string()
            }
        });
    truncate_chars(&detail, 160)
}

fn preview_lines(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut preview = truncate_chars(
        &lines
            .iter()
            .take(TOOL_OUTPUT_PREVIEW_LINES)
            .copied()
            .collect::<Vec<_>>()
            .join("\n"),
        TOOL_OUTPUT_PREVIEW_CHARS,
    );
    if lines.len() > TOOL_OUTPUT_PREVIEW_LINES {
        preview.push('\n');
        preview.push_str(&t!(
            "chat-more-lines",
            count = lines.len() - TOOL_OUTPUT_PREVIEW_LINES
        ));
    }
    preview
}

/// The newest lines of output, for a command that is still running (or a
/// finished one, whose end says how it went).
fn tail_lines(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(TOOL_OUTPUT_PREVIEW_LINES);
    let tail = lines[start..].join("\n");
    // Keep the end of an overlong line, not its start.
    let tail = match tail.char_indices().rev().nth(TOOL_OUTPUT_PREVIEW_CHARS) {
        Some((index, _)) => format!("…{}", &tail[index..]),
        None => tail,
    };
    if start > 0 {
        format!("{}\n{tail}", t!("chat-earlier-lines", count = start))
    } else {
        tail
    }
}

fn is_shell(tool: &str) -> bool {
    tool == "bash" || tool == "bash (manual)" || tool == "powershell"
}

fn resolve_answer_clock_start(
    request_started: Option<Instant>,
    message_started: Instant,
) -> Instant {
    request_started
        .filter(|&started| started <= message_started)
        .unwrap_or(message_started)
}

/// Formats an integer with ASCII thousands separators (`20,819`).
pub(super) fn format_number_grouped(n: u64) -> String {
    let digits = n.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Formats latency for the Usage hover card (`778 ms`, `6.9 s` / `6.9 秒`).
pub(super) fn format_metric_duration(ms: u64) -> String {
    if ms < 1_000 {
        t!("chat-usage-card-ms", ms = ms)
    } else {
        t!(
            "chat-usage-card-seconds",
            seconds = format!("{:.1}", ms as f64 / 1000.0)
        )
    }
}

/// "850 ms", "4.2 s", "3 m 05 s".
fn format_duration(ms: u64) -> String {
    match ms {
        0..1_000 => t!("duration-ms", ms = ms),
        1_000..60_000 => t!("duration-s", seconds = format!("{:.1}", ms as f64 / 1000.)),
        _ => t!(
            "duration-m-s",
            minutes = ms / 60_000,
            seconds = format!("{:02}", ms / 1000 % 60)
        ),
    }
}

fn truncate_chars(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((index, _)) => format!("{}…", &text[..index]),
        None => text.to_string(),
    }
}

/// Previous user prompts in chronological order, restoring `/skill:` commands
/// from expanded skill blocks. Like pi's terminal, a repeated prompt appears
/// once, at the place it was last sent.
fn collect_prompt_history(rows: &[Row]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut history: Vec<String> = Vec::new();
    for row in rows.iter().rev() {
        let Row::User { text, .. } = row else {
            continue;
        };
        let typed = sessions::typed_text(text);
        let trimmed = typed.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            history.push(trimmed.to_string());
        }
    }
    history.reverse();
    history
}

/// Moves `current` backward (`delta < 0`, Up) or forward (`delta > 0`, Down)
/// over `len` entries, returning `None` when stepping past the newest entry.
fn step_history_index(current: Option<usize>, len: usize, delta: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if delta < 0 {
        match current {
            None => Some(len - 1),
            // The history can shrink while browsing (moving in the session tree).
            Some(index) => Some(index.min(len).saturating_sub(1)),
        }
    } else if delta > 0 {
        match current {
            None => None,
            Some(index) if index + 1 < len => Some(index + 1),
            Some(_) => None,
        }
    } else {
        current
    }
}

/// Linux and Windows have no dialog for files and folders at once: one that
/// may pick folders shows only them.
#[cfg(not(target_os = "macos"))]
fn attach_prompt_options(directories_only: bool, prompt: String) -> gpui::PathPromptOptions {
    gpui::PathPromptOptions {
        files: !directories_only,
        directories: directories_only,
        multiple: true,
        prompt: Some(prompt.into()),
    }
}

#[cfg(test)]
mod tests {

    /// At scale 1 the padding is 28 px and the buttons stand at (-26, 0),
    /// or (-26, -8) when there are two, as they always did. At 2 the button
    /// is 36 px: with the fixed padding it covered 10 px of the message.
    #[test]
    fn a_tool_without_a_result_does_not_run_for_ever() {
        let call =
            |id: &str| json!({ "type": "toolCall", "id": id, "name": "bash", "arguments": {} });
        let messages = [
            json!({ "role": "assistant", "content": [call("a"), call("b")] }),
            json!({ "role": "toolResult", "toolCallId": "a", "content": [] }),
        ];
        let (mut rows, tool_rows) = history_rows(&messages, &[], Path::new("/w"));
        let status = |rows: &[Row], id: &str| match &rows[tool_rows[id]] {
            Row::Tool { status, .. } => *status,
            _ => panic!("not a tool"),
        };
        assert!(status(&rows, "a") == ToolStatus::Done);
        assert!(status(&rows, "b") == ToolStatus::Failed);
        // pi ends while a call runs.
        if let Row::Tool { status, .. } = &mut rows[tool_rows["b"]] {
            *status = ToolStatus::Running;
        }
        assert_eq!(interrupt_tools(&mut rows), [tool_rows["b"]]);
        assert!(status(&rows, "b") == ToolStatus::Failed);
        assert!(interrupt_tools(&mut rows).is_empty());
    }

    #[test]
    fn tail_keeps_the_newest_lines() {
        let text: String = (1..=30).map(|line| format!("line {line}\n")).collect();
        let tail = tail_lines(&text);
        assert!(tail.starts_with("… 18 earlier lines\nline 19"));
        assert!(tail.ends_with("line 30"));
        assert_eq!(tail_lines("one\ntwo"), "one\ntwo");
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(format_duration(850), "850 ms");
        assert_eq!(format_duration(4_210), "4.2 s");
        assert_eq!(format_duration(185_000), "3 m 05 s");
    }

    #[test]
    fn compact_model_name_trims_plan_and_multiplier_suffixes() {
        assert_eq!(
            compact_model_name("deepseek-v4.1-flash-1214 0.6x · Ark Agent Plan"),
            "deepseek-v4.1-flash-1214"
        );
        assert_eq!(
            compact_model_name("Claude Sonnet 4.6"),
            "Claude Sonnet 4.6"
        );
        assert_eq!(compact_model_name("gpt-5.4 2x | Team"), "gpt-5.4");
    }

    use super::*;

    #[test]
    fn assistant_blocks_split_text_and_thinking() {
        let message = json!({
            "content": [
                { "type": "thinking", "thinking": "plan" },
                { "type": "text", "text": "one" },
                { "type": "toolCall", "id": "x", "name": "bash", "arguments": {} },
                { "type": "text", "text": "two" }
            ]
        });
        assert_eq!(
            assistant_blocks(&message),
            ("one\n\ntwo".to_string(), vec!["plan".to_string()])
        );
    }

    #[test]
    fn answer_metrics_compute_usage_cache_ttft_and_throughput() {
        assert_eq!(format_number_grouped(0), "0");
        assert_eq!(format_number_grouped(80), "80");
        assert_eq!(format_number_grouped(20_819), "20,819");
        assert_eq!(format_number_grouped(1_234_567), "1,234,567");
        assert_eq!(format_metric_duration(778), "778 ms");
        assert_eq!(format_metric_duration(6_900), "6.9 s");

        // Reference screenshot scenario:
        // input 211 + cacheRead 20,608 = 20,819 prompt tokens (99.0% cache hit),
        // output 80 -> 20,899 total tokens, TTFT 778 ms, duration 981 ms (203 ms gen).
        let msg = json!({
            "durationMs": 981,
            "ttftMs": 778,
            "usage": {
                "input": 211,
                "output": 80,
                "cacheRead": 20_608,
                "cacheWrite": 0,
                "totalTokens": 20_899
            }
        });
        let m = AnswerMetrics::from_message(&msg, false, None).unwrap();
        assert_eq!(m.input_tokens, 20_819);
        assert_eq!(m.output_tokens, 80);
        assert_eq!(m.cache_read_tokens, 20_608);
        assert_eq!(m.total_tokens, 20_899);
        assert_eq!(m.cache_hit_rate(), "99.0%");
        assert_eq!(m.ttft_ms, Some(778));
        assert_eq!(m.duration_ms, Some(981));
        assert_eq!(m.gen_ms, Some(203));
        assert_eq!(m.card_rate().as_deref(), Some("394.1"));
        assert_eq!(m.label().as_deref(), Some("394 tok/s"));

        // Hidden reasoning: reasoning > 0 without visible thinking uses full durationMs.
        let hidden = json!({
            "durationMs": 6_000,
            "ttftMs": 5_000,
            "usage": {
                "input": 100,
                "output": 600,
                "reasoning": 450,
                "cacheRead": 0,
                "cacheWrite": 0
            }
        });
        let hm = AnswerMetrics::from_message(&hidden, false, None).unwrap();
        assert_eq!(hm.ttft_ms, Some(5_000));
        assert_eq!(hm.gen_ms, Some(6_000));
        assert_eq!(hm.card_rate().as_deref(), Some("100.0"));

        // Review Focus edge cases:
        // 1) ttftMs >= durationMs does not underflow; falls back to durationMs.
        let skew = json!({
            "durationMs": 750,
            "ttftMs": 800,
            "usage": { "input": 10, "output": 75 }
        });
        let sm = AnswerMetrics::from_message(&skew, false, None).unwrap();
        assert_eq!(sm.gen_ms, Some(750));
        assert_eq!(sm.card_rate().as_deref(), Some("100.0"));

        // 2) Sub-100ms generation burst suppresses tok/s rate; zero input -> 0.0% cache hit.
        let tiny = json!({
            "durationMs": 850,
            "ttftMs": 800,
            "usage": { "input": 0, "output": 40 }
        });
        let tm = AnswerMetrics::from_message(&tiny, false, None).unwrap();
        assert_eq!(tm.cache_hit_rate(), "0.0%");
        assert_eq!(tm.rate(), None);
        assert_eq!(tm.label(), None);

        // 3) Legacy historical JSON without ttftMs still computes rate from durationMs.
        let legacy = json!({
            "durationMs": 4_000,
            "usage": { "input": 500, "output": 30, "cacheRead": 250 }
        });
        let lm = AnswerMetrics::from_message(&legacy, false, None).unwrap();
        assert_eq!(lm.ttft_ms, None);
        assert_eq!(lm.duration_ms, Some(4_000));
        assert_eq!(lm.label().as_deref(), Some("7.5 tok/s"));
        assert_eq!(lm.detail().as_deref(), Some("30 tokens in 4.0 s"));

        // 4) Live clock fallback when older pi omits durationMs & ttftMs.
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let live_msg = json!({
            "usage": { "input": 1_000, "output": 120, "cacheRead": 500 }
        });
        let live = AnswerMetrics::from_message(
            &live_msg,
            false,
            Some((start, Some(at(2_000)), at(6_000))),
        )
        .unwrap();
        assert_eq!(live.ttft_ms, Some(2_000));
        assert_eq!(live.duration_ms, Some(6_000));
        assert_eq!(live.gen_ms, Some(4_000));
        assert_eq!(live.label().as_deref(), Some("30 tok/s"));

        // 5) Regression: when RPC `message_start` arrives together with the first SSE
        // token chunk (0 ms delta), `turn_start` / pre-request clock preserves real TTFT,
        // and a missed pre-request start (0 ms fallback delta) never reports bogus `0 ms`.
        let turn_started = Instant::now();
        let msg_started = turn_started + Duration::from_millis(780);
        let first_delta = msg_started; // arrives in the same packet as message_start
        let ended = turn_started + Duration::from_millis(2_400);

        let effective_start = resolve_answer_clock_start(Some(turn_started), msg_started);
        let pre_http_live = AnswerMetrics::from_message(
            &live_msg,
            false,
            Some((effective_start, Some(first_delta), ended)),
        )
        .unwrap();
        assert_eq!(pre_http_live.ttft_ms, Some(780));

        let missed_start = resolve_answer_clock_start(None, msg_started);
        let zero_delta_live = AnswerMetrics::from_message(
            &live_msg,
            false,
            Some((missed_start, Some(first_delta), ended)),
        )
        .unwrap();
        assert_eq!(zero_delta_live.ttft_ms, None);
    }

    #[test]
    fn previews_respect_char_boundaries() {
        assert_eq!(truncate_chars("größe", 3), "grö…");
        let long = (1..=20)
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(preview_lines(&long).ends_with("… 8 more lines"));
    }

    #[test]
    fn history_pairs_tool_calls_with_results() {
        let messages = vec![
            json!({ "role": "system", "content": "" }),
            json!({ "role": "user", "content": "list files" }),
            json!({ "role": "assistant", "stopReason": "toolUse", "content": [
                { "type": "text", "text": "Checking" },
                { "type": "toolCall", "id": "a", "name": "bash", "arguments": { "command": "ls" } },
                { "type": "toolCall", "id": "b", "name": "read", "arguments": { "path": "x" } }
            ]}),
            json!({ "role": "toolResult", "toolCallId": "a", "isError": false,
                    "content": [{ "type": "text", "text": "src" }] }),
            json!({ "role": "assistant", "stopReason": "stop", "content": [{ "type": "text", "text": "done" }] }),
        ];
        let (rows, _) = history_rows(&messages, &[], Path::new("/w"));
        assert_eq!(rows.len(), 5);
        assert!(matches!(&rows[0], Row::User { text, .. } if text.as_ref() == "list files"));
        assert!(
            matches!(&rows[2], Row::Tool { status: ToolStatus::Done, output, .. } if output == "src")
        );
        // No result for "b": shown as interrupted, not running forever.
        assert!(matches!(
            &rows[3],
            Row::Tool {
                status: ToolStatus::Failed,
                ..
            }
        ));
        assert!(matches!(&rows[4], Row::Assistant { text, .. } if text == "done"));
    }

    #[test]
    fn thoughts_split_by_block_and_heading() {
        let blocks = vec![
            "**Inspecting the repo**\nLooking at src first.\n\n**Planning**\nThen tests."
                .to_string(),
            "Plain thought without a heading.\nSecond line.".to_string(),
        ];
        let thoughts = split_thoughts(&blocks);
        let previews: Vec<String> = thoughts.iter().map(|t| t.preview(false)).collect();
        assert_eq!(
            previews,
            [
                "Inspecting the repo",
                "Planning",
                "Plain thought without a heading"
            ]
        );
        assert_eq!(thoughts[0].body, "Looking at src first.");
        // The untitled thought keeps its full text and is not duplicated as a title.
        assert_eq!(thoughts[2].title, None);
        assert_eq!(
            thoughts[2].body,
            "Plain thought without a heading.\nSecond line."
        );
        assert!(thoughts[2].is_expandable());
        let short = split_thoughts(&["Short thought.".to_string()]);
        assert!(!short[0].is_expandable());
        assert!(split_thoughts(&["  ".to_string()]).is_empty());
    }

    #[test]
    fn token_counts_are_short() {
        assert_eq!(format_tokens(850), "850");
        assert_eq!(format_tokens(200_000), "200k");
        assert_eq!(format_tokens(1_000_000), "1M");
        assert_eq!(format_tokens(7_940_000), "7.9M");
        assert_eq!(format_tokens(155_300_000), "155M");
    }

    #[test]
    fn a_tool_call_shows_what_the_header_leaves_out() {
        let text = |tool: &str, args: Value| ToolCall::new(tool, &args).text.to_string();
        // The header has room for these.
        assert_eq!(text("bash", json!({ "command": "ls -la" })), "");
        assert_eq!(text("read", json!({ "path": "src/main.rs" })), "");
        assert_eq!(text("bash", Value::Null), "");
        // Not for these.
        let script = "set -e\ncargo build\n";
        assert_eq!(
            text("bash", json!({ "command": script })),
            "set -e\ncargo build"
        );
        let long = "x".repeat(200);
        assert_eq!(text("bash", json!({ "command": long })), long);
        assert_eq!(
            text("read", json!({ "path": "a.rs", "offset": 10 })),
            "offset: 10"
        );
        let write = ToolCall::new(
            "write",
            &json!({ "path": "a.rs", "content": "fn a() {}\n" }),
        );
        assert_eq!(&*write.text, "fn a() {}");
        assert_eq!(write.language.as_deref(), Some("rs"));
        assert!(!write.is_cut());

        let lines = vec!["é"; 100].join("\n");
        let call = ToolCall::new("bash", &json!({ "command": lines }));
        assert!(call.is_cut());
        assert_eq!(call.preview.lines().count(), ToolCall::PREVIEW_LINES);
        let call = ToolCall::new("bash", &json!({ "command": "é".repeat(9_000) }));
        assert_eq!(call.preview.chars().count(), ToolCall::PREVIEW_CHARS);
    }

    #[test]
    fn a_session_that_ends_in_the_middle_was_cut_off() {
        let user = json!({ "role": "user" });
        let result = json!({ "role": "toolResult" });
        let bash = json!({ "role": "bashExecution" });
        let assistant = |reason: &str| json!({ "role": "assistant", "stopReason": reason });
        assert!(!was_cut_off(&[]));
        assert!(!was_cut_off(&[user.clone(), assistant("stop")]));
        assert!(!was_cut_off(&[user.clone(), assistant("stop"), bash]));
        assert!(!was_cut_off(&[user.clone(), assistant("aborted")]));
        assert!(was_cut_off(std::slice::from_ref(&user)));
        assert!(was_cut_off(&[user.clone(), assistant("toolUse")]));
        assert!(was_cut_off(&[user, assistant("toolUse"), result]));
    }

    #[test]
    fn tool_detail_prefers_command() {
        assert_eq!(
            tool_detail(&json!({ "command": "ls -la\npwd" })),
            "ls -la …"
        );
        assert_eq!(tool_detail(&json!({ "command": "ls -la\n" })), "ls -la");
        assert_eq!(
            tool_detail(&json!({ "path": "src/main.rs" })),
            "src/main.rs"
        );
    }

    #[test]
    fn tool_outputs_detect_languages_and_edit_diffs() {
        assert_eq!(tool_output_language("src/chat.rs"), Some("rs"));
        assert_eq!(tool_output_language("src/chat.rs:10-40"), Some("rs"));
        assert_eq!(tool_output_language("Cargo.toml"), Some("toml"));
        assert_eq!(tool_output_language("Makefile"), Some("makefile"));
        assert_eq!(tool_output_language("README"), None);
        assert_eq!(tool_output_language("My Docs/notes.rs"), Some("rs"));

        let edit_result = json!({
            "content": [{ "type": "text", "text": "Successfully replaced text in src/a.rs." }],
            "details": { "diff": "-1 old\n+1 new" }
        });
        let text = tool_result_text("edit", &edit_result);
        assert_eq!(
            text,
            "Successfully replaced text in src/a.rs.\n-1 old\n+1 new"
        );

        let colors = crate::ui::Theme::dark_default().colors;
        let diff_spans = tool_output_spans("edit", "src/a.rs", &text, &colors);
        assert_eq!(diff_spans.len(), 2);
        let code_spans = tool_output_spans("read", "src/a.rs", "fn main() {}\n", &colors);
        assert!(!code_spans.is_empty());
        // `write` answers with a status line, not the file.
        let write_spans = tool_output_spans(
            "write",
            "src/new.go",
            "Successfully wrote to src/new.go",
            &colors,
        );
        assert!(write_spans.is_empty());
        // The "… N more lines" note under a long read stays plain.
        let preview = preview_lines(&"let x = 1;\n".repeat(TOOL_OUTPUT_PREVIEW_LINES + 9));
        let note_start = preview.rfind('\n').unwrap() + 1;
        let read_spans = tool_output_spans("read", "src/a.rs", &preview, &colors);
        assert!(!read_spans.is_empty());
        assert!(read_spans.iter().all(|(range, _)| range.end <= note_start));
    }

    #[test]
    fn prompt_history_keeps_last_occurrence_and_steps_cleanly() {
        let user = |text: &str| Row::User {
            at: None,
            text: SharedString::from(text.to_string()),
            steering: false,
            images: Vec::new(),
        };
        let rows = vec![
            user("first"),
            user("first"),
            user("   "),
            user(
                "<skill name=\"commit\" location=\"/tmp/SKILL.md\">\nReferences are relative to /tmp.\n\nbody\n</skill>\n\nfix bug",
            ),
            user("second"),
            user("first"),
        ];
        let history = collect_prompt_history(&rows);
        assert_eq!(history, vec!["/skill:commit fix bug", "second", "first"]);

        // Stepping Up from empty starts at the newest and stops at 0.
        assert_eq!(step_history_index(None, 3, -1), Some(2));
        assert_eq!(step_history_index(Some(2), 3, -1), Some(1));
        assert_eq!(step_history_index(Some(1), 3, -1), Some(0));
        assert_eq!(step_history_index(Some(0), 3, -1), Some(0));
        // Stepping Down returns to newer entries and then back to empty (None).
        assert_eq!(step_history_index(Some(0), 3, 1), Some(1));
        assert_eq!(step_history_index(Some(2), 3, 1), None);
        assert_eq!(step_history_index(None, 3, 1), None);
        // Empty history stays None.
        assert_eq!(step_history_index(None, 0, -1), None);
        // A history that shrank while browsing never yields an index past its end.
        assert_eq!(step_history_index(Some(5), 3, -1), Some(2));
        assert_eq!(step_history_index(Some(5), 3, 1), None);
    }

    #[test]
    fn history_folds_mid_turn_commentary_and_parses_phases() {
        let messages = vec![
            json!({ "role": "user", "content": "change colors" }),
            json!({
                "role": "assistant",
                "stopReason": "toolUse",
                "content": [
                    { "type": "thinking", "thinking": "Inspecting CSS files" },
                    { "type": "toolCall", "id": "t1", "name": "read", "arguments": { "path": "src/index.css" } }
                ]
            }),
            json!({ "role": "toolResult", "toolCallId": "t1", "isError": false, "content": [{ "type": "text", "text": "body {}" }] }),
            json!({
                "role": "assistant",
                "stopReason": "toolUse",
                "content": [
                    {
                        "type": "text",
                        "text": "Narrowed scope to index.css and App.css.",
                        "textSignature": r#"{"v":1,"id":"msg_1","phase":"commentary"}"#
                    },
                    { "type": "toolCall", "id": "t2", "name": "edit", "arguments": { "path": "src/index.css" } },
                    { "type": "toolCall", "id": "t3", "name": "edit", "arguments": { "path": "src/App.css" } }
                ]
            }),
            json!({ "role": "toolResult", "toolCallId": "t2", "isError": false, "content": [{ "type": "text", "text": "ok" }] }),
            json!({ "role": "toolResult", "toolCallId": "t3", "isError": false, "content": [{ "type": "text", "text": "ok" }] }),
            json!({
                "role": "assistant",
                "stopReason": "stop",
                "content": [
                    {
                        "type": "text",
                        "text": "Updated the palette to deep sea blue.",
                        "phase": "final_answer"
                    }
                ]
            }),
        ];

        let (rows, _) = history_rows(&messages, &[], Path::new("/w"));
        assert!(matches!(
            &rows[3],
            Row::Assistant {
                phase: Some(AssistantPhase::Commentary),
                has_sibling_tool_call: true,
                stop_reason: Some(StopReason::ToolUse),
                ..
            }
        ));
        assert!(matches!(
            &rows[6],
            Row::Assistant {
                phase: Some(AssistantPhase::FinalAnswer),
                has_sibling_tool_call: false,
                stop_reason: Some(StopReason::Stop),
                ..
            }
        ));

        let projected = folding::project(&rows, false);
        assert_eq!(projected.len(), 3);
        assert_eq!(projected[0], folding::DisplayItem::Row(0));
        match &projected[1] {
            folding::DisplayItem::Group(group) => {
                assert_eq!(group.anchor, 1);
                assert_eq!(group.members, vec![1, 2, 3, 4, 5]);
                assert_eq!(group.kind, folding::GroupKind::Worked(5));
                assert!(!group.live);
            }
            other => panic!("expected merged Worked(5) group, got {other:?}"),
        }
        assert_eq!(projected[2], folding::DisplayItem::Row(6));
    }

    #[test]
    fn history_splits_mixed_phase_assistant_message_for_folding() {
        let messages = vec![
            json!({ "role": "user", "content": "summarize" }),
            json!({
                "role": "assistant",
                "stopReason": "stop",
                "content": [
                    { "type": "thinking", "thinking": "Drafting summary" },
                    { "type": "text", "text": "Reviewing changes.", "phase": "commentary" },
                    { "type": "text", "text": "All done.", "phase": "final_answer" }
                ]
            }),
        ];

        let (rows, _) = history_rows(&messages, &[], Path::new("/w"));
        assert_eq!(rows.len(), 3);
        assert!(matches!(
            &rows[1],
            Row::Assistant {
                text,
                phase: Some(AssistantPhase::Commentary),
                split_prelude: true,
                ..
            } if text == "Reviewing changes."
        ));
        assert!(matches!(
            &rows[2],
            Row::Assistant {
                text,
                phase: Some(AssistantPhase::FinalAnswer),
                split_prelude: false,
                ..
            } if text == "All done."
        ));

        let projected = folding::project(&rows, false);
        assert_eq!(projected.len(), 3);
        assert_eq!(projected[0], folding::DisplayItem::Row(0));
        match &projected[1] {
            folding::DisplayItem::Group(group) => {
                assert_eq!(group.anchor, 1);
                assert_eq!(group.members, vec![1]);
                assert_eq!(group.kind, folding::GroupKind::Worked(1));
            }
            other => panic!("expected Worked(1) group, got {other:?}"),
        }
        assert_eq!(projected[2], folding::DisplayItem::Row(2));
    }

    #[test]
    fn rpc_payload_log_bounds_at_200_and_clears() {
        let mut log = RpcPayloadLog::default();
        for i in 0..250 {
            log.push(RpcDirection::Out, "session-1", format!("payload-{i}"));
        }
        assert_eq!(log.entries().len(), 200);
        assert_eq!(log.entries().front().unwrap().payload, "payload-50");
        assert_eq!(log.entries().back().unwrap().payload, "payload-249");
        log.clear();
        assert!(log.entries().is_empty());
    }

    #[test]
    fn rpc_payload_log_truncates_multibyte_utf8_without_panicking() {
        // 3-byte UTF-8 Chinese chars ensure byte index 4096 falls mid-character.
        let payload = json!({ "text": "中".repeat(2000) });
        let prev = RpcPayloadLog::is_recording();
        RpcPayloadLog::set_recording(true);
        RpcPayloadLog::clear_global();
        RpcPayloadLog::record_global(RpcDirection::In, "utf8-test", &payload);
        let snap = RpcPayloadLog::snapshot();
        RpcPayloadLog::set_recording(prev);
        let entry = snap
            .iter()
            .rev()
            .find(|e| e.session == "utf8-test")
            .expect("entry recorded");
        assert!(entry.payload.ends_with('…'));
        assert!(entry.payload.len() <= 4096 + '…'.len_utf8());
    }

    #[test]
    fn desktop_notification_fires_only_for_background_main_sessions() {
        assert!(!should_send_desktop_notification(false, true, false, false));
        assert!(!should_send_desktop_notification(true, false, false, false));
        // Focused main window + active chat -> do not notify.
        assert!(!should_send_desktop_notification(true, true, true, true));
        // Focused main window + background chat -> notify.
        assert!(should_send_desktop_notification(true, true, true, false));
        // Unfocused main window + active chat -> notify.
        assert!(should_send_desktop_notification(true, true, false, true));
    }

    #[test]
    fn rpc_mode_rollback_restores_previous_state_on_error() {
        let mut mode = Some("default".to_string());
        let err = apply_with_rollback(&mut mode, Some("plan".to_string()), || {
            Err::<(), _>("rpc disconnected")
        });
        assert!(err.is_err());
        assert_eq!(mode.as_deref(), Some("default"));

        let ok = apply_with_rollback(&mut mode, Some("plan".to_string()), || Ok::<(), &str>(()));
        assert!(ok.is_ok());
        assert_eq!(mode.as_deref(), Some("plan"));
    }

    #[test]
    fn shell_commands_start_with_a_bang() {
        let parsed = |text| {
            parse_shell_command(text).map(|shell| (shell.command, shell.exclude_from_context))
        };
        assert_eq!(parsed("!git status"), Some(("git status", false)));
        assert_eq!(parsed(" !!  ls -la "), Some(("ls -la", true)));
        assert_eq!(parsed("!"), None);
        assert_eq!(parsed("!!   "), None);
        assert_eq!(parsed("a plain prompt!"), None);
    }

    #[test]
    fn the_output_of_a_running_command_keeps_its_end() {
        let mut bash = RunningBash {
            id: "1".into(),
            row: 0,
            output: String::new(),
        };
        for _ in 0..60_000 {
            bash.append("größe\n");
        }
        assert!(bash.output.len() <= 2 * RunningBash::KEPT_BYTES);
        assert!(bash.output.len() >= RunningBash::KEPT_BYTES - 4);
        assert!(bash.output.ends_with("größe\n"));
    }
}
