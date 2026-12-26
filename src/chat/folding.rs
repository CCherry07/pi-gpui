//! Completed-turn activity folding (`Worked · N steps`, `Ran N scripts`,
//! `N tool calls`) projected over `ChatView::rows` without mutating row indices.
//!
//! Aligned with Pie's turn folding: within each user turn, intermediate
//! pre-tool commentary (`has_sibling_tool_call`, `phase == Commentary`,
//! `stop_reason == ToolUse`, or unphased prose followed by work) folds together
//! with surrounding thinking and tool rows into a single collapsed work group
//! directly above the cycle's completed final assistant reply. Earlier
//! completed final replies, errors, live plugin canvases, notices, summaries,
//! dialogs, and streaming rows act as barriers and stay visible.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::codemode;
use super::{AssistantPhase, Row, StopReason, ToolStatus};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum GroupKind {
    /// Every member row is a `codemode` script call (`Ran N scripts`).
    Scripts(usize),
    /// Every member row is a tool call (`N tool calls`).
    ToolCalls(usize),
    /// Mixed thinking, commentary, and/or tool calls (`Worked · N steps`).
    Worked(usize),
}

impl GroupKind {
    pub fn label(&self) -> String {
        match *self {
            GroupKind::Scripts(count) => t!("chat-group-scripts", count = count),
            GroupKind::ToolCalls(count) => t!("chat-group-tools", count = count),
            GroupKind::Worked(count) => t!("chat-group-worked", count = count),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WorkGroup {
    /// Index of the first visible member row in `ChatView::rows` (stable identity key).
    pub anchor: usize,
    /// Indices into `ChatView::rows`, in chronological order.
    pub members: Vec<usize>,
    pub kind: GroupKind,
    /// True while this group sits at the active tail of a running turn or has a
    /// running tool, so live work stays expanded until the agent finishes it.
    pub live: bool,
    pub failed_count: usize,
    pub duration_ms: u64,
    /// Earliest member timestamp (`Unix ms`), used to measure wall-clock
    /// duration when tool-only durations omit thinking time.
    pub started_at: Option<i64>,
    /// Timestamp (`Unix ms`) of the row immediately after a settled group.
    pub settled_at: Option<i64>,
    /// Completed final `Row::Assistant` right after this group whose own
    /// `thinking` blocks are folded into this group so the answer never shows
    /// a dangling second `Thought` bar above it.
    pub trailing_thought_row: Option<usize>,
    /// True when this group is the settled whole-turn fold directly above a
    /// completed final assistant reply (rendered with Pie's quiet `turnSummary`
    /// header: `用时 1分钟 39秒 >` / `Worked for 1m 39s >`).
    pub turn_summary: bool,
    /// True when every visible step in this group is pure reasoning with no
    /// tool calls or intermediate prose (`思考了 12秒 >` / `Thought for 12s >`).
    pub thinking_only: bool,
    /// Number of visible work steps in this group (including any absorbed
    /// trailing thinking row).
    pub step_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DisplayItem {
    Row(usize),
    Group(WorkGroup),
}

impl DisplayItem {
    pub fn contains_row(&self, row: usize) -> bool {
        match self {
            DisplayItem::Row(index) => *index == row,
            DisplayItem::Group(group) => group.members.contains(&row),
        }
    }

    /// True if this display item renders any part of `row` (including absorbed
    /// trailing thinking from the following final assistant row).
    pub fn references_row(&self, row: usize) -> bool {
        self.contains_row(row)
            || matches!(
                self,
                DisplayItem::Group(group) if group.trailing_thought_row == Some(row)
            )
    }

    pub fn group_anchor(&self) -> Option<usize> {
        match self {
            DisplayItem::Row(_) => None,
            DisplayItem::Group(group) => Some(group.anchor),
        }
    }
}

/// Invisible empty `Row::Assistant` placeholder (no text, no thinking, no error),
/// such as a live-streamed assistant message that only emitted tool calls.
fn is_empty_assistant(row: &Row) -> bool {
    matches!(
        row,
        Row::Assistant {
            text,
            thinking,
            error,
            ..
        } if text.trim().is_empty() && thinking.is_empty() && error.is_none()
    )
}

/// Whether `row` is a pure work step (non-canvas tool call or thinking-only
/// assistant row) eligible to fold into a contiguous run even before a final
/// reply settles.
fn is_pure_work_row(row: &Row) -> bool {
    match row {
        Row::Tool { view, .. } => view.is_none(),
        Row::Assistant {
            text,
            thinking,
            error,
            ..
        } => text.trim().is_empty() && error.is_none() && !thinking.is_empty(),
        _ => false,
    }
}

/// Non-streaming, error-free assistant row with visible prose.
fn is_visible_assistant_prose(row: &Row) -> bool {
    matches!(
        row,
        Row::Assistant {
            text,
            error,
            streaming,
            ..
        } if !streaming && error.is_none() && !text.trim().is_empty()
    )
}

fn is_live_row(row: &Row) -> bool {
    match row {
        Row::Tool { status, .. } => *status == ToolStatus::Running,
        Row::Assistant { streaming, .. } => *streaming,
        _ => false,
    }
}

/// Identifies a visible `Row::Assistant` representing a completed user-facing
/// reply rather than mid-turn commentary before tool calls (mirroring Pie's
/// `isCompletedFinalAssistantProse`):
/// 1. Prose sharing an assistant message with tool calls is always pre-tool commentary.
/// 2. Explicit OpenAI Responses API `phase` (`final_answer` vs `commentary`) takes precedence.
/// 3. Universal provider `stopReason` (`Stop` vs `ToolUse`).
/// 4. Legacy/unannotated messages fall back to the settled-turn trailing rule.
fn is_completed_final_assistant(row: &Row) -> bool {
    let Row::Assistant {
        text,
        error,
        streaming,
        phase,
        has_sibling_tool_call,
        stop_reason,
        ..
    } = row
    else {
        return false;
    };
    if *streaming || error.is_some() || text.trim().is_empty() {
        return false;
    }
    if *has_sibling_tool_call {
        return false;
    }
    if let Some(phase) = phase {
        return *phase == AssistantPhase::FinalAnswer;
    }
    if let Some(stop_reason) = stop_reason {
        return *stop_reason == StopReason::Stop;
    }
    false
}

/// Trims leading and trailing invisible empty `Row::Assistant` rows from `range`.
fn trim_empty_edges(rows: &[Row], mut range: Range<usize>) -> Range<usize> {
    while range.start < range.end && is_empty_assistant(&rows[range.start]) {
        range.start += 1;
    }
    while range.end > range.start && is_empty_assistant(&rows[range.end - 1]) {
        range.end -= 1;
    }
    range
}

fn build_work_group(
    rows: &[Row],
    range: Range<usize>,
    live: bool,
    trailing_thought_row: Option<usize>,
    turn_summary: bool,
) -> WorkGroup {
    let members: Vec<usize> = range.clone().collect();
    let mut visible_count = 0usize;
    let mut all_tools = true;
    let mut all_codemode = true;
    let mut any_tool = false;
    let mut any_commentary = false;
    let mut any_thinking = trailing_thought_row.is_some();
    let mut any_running = false;
    let mut failed_count = 0usize;
    let mut duration_ms = 0u64;
    let mut started_at: Option<i64> = None;

    for &idx in &members {
        match &rows[idx] {
            Row::Tool {
                name,
                status,
                log,
                assistant_speed,
                ..
            } => {
                visible_count += 1;
                any_tool = true;
                if !codemode::is_codemode(name) {
                    all_codemode = false;
                }
                if *status == ToolStatus::Running {
                    any_running = true;
                } else if *status == ToolStatus::Failed {
                    failed_count += 1;
                }
                duration_ms += log.duration_ms.unwrap_or(0)
                    + assistant_speed
                        .and_then(|m| m.duration_ms)
                        .unwrap_or(0);
            }
            Row::Assistant {
                streaming,
                at,
                speed,
                ..
            } if is_empty_assistant(&rows[idx]) => {
                if let Some(ts) = *at {
                    started_at = Some(started_at.map_or(ts, |prev| prev.min(ts)));
                }
                duration_ms += speed.and_then(|m| m.duration_ms).unwrap_or(0);
                if *streaming {
                    any_running = true;
                }
            }
            Row::Assistant {
                streaming,
                at,
                text,
                thinking,
                speed,
                ..
            } => {
                if let Some(ts) = *at {
                    started_at = Some(started_at.map_or(ts, |prev| prev.min(ts)));
                }
                duration_ms += speed.and_then(|m| m.duration_ms).unwrap_or(0);
                if !text.trim().is_empty() {
                    any_commentary = true;
                }
                if thinking.iter().any(|s| !s.trim().is_empty()) {
                    any_thinking = true;
                }
                visible_count += 1;
                all_tools = false;
                all_codemode = false;
                if *streaming {
                    any_running = true;
                }
            }
            _ => {
                visible_count += 1;
                all_tools = false;
                all_codemode = false;
            }
        }
    }

    let is_live = live || any_running;
    if turn_summary
        && !is_live
        && let Some(Row::Assistant { speed: Some(m), .. }) = rows.get(range.end)
    {
        duration_ms += m.duration_ms.unwrap_or(0);
    }
    let settled_at = (!is_live)
        .then(|| {
            rows.get(range.end).and_then(|row| match row {
                Row::Assistant { at: Some(ts), speed, .. } => {
                    let tail_ms = if turn_summary {
                        i64::try_from(speed.and_then(|m| m.duration_ms).unwrap_or(0)).unwrap_or(0)
                    } else {
                        0
                    };
                    Some(ts.saturating_add(tail_ms))
                }
                Row::User { at, .. } => *at,
                _ => None,
            })
        })
        .flatten();

    // Include the preceding User turn timestamp for settled whole-turn folds
    // (or when no member row carries a timestamp) so elapsed time matches
    // wall-clock turn duration from prompt send to final answer.
    if range.start > 0
        && let Some(Row::User {
            at: Some(user_ts), ..
        }) = rows.get(range.start - 1)
        && (turn_summary || started_at.is_none())
        && settled_at.is_none_or(|end| *user_ts <= end)
    {
        started_at = Some(started_at.map_or(*user_ts, |prev| prev.min(*user_ts)));
    }

    let has_trailing_thought = trailing_thought_row.is_some();
    let step_count = visible_count + usize::from(has_trailing_thought);
    let thinking_only = any_thinking && !any_tool && !any_commentary;
    let kind = if all_codemode && visible_count > 0 && !has_trailing_thought {
        GroupKind::Scripts(visible_count)
    } else if all_tools && visible_count > 0 && !has_trailing_thought {
        GroupKind::ToolCalls(visible_count)
    } else {
        GroupKind::Worked(step_count)
    };

    WorkGroup {
        anchor: range.start,
        members,
        kind,
        live: is_live,
        failed_count,
        duration_ms,
        started_at,
        settled_at,
        trailing_thought_row,
        turn_summary: turn_summary && !is_live,
        thinking_only,
        step_count,
    }
}

/// Projects one user turn slice (`turn_start..turn_end`, containing no `Row::User`).
fn project_turn(rows: &[Row], turn: Range<usize>, running: bool, items: &mut Vec<DisplayItem>) {
    if turn.is_empty() {
        return;
    }

    let is_live_turn = running && turn.end == rows.len();

    // 1. Collect completed final assistant reply anchors in this turn.
    let mut anchors: HashSet<usize> = HashSet::new();
    for i in turn.clone() {
        if is_completed_final_assistant(&rows[i]) {
            anchors.insert(i);
        }
    }

    // Settled-turn fallback: if the provider omitted `stopReason` and `phase`
    // (or emitted only a `commentary` block at the very end with no following
    // work or barriers), keep the trailing visible reply anchored.
    if !is_live_turn
        && let Some(last_prose) = turn
            .clone()
            .rev()
            .find(|&i| is_visible_assistant_prose(&rows[i]))
        && !anchors.contains(&last_prose)
    {
        let has_trailing_rows = ((last_prose + 1)..turn.end).any(|i| !is_empty_assistant(&rows[i]));
        if !has_trailing_rows {
            anchors.insert(last_prose);
        }
    }

    // 2. For each completed final reply anchor, walk backward across foldable
    //    pre-answer work (tools, thinking, and intermediate commentary) up to
    //    the previous anchor or any barrier.
    let mut sorted_anchors: Vec<usize> = anchors.iter().copied().collect();
    sorted_anchors.sort_unstable();

    let mut folded_cycles: HashMap<usize, (usize, Option<usize>)> = HashMap::new();
    for (cycle_idx, &anchor) in sorted_anchors.iter().enumerate() {
        let floor = if cycle_idx > 0 {
            sorted_anchors[cycle_idx - 1] + 1
        } else {
            turn.start
        };
        let mut fold_start = anchor;
        while fold_start > floor {
            let cand = fold_start - 1;
            let row = &rows[cand];
            if is_empty_assistant(row) || is_pure_work_row(row) {
                if is_live_row(row) {
                    break;
                }
                fold_start = cand;
            } else if is_visible_assistant_prose(row) && !anchors.contains(&cand) {
                fold_start = cand;
            } else {
                break;
            }
        }

        let trimmed = trim_empty_edges(rows, fold_start..anchor);
        let mut visible_count = 0usize;
        let mut has_commentary = false;
        for idx in trimmed.clone() {
            if is_empty_assistant(&rows[idx]) {
                continue;
            }
            visible_count += 1;
            if is_visible_assistant_prose(&rows[idx]) {
                has_commentary = true;
            }
        }
        let anchor_has_thinking = matches!(
            &rows[anchor],
            Row::Assistant { thinking, .. } if thinking.iter().any(|s| !s.trim().is_empty())
        );
        // Fold multi-step cycles (>= 2 visible steps), pre-answer commentary, or
        // pre-answer work followed by a final reply that also has its own thinking
        // (absorbing that trailing thinking so two folded bars never stack).
        if visible_count >= 2
            || (visible_count == 1 && (has_commentary || anchor_has_thinking))
        {
            let trailing_thought = anchor_has_thinking.then_some(anchor);
            folded_cycles.insert(trimmed.start, (trimmed.end, trailing_thought));
        }
    }

    // 3. Emit items in order: completed-cycle groups first, then contiguous
    //    pure-work runs (e.g. live work or work not followed by a final reply).
    let mut i = turn.start;
    while i < turn.end {
        if let Some(&(cycle_end, trailing_thought)) = folded_cycles.get(&i) {
            items.push(DisplayItem::Group(build_work_group(
                rows,
                i..cycle_end,
                false,
                trailing_thought,
                true,
            )));
            i = cycle_end;
            continue;
        }

        if !is_pure_work_row(&rows[i]) {
            items.push(DisplayItem::Row(i));
            i += 1;
            continue;
        }

        let start = i;
        let mut scan_end = i;
        while scan_end < turn.end
            && !folded_cycles.contains_key(&scan_end)
            && (is_pure_work_row(&rows[scan_end]) || is_empty_assistant(&rows[scan_end]))
        {
            scan_end += 1;
        }
        let trimmed = trim_empty_edges(rows, start..scan_end);
        let visible_count = trimmed
            .clone()
            .filter(|&idx| !is_empty_assistant(&rows[idx]))
            .count();

        if visible_count < 2 {
            for idx in start..scan_end {
                items.push(DisplayItem::Row(idx));
            }
        } else {
            let trailing_streaming = (trimmed.end..scan_end).any(|idx| is_live_row(&rows[idx]));
            let live = trailing_streaming || (running && scan_end == rows.len());
            items.push(DisplayItem::Group(build_work_group(
                rows,
                trimmed.clone(),
                live,
                None,
                false,
            )));
            for idx in trimmed.end..scan_end {
                items.push(DisplayItem::Row(idx));
            }
        }
        i = scan_end;
    }
}

/// Groups completed-turn work cycles (including pre-tool commentary) and
/// contiguous runs of >= 2 pure work rows into `DisplayItem::Group`, keeping
/// every user message, completed final assistant reply, summary, notice,
/// dialog, error, and standalone step as `DisplayItem::Row`.
pub(super) fn project(rows: &[Row], running: bool) -> Vec<DisplayItem> {
    let mut items = Vec::with_capacity(rows.len());
    let mut segment_start = 0usize;

    for (index, row) in rows.iter().enumerate() {
        if matches!(row, Row::User { .. }) {
            project_turn(rows, segment_start..index, running, &mut items);
            items.push(DisplayItem::Row(index));
            segment_start = index + 1;
        }
    }
    project_turn(rows, segment_start..rows.len(), running, &mut items);
    items
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::chat::{Tone, ToolCall, ToolLog};

    fn user_row() -> Row {
        Row::User {
            text: "hi".into(),
            steering: false,
            images: Vec::new(),
            at: None,
        }
    }

    fn thought_row() -> Row {
        Row::Assistant {
            at: None,
            text: String::new(),
            thinking: vec!["**Checking files**\nLet me inspect.".into()],
            streaming: false,
            error: None,
            thought_overrides: BTreeMap::new(),
            speed: None,
            phase: None,
            has_sibling_tool_call: true,
            stop_reason: Some(StopReason::ToolUse),
            split_prelude: false,
        }
    }

    fn empty_assistant_row(streaming: bool) -> Row {
        Row::Assistant {
            at: None,
            text: String::new(),
            thinking: Vec::new(),
            streaming,
            error: None,
            thought_overrides: BTreeMap::new(),
            speed: None,
            phase: None,
            has_sibling_tool_call: true,
            stop_reason: (!streaming).then_some(StopReason::ToolUse),
            split_prelude: false,
        }
    }

    fn commentary_row(
        text: &str,
        phase: Option<AssistantPhase>,
        has_sibling_tool_call: bool,
        stop_reason: Option<StopReason>,
    ) -> Row {
        Row::Assistant {
            at: None,
            text: text.into(),
            thinking: Vec::new(),
            streaming: false,
            error: None,
            thought_overrides: BTreeMap::new(),
            speed: None,
            phase,
            has_sibling_tool_call,
            stop_reason,
            split_prelude: false,
        }
    }

    fn prose_row() -> Row {
        Row::Assistant {
            at: None,
            text: "All done!".into(),
            thinking: Vec::new(),
            streaming: false,
            error: None,
            thought_overrides: BTreeMap::new(),
            speed: None,
            phase: Some(AssistantPhase::FinalAnswer),
            has_sibling_tool_call: false,
            stop_reason: Some(StopReason::Stop),
            split_prelude: false,
        }
    }

    fn tool_row(name: &str, status: ToolStatus) -> Row {
        Row::Tool {
            name: name.to_string(),
            detail: String::new(),
            call: ToolCall::default(),
            file: None,
            status,
            output: String::new(),
            images: Vec::new(),
            expanded: None,
            view: None,
            log: Box::new(ToolLog {
                duration_ms: Some(120),
                ..ToolLog::default()
            }),
            links: Vec::new(),
            diff_stats: None,
            codemode_details: None,
            assistant_speed: None,
        }
    }

    #[test]
    fn groups_mixed_work_steps_and_script_runs_like_pie() {
        let rows = vec![
            user_row(),
            tool_row("codemode", ToolStatus::Done),
            thought_row(),
            tool_row("codemode", ToolStatus::Done),
            thought_row(),
            prose_row(),
            tool_row("codemode", ToolStatus::Done),
            tool_row("codemode", ToolStatus::Failed),
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 4);
        assert_eq!(projected[0], DisplayItem::Row(0));
        match &projected[1] {
            DisplayItem::Group(group) => {
                assert_eq!(group.anchor, 1);
                assert_eq!(group.members, vec![1, 2, 3, 4]);
                assert_eq!(group.kind, GroupKind::Worked(4));
                assert!(!group.live);
                assert_eq!(group.duration_ms, 240);
            }
            other => panic!("expected Worked group, got {other:?}"),
        }
        assert_eq!(projected[2], DisplayItem::Row(5));
        match &projected[3] {
            DisplayItem::Group(group) => {
                assert_eq!(group.anchor, 6);
                assert_eq!(group.members, vec![6, 7]);
                assert_eq!(group.kind, GroupKind::Scripts(2));
                assert_eq!(group.failed_count, 1);
                assert!(!group.live);
            }
            other => panic!("expected Scripts group, got {other:?}"),
        }
    }

    #[test]
    fn keeps_single_tool_unfolded_and_marks_running_tail_live() {
        let rows = vec![
            user_row(),
            tool_row("codemode", ToolStatus::Done),
            prose_row(),
            tool_row("read", ToolStatus::Done),
            tool_row("bash", ToolStatus::Running),
        ];

        let projected = project(&rows, true);
        assert_eq!(projected.len(), 4);
        assert_eq!(projected[1], DisplayItem::Row(1));
        match &projected[3] {
            DisplayItem::Group(group) => {
                assert_eq!(group.kind, GroupKind::ToolCalls(2));
                assert!(group.live);
            }
            other => panic!("expected live ToolCalls group, got {other:?}"),
        }
    }

    #[test]
    fn folds_mid_turn_commentary_into_single_work_group_above_final_reply() {
        let rows = vec![
            user_row(),
            thought_row(),
            tool_row("read", ToolStatus::Done),
            tool_row("read", ToolStatus::Done),
            tool_row("read", ToolStatus::Done),
            commentary_row(
                "Updating index.css and App.css to deep sea blue.",
                Some(AssistantPhase::Commentary),
                true,
                Some(StopReason::ToolUse),
            ),
            tool_row("edit", ToolStatus::Done),
            tool_row("edit", ToolStatus::Done),
            tool_row("bash", ToolStatus::Done),
            tool_row("browser", ToolStatus::Done),
            prose_row(),
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 3);
        assert_eq!(projected[0], DisplayItem::Row(0));
        match &projected[1] {
            DisplayItem::Group(group) => {
                assert_eq!(group.anchor, 1);
                assert_eq!(group.members, vec![1, 2, 3, 4, 5, 6, 7, 8, 9]);
                assert_eq!(group.kind, GroupKind::Worked(9));
                assert!(!group.live);
                assert_eq!(group.duration_ms, 840);
            }
            other => panic!("expected single merged Worked group, got {other:?}"),
        }
        assert_eq!(projected[2], DisplayItem::Row(10));
    }

    #[test]
    fn keeps_live_commentary_visible_until_final_reply_settles() {
        let rows = vec![
            user_row(),
            thought_row(),
            tool_row("read", ToolStatus::Done),
            commentary_row(
                "Now editing the CSS files.",
                Some(AssistantPhase::Commentary),
                true,
                Some(StopReason::ToolUse),
            ),
            tool_row("edit", ToolStatus::Done),
            tool_row("bash", ToolStatus::Running),
        ];

        let projected = project(&rows, true);
        assert_eq!(projected.len(), 4);
        assert_eq!(projected[0], DisplayItem::Row(0));
        assert!(matches!(
            &projected[1],
            DisplayItem::Group(WorkGroup {
                kind: GroupKind::Worked(2),
                live: false,
                ..
            })
        ));
        // Commentary stays visible while tools are still running.
        assert_eq!(projected[2], DisplayItem::Row(3));
        assert!(matches!(
            &projected[3],
            DisplayItem::Group(WorkGroup {
                kind: GroupKind::ToolCalls(2),
                live: true,
                ..
            })
        ));
    }

    #[test]
    fn preserves_earlier_completed_final_reply_before_async_followup() {
        let rows = vec![
            user_row(),
            tool_row("bash", ToolStatus::Done),
            tool_row("read", ToolStatus::Done),
            prose_row(), // First completed final answer (barrier)
            tool_row("read", ToolStatus::Done),
            tool_row("edit", ToolStatus::Done),
            prose_row(), // Second completed final answer after async wake-up
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 5);
        assert_eq!(projected[0], DisplayItem::Row(0));
        assert!(matches!(
            &projected[1],
            DisplayItem::Group(WorkGroup {
                kind: GroupKind::ToolCalls(2),
                ..
            })
        ));
        assert_eq!(projected[2], DisplayItem::Row(3));
        assert!(matches!(
            &projected[3],
            DisplayItem::Group(WorkGroup {
                kind: GroupKind::ToolCalls(2),
                ..
            })
        ));
        assert_eq!(projected[4], DisplayItem::Row(6));
    }

    #[test]
    fn folds_legacy_unannotated_commentary_before_settled_trailing_reply() {
        let rows = vec![
            user_row(),
            commentary_row("Checking files first.", None, false, None),
            tool_row("read", ToolStatus::Done),
            commentary_row("All checks passed.", None, false, None),
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 3);
        assert_eq!(projected[0], DisplayItem::Row(0));
        match &projected[1] {
            DisplayItem::Group(group) => {
                assert_eq!(group.anchor, 1);
                assert_eq!(group.members, vec![1, 2]);
                assert_eq!(group.kind, GroupKind::Worked(2));
            }
            other => panic!("expected Worked(2) group, got {other:?}"),
        }
        assert_eq!(projected[2], DisplayItem::Row(3));
    }

    #[test]
    fn folds_single_commentary_step_above_final_reply() {
        let rows = vec![
            user_row(),
            commentary_row(
                "Narrowed scope to two CSS files.",
                Some(AssistantPhase::Commentary),
                false,
                Some(StopReason::Stop),
            ),
            prose_row(),
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 3);
        assert_eq!(projected[0], DisplayItem::Row(0));
        match &projected[1] {
            DisplayItem::Group(group) => {
                assert_eq!(group.anchor, 1);
                assert_eq!(group.members, vec![1]);
                assert_eq!(group.kind, GroupKind::Worked(1));
                assert!(!group.live);
            }
            other => panic!("expected Worked(1) group, got {other:?}"),
        }
        assert_eq!(projected[2], DisplayItem::Row(2));
    }

    #[test]
    fn keeps_trailing_commentary_visible_when_no_final_reply_follows() {
        let rows = vec![
            user_row(),
            tool_row("read", ToolStatus::Done),
            tool_row("edit", ToolStatus::Done),
            commentary_row(
                "Only commentary was emitted.",
                Some(AssistantPhase::Commentary),
                false,
                Some(StopReason::Stop),
            ),
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 3);
        assert_eq!(projected[0], DisplayItem::Row(0));
        assert!(matches!(
            &projected[1],
            DisplayItem::Group(WorkGroup {
                kind: GroupKind::ToolCalls(2),
                ..
            })
        ));
        assert_eq!(projected[2], DisplayItem::Row(3));
    }

    #[test]
    fn bridges_empty_assistant_rows_without_inflating_counts() {
        let rows = vec![
            user_row(),
            empty_assistant_row(false),
            tool_row("read", ToolStatus::Done),
            empty_assistant_row(false),
            tool_row("edit", ToolStatus::Done),
            prose_row(),
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 4);
        assert_eq!(projected[0], DisplayItem::Row(0));
        assert_eq!(projected[1], DisplayItem::Row(1));
        match &projected[2] {
            DisplayItem::Group(group) => {
                assert_eq!(group.anchor, 2);
                assert_eq!(group.members, vec![2, 3, 4]);
                assert_eq!(group.kind, GroupKind::ToolCalls(2));
                assert!(!group.live);
            }
            other => panic!("expected ToolCalls(2) group, got {other:?}"),
        }
        assert_eq!(projected[3], DisplayItem::Row(5));
    }

    #[test]
    fn stops_folding_at_error_notice_barrier() {
        let rows = vec![
            user_row(),
            tool_row("read", ToolStatus::Done),
            Row::Notice {
                tone: Tone::Error,
                text: "Connection dropped".into(),
            },
            tool_row("edit", ToolStatus::Done),
            tool_row("bash", ToolStatus::Done),
            prose_row(),
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 5);
        assert_eq!(projected[0], DisplayItem::Row(0));
        assert_eq!(projected[1], DisplayItem::Row(1));
        assert_eq!(projected[2], DisplayItem::Row(2));
        assert!(matches!(
            &projected[3],
            DisplayItem::Group(WorkGroup {
                anchor: 3,
                kind: GroupKind::ToolCalls(2),
                ..
            })
        ));
        assert_eq!(projected[4], DisplayItem::Row(5));
    }

    #[test]
    fn treats_sibling_tool_call_as_commentary_even_with_stop_reason_stop() {
        let rows = vec![
            user_row(),
            commentary_row(
                "Inspecting styles.",
                Some(AssistantPhase::FinalAnswer),
                true,
                Some(StopReason::Stop),
            ),
            tool_row("read", ToolStatus::Done),
            prose_row(),
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 3);
        match &projected[1] {
            DisplayItem::Group(group) => {
                assert_eq!(group.anchor, 1);
                assert_eq!(group.members, vec![1, 2]);
                assert_eq!(group.kind, GroupKind::Worked(2));
            }
            other => panic!("expected Worked(2) group, got {other:?}"),
        }
        assert_eq!(projected[2], DisplayItem::Row(3));
    }

    #[test]
    fn absorbs_final_assistant_thinking_into_preceding_work_group() {
        let final_with_thought = Row::Assistant {
            at: None,
            text: "# 代码评审报告".into(),
            thinking: vec!["**代码评审报告**\n准备输出报告。".into()],
            streaming: false,
            error: None,
            thought_overrides: BTreeMap::new(),
            speed: None,
            phase: Some(AssistantPhase::FinalAnswer),
            has_sibling_tool_call: false,
            stop_reason: Some(StopReason::Stop),
            split_prelude: false,
        };
        let rows = vec![
            user_row(),
            tool_row("bash", ToolStatus::Done),
            tool_row("read", ToolStatus::Done),
            final_with_thought,
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 3);
        assert_eq!(projected[0], DisplayItem::Row(0));
        match &projected[1] {
            DisplayItem::Group(group) => {
                assert_eq!(group.anchor, 1);
                assert_eq!(group.members, vec![1, 2]);
                assert_eq!(group.trailing_thought_row, Some(3));
                assert!(projected[1].references_row(3));
                assert!(!projected[1].contains_row(3));
            }
            other => panic!("expected Group absorbing trailing thinking, got {other:?}"),
        }
        assert_eq!(projected[2], DisplayItem::Row(3));
    }

    #[test]
    fn absorbs_final_answer_thinking_into_turn_summary_group() {
        let rows = vec![
            Row::User {
                text: "review".into(),
                steering: false,
                images: Vec::new(),
                at: Some(10_000),
            },
            tool_row("bash", ToolStatus::Done),
            tool_row("read", ToolStatus::Done),
            Row::Assistant {
                at: Some(109_000),
                text: "# 代码评审报告".into(),
                thinking: vec!["**代码评审报告**\n准备输出结论。".into()],
                streaming: false,
                error: None,
                thought_overrides: BTreeMap::new(),
                speed: None,
                phase: Some(AssistantPhase::FinalAnswer),
                has_sibling_tool_call: false,
                stop_reason: Some(StopReason::Stop),
                split_prelude: false,
            },
        ];

        let projected = project(&rows, false);
        assert_eq!(projected.len(), 3);
        assert_eq!(projected[0], DisplayItem::Row(0));
        match &projected[1] {
            DisplayItem::Group(group) => {
                assert!(group.turn_summary);
                assert!(!group.thinking_only);
                assert_eq!(group.trailing_thought_row, Some(3));
                assert_eq!(group.started_at, Some(10_000));
                assert_eq!(group.settled_at, Some(109_000));
                assert_eq!(group.step_count, 3);
            }
            other => panic!("expected turn_summary group, got {other:?}"),
        }
        assert_eq!(projected[2], DisplayItem::Row(3));
    }
}
