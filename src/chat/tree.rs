//! The session tree from RPC `get_entries`, flattened into lines for the tree
//! view. `get_tree` is not used: it nests one level per entry, which a long
//! session pushes past serde_json's recursion limit.
//!
//! Only entries a person cares about become lines: user messages, assistant
//! answers with text, compactions and branch summaries. Tool calls, tool
//! results, model changes and other bookkeeping are folded away; their
//! children attach to the nearest visible ancestor.
//!
//! A linear stretch of conversation stays at one indentation level; only a
//! branch point indents, drawn with `├`/`└` connectors. Of the branches at a
//! point, the one holding the current position comes last, so the active
//! conversation reads straight down to the end of the list.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeKind {
    User,
    Assistant,
    Compaction,
    BranchSummary,
}

/// One column of the drawing to the left of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gutter {
    /// A branch above continues below this line.
    Pipe,
    Blank,
    /// This line starts a branch that has siblings below it.
    Tee,
    /// This line starts the last branch at its point.
    Corner,
}

#[derive(Clone, Debug)]
pub(super) struct TreeLine {
    pub id: String,
    /// Anchor parent entry before this node (skipping passthrough config
    /// entries like `model_change`). Used when checking out *before* a user
    /// message under `pi-rs`'s native `navigate_tree`.
    pub parent_id: Option<String>,
    pub kind: NodeKind,
    /// Full text, for the preview and for editing a user message again.
    pub text: String,
    pub gutter: Vec<Gutter>,
    /// On the path from the root to the current position.
    pub active: bool,
    /// The current position (the last visible entry of the active path).
    pub current: bool,
    pub label: Option<String>,
}

struct Visible {
    id: String,
    parent_id: Option<String>,
    kind: NodeKind,
    text: String,
    label: Option<String>,
    active: bool,
    /// Indices into the node list, in append order.
    children: Vec<usize>,
}

/// Bookkeeping entries that may sit between an assistant reply and the next
/// user prompt without acting as a separate conversation turn anchor.
fn is_passthrough_config_entry(entry_type: Option<&str>) -> bool {
    matches!(
        entry_type,
        Some("model_change" | "thinking_level_change" | "active_tools_change")
    )
}

/// Resolves the checkout anchor immediately before `entry_id`, walking past
/// passthrough config entries when they themselves have a parent.
fn branch_anchor_parent_id<'a>(
    entry_id: &'a str,
    parents: &HashMap<&'a str, Option<&'a str>>,
    entry_types: &HashMap<&'a str, &'a str>,
) -> Option<&'a str> {
    let mut anchor = parents.get(entry_id).copied().flatten()?;
    let mut visited = HashSet::from([entry_id]);
    while is_passthrough_config_entry(entry_types.get(anchor).copied()) {
        if !visited.insert(anchor) {
            break;
        }
        let Some(next) = parents.get(anchor).copied().flatten() else {
            break;
        };
        anchor = next;
    }
    Some(anchor)
}

/// Where to move for a transcript message, without opening the tree.
///
/// The transcript shows the active path, possibly only its end (history
/// before a compaction is not in it), so the message is found by its
/// position among the messages of its kind counted from the last one, and
/// checked by its text; a message at another position with that text is the
/// fallback.
///
/// For an answer the target is the last result of the tools that answer
/// called: they ran and their effects stay on disk, so pi should continue
/// knowing what they returned. `current` says the session is already there.
pub(super) fn jump_target(
    data: &Value,
    kind: NodeKind,
    from_end: usize,
    text: &str,
) -> Option<TreeLine> {
    let (lines, _) = flatten(data);
    let squeezed = |text: &str| -> String { text.split_whitespace().collect() };
    let wanted = squeezed(text);
    let candidates: Vec<&TreeLine> = lines
        .iter()
        .filter(|line| line.active && line.kind == kind)
        .collect();
    let same = |line: &&&TreeLine| squeezed(&line.text) == wanted;
    let mut target = candidates
        .len()
        .checked_sub(from_end + 1)
        .and_then(|index| candidates.get(index))
        .filter(same)
        .or_else(|| candidates.iter().rev().find(same))
        .map(|line| (*line).clone())?;
    if kind == NodeKind::Assistant {
        target.id = after_tool_results(data, &target.id);
        target.current = data["leafId"].as_str() == Some(target.id.as_str());
    }
    Some(target)
}

/// The last tool result that follows the entry `id` on the active path
/// before the next message, or `id` itself when there is none.
fn after_tool_results(data: &Value, id: &str) -> String {
    let entries: HashMap<&str, &Value> = data["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| Some((entry["id"].as_str()?, entry)))
        .collect();
    // From the leaf back to `id`: what follows it, last entry first.
    let mut following = Vec::new();
    let mut cursor = data["leafId"].as_str();
    while let Some(current) = cursor.filter(|current| *current != id) {
        // Bounded in case of a parent cycle.
        if following.len() > entries.len() {
            break;
        }
        following.push(current);
        cursor = entries
            .get(current)
            .and_then(|entry| entry["parentId"].as_str());
    }
    if cursor.is_none() {
        return id.to_string();
    }
    let mut target = id;
    for entry in following.iter().rev() {
        let Some(value) = entries.get(entry) else {
            break;
        };
        match (value["type"].as_str(), value["message"]["role"].as_str()) {
            (Some("message"), Some("toolResult")) => target = entry,
            // The next message or summary ends the answer's turn; other
            // entries (labels, model changes) are bookkeeping in between.
            (Some("message" | "compaction" | "branch_summary"), _) => break,
            _ => {}
        }
    }
    target.to_string()
}

/// Flattens a `get_entries` response. Returns the lines and the index of the
/// current position.
pub(super) fn flatten(data: &Value) -> (Vec<TreeLine>, Option<usize>) {
    let entries = data["entries"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();

    let mut parents: HashMap<&str, Option<&str>> = HashMap::new();
    let mut entry_types: HashMap<&str, &str> = HashMap::new();
    let mut labels: HashMap<&str, &str> = HashMap::new();
    for entry in entries {
        let Some(id) = entry["id"].as_str() else {
            continue;
        };
        let parent = entry["parentId"].as_str().filter(|parent| *parent != id);
        parents.insert(id, parent);
        if let Some(entry_type) = entry["type"].as_str() {
            entry_types.insert(id, entry_type);
        }
        if entry["type"] == "label"
            && let Some(target) = entry["targetId"].as_str()
        {
            match entry["label"].as_str().filter(|label| !label.is_empty()) {
                Some(label) => labels.insert(target, label),
                None => labels.remove(target),
            };
        }
    }

    // The path from the leaf to the root. Bounded in case of a parent cycle.
    let mut active = HashSet::new();
    let mut cursor = data["leafId"].as_str();
    while let Some(id) = cursor {
        if !active.insert(id) {
            break;
        }
        cursor = parents.get(id).copied().flatten();
    }

    let mut nodes = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    let mut entry_parents = Vec::new();
    for entry in entries {
        let Some(id) = entry["id"].as_str() else {
            continue;
        };
        let Some((kind, text)) = describe(entry) else {
            continue;
        };
        index.insert(id, nodes.len());
        entry_parents.push(parents.get(id).copied().flatten());
        nodes.push(Visible {
            id: id.to_string(),
            parent_id: branch_anchor_parent_id(id, &parents, &entry_types).map(str::to_string),
            kind,
            text,
            label: labels.get(id).map(|label| label.to_string()),
            active: active.contains(id),
            children: Vec::new(),
        });
    }

    // Attach each visible node to its nearest visible ancestor.
    let mut nearest: HashMap<&str, Option<usize>> = HashMap::new();
    let mut roots = Vec::new();
    for (child, parent) in entry_parents.into_iter().enumerate() {
        match nearest_visible(parent, &parents, &index, &mut nearest) {
            Some(parent) if parent != child => nodes[parent].children.push(child),
            _ => roots.push(child),
        }
    }

    // Inactive branches first, the active one last.
    let order = |list: &mut Vec<usize>, nodes: &[Visible]| {
        list.sort_by_key(|&node| nodes[node].active);
    };
    order(&mut roots, &nodes);
    for node in 0..nodes.len() {
        let mut children = std::mem::take(&mut nodes[node].children);
        order(&mut children, &nodes);
        nodes[node].children = children;
    }

    let mut lines = Vec::new();
    emit_siblings(&nodes, &roots, &[], &mut lines);

    let current = lines.iter().rposition(|line| line.active);
    if let Some(index) = current {
        lines[index].current = true;
    }
    (lines, current)
}

/// The visible node at or above `start`, walking up through hidden entries.
fn nearest_visible<'a>(
    start: Option<&'a str>,
    parents: &HashMap<&'a str, Option<&'a str>>,
    index: &HashMap<&'a str, usize>,
    memo: &mut HashMap<&'a str, Option<usize>>,
) -> Option<usize> {
    let mut walked = Vec::new();
    let mut cursor = start;
    let found = loop {
        let Some(id) = cursor else { break None };
        if let Some(&found) = memo.get(id) {
            break found;
        }
        if let Some(&found) = index.get(id) {
            break Some(found);
        }
        if walked.len() > parents.len() {
            break None;
        }
        walked.push(id);
        cursor = parents.get(id).copied().flatten();
    };
    for id in walked {
        memo.insert(id, found);
    }
    found
}

fn describe(entry: &Value) -> Option<(NodeKind, String)> {
    match entry["type"].as_str()? {
        "message" => {
            let message = &entry["message"];
            match message["role"].as_str()? {
                "user" => Some((NodeKind::User, crate::sessions::message_text(message))),
                "assistant" => {
                    let blocks: Vec<&Value> = message["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|block| block["type"] == "text")
                        .filter(|block| {
                            block["text"]
                                .as_str()
                                .is_some_and(|text| !text.trim().is_empty())
                        })
                        .collect();
                    if blocks.is_empty() {
                        return None;
                    }
                    let has_tool_call = super::message_has_tool_call(message);
                    let stop_reason = super::parse_stop_reason(message);
                    let mut commentary = Vec::new();
                    let mut final_or_unphased = Vec::new();
                    let mut has_explicit_final = false;
                    for block in &blocks {
                        let text = block["text"].as_str().unwrap_or_default();
                        match super::parse_block_phase(block) {
                            Some(super::AssistantPhase::Commentary) => commentary.push(text),
                            Some(super::AssistantPhase::FinalAnswer) => {
                                has_explicit_final = true;
                                final_or_unphased.push(text);
                            }
                            None => final_or_unphased.push(text),
                        }
                    }
                    let chosen = if !has_tool_call
                        && !commentary.is_empty()
                        && (has_explicit_final
                            || (!final_or_unphased.is_empty()
                                && stop_reason == Some(super::StopReason::Stop)))
                    {
                        final_or_unphased
                    } else {
                        blocks
                            .iter()
                            .filter_map(|block| block["text"].as_str())
                            .collect()
                    };
                    (!chosen.is_empty()).then(|| (NodeKind::Assistant, chosen.join("\n\n")))
                }
                _ => None,
            }
        }
        "compaction" => Some((
            NodeKind::Compaction,
            entry["summary"].as_str().unwrap_or_default().to_string(),
        )),
        "branch_summary" => Some((
            NodeKind::BranchSummary,
            entry["summary"].as_str().unwrap_or_default().to_string(),
        )),
        _ => None,
    }
}

fn emit_siblings(nodes: &[Visible], list: &[usize], gutter: &[Gutter], lines: &mut Vec<TreeLine>) {
    if let [only] = list {
        emit_chain(nodes, *only, gutter.to_vec(), gutter, lines);
        return;
    }
    for (index, &node) in list.iter().enumerate() {
        let last = index + 1 == list.len();
        let mut own = gutter.to_vec();
        own.push(if last { Gutter::Corner } else { Gutter::Tee });
        let mut below = gutter.to_vec();
        below.push(if last { Gutter::Blank } else { Gutter::Pipe });
        emit_chain(nodes, node, own, &below, lines);
    }
}

/// `node` and its single-child descendants share one level; `own` is the
/// gutter of `node` itself, `below` the gutter of everything after it.
fn emit_chain(
    nodes: &[Visible],
    node: usize,
    own: Vec<Gutter>,
    below: &[Gutter],
    lines: &mut Vec<TreeLine>,
) {
    lines.push(line(&nodes[node], own));
    let mut current = node;
    while let [only] = nodes[current].children.as_slice() {
        lines.push(line(&nodes[*only], below.to_vec()));
        current = *only;
    }
    if !nodes[current].children.is_empty() {
        emit_siblings(nodes, &nodes[current].children, below, lines);
    }
}

fn line(node: &Visible, gutter: Vec<Gutter>) -> TreeLine {
    TreeLine {
        id: node.id.clone(),
        parent_id: node.parent_id.clone(),
        kind: node.kind,
        text: node.text.clone(),
        gutter,
        active: node.active,
        current: false,
        label: node.label.clone(),
    }
}

/// The first line of the branch that contains `index` (where its connector
/// is), or the closest branch point above.
pub(super) fn branch_start(lines: &[TreeLine], index: usize) -> usize {
    let depth = lines.get(index).map_or(0, |line| line.gutter.len());
    (0..index)
        .rev()
        .find(|&candidate| {
            let line = &lines[candidate];
            line.gutter.len() < depth
                || (line.gutter.len() == depth
                    && matches!(line.gutter.last(), Some(Gutter::Tee | Gutter::Corner)))
        })
        .unwrap_or(0)
}

/// Sibling branch metadata for an active user message on the current path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct UserBranchInfo {
    /// Entry id of the active user message on the current branch.
    pub active_entry_id: String,
    /// Normalized text fingerprint (whitespace-collapsed) for reliable matching.
    pub text_key: String,
    /// 0-based index of the active sibling within `sibling_leaf_ids`.
    pub current_index: usize,
    /// Leaf entry id to navigate to for each sibling branch (in chronological order).
    pub sibling_leaf_ids: Vec<String>,
}

/// Computes sibling branch switch targets for every active user message in a
/// `get_entries` response. When a parent entry has multiple child user branches,
/// each sibling maps to the newest leaf entry in its subtree so clicking `<`/`>`
/// jumps cleanly into that branch's latest state.
pub(super) fn compute_user_branch_siblings(data: &Value) -> Vec<UserBranchInfo> {
    let entries = data["entries"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if entries.is_empty() {
        return Vec::new();
    }

    let mut parents: HashMap<&str, Option<&str>> = HashMap::new();
    let mut entry_types: HashMap<&str, &str> = HashMap::new();
    let mut children_map: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut user_texts: HashMap<&str, String> = HashMap::new();
    let mut ordered_ids: Vec<&str> = Vec::new();

    for entry in entries {
        let Some(id) = entry["id"].as_str() else {
            continue;
        };
        ordered_ids.push(id);
        let parent = entry["parentId"].as_str().filter(|p| *p != id);
        parents.insert(id, parent);
        if let Some(entry_type) = entry["type"].as_str() {
            entry_types.insert(id, entry_type);
        }
        if let Some(parent_id) = parent {
            children_map.entry(parent_id).or_default().push(id);
        }
        if let Some((NodeKind::User, text)) = describe(entry) {
            user_texts.insert(id, text);
        }
    }

    // Active path from root to leaf.
    let mut active_path: Vec<&str> = Vec::new();
    let mut active_set: HashSet<&str> = HashSet::new();
    let mut cursor = data["leafId"].as_str();
    while let Some(id) = cursor {
        if !active_set.insert(id) {
            break;
        }
        active_path.push(id);
        cursor = parents.get(id).copied().flatten();
    }
    active_path.reverse();

    // Group user entries by their branch anchor parent (skipping passthrough
    // config entries, or root `""` when none exists).
    let mut siblings_by_parent: HashMap<&str, Vec<&str>> = HashMap::new();
    for &id in &ordered_ids {
        if !user_texts.contains_key(id) {
            continue;
        }
        let parent_key = branch_anchor_parent_id(id, &parents, &entry_types).unwrap_or("");
        siblings_by_parent.entry(parent_key).or_default().push(id);
    }

    // Helper: newest visible descendant leaf under `start` (preferring last
    // child in append order while ignoring non-message bookkeeping entries).
    let visible_ids: HashSet<&str> = entries
        .iter()
        .filter_map(|e| {
            let id = e["id"].as_str()?;
            let is_msg = e["type"] == "message"
                || e["type"] == "compaction"
                || e["type"] == "branch_summary";
            is_msg.then_some(id)
        })
        .collect();
    let deepest_leaf = |start: &str| -> String {
        let mut cur = start;
        let mut last_visible = start;
        let mut seen = HashSet::new();
        while seen.insert(cur) {
            if visible_ids.contains(cur) {
                last_visible = cur;
            }
            match children_map.get(cur).and_then(|kids| {
                kids.iter()
                    .rev()
                    .copied()
                    .find(|k| visible_ids.contains(k))
                    .or_else(|| kids.last().copied())
            }) {
                Some(next) => cur = next,
                None => break,
            }
        }
        last_visible.to_string()
    };

    let mut result = Vec::new();
    for id in active_path {
        let Some(text) = user_texts.get(id) else {
            continue;
        };
        let parent_key = branch_anchor_parent_id(id, &parents, &entry_types).unwrap_or("");
        let siblings = siblings_by_parent
            .get(parent_key)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let current_index = siblings.iter().position(|&s| s == id).unwrap_or(0);
        let sibling_leaf_ids = siblings.iter().map(|&s| deepest_leaf(s)).collect();
        let text_key: String = text.split_whitespace().collect();
        result.push(UserBranchInfo {
            active_entry_id: id.to_string(),
            text_key,
            current_index,
            sibling_leaf_ids,
        });
    }
    result
}

/// The next line that starts a branch (has a connector), after `index`.
pub(super) fn next_branch(lines: &[TreeLine], index: usize) -> Option<usize> {
    (index + 1..lines.len()).find(|&candidate| {
        matches!(
            lines[candidate].gutter.last(),
            Some(Gutter::Tee | Gutter::Corner)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn message(id: &str, parent: Option<&str>, role: &str, text: &str) -> Value {
        let content = if role == "assistant" {
            json!([{ "type": "text", "text": text }])
        } else {
            json!(text)
        };
        json!({ "type": "message", "id": id, "parentId": parent, "message": { "role": role, "content": content } })
    }

    /// u1 → a1 → (u2 → a2) | (u3 → tool result → a3), leaf at a3.
    fn sample() -> Value {
        let tool_result = json!({ "type": "message", "id": "t3", "parentId": "u3", "message": { "role": "toolResult", "content": [] } });
        json!({
            "leafId": "a3",
            "entries": [
                message("u1", None, "user", "first"),
                message("a1", Some("u1"), "assistant", "answer"),
                message("u2", Some("a1"), "user", "branch A"),
                message("a2", Some("u2"), "assistant", "answer A"),
                message("u3", Some("a1"), "user", "branch B"),
                tool_result,
                message("a3", Some("t3"), "assistant", "answer B"),
                { "type": "label", "id": "l1", "parentId": "a3", "targetId": "u2", "label": "idea" },
            ],
        })
    }

    #[test]
    fn branches_indent_and_the_active_one_comes_last() {
        let (lines, current) = flatten(&sample());
        let ids: Vec<&str> = lines.iter().map(|line| line.id.as_str()).collect();
        // The tool result is folded away; branch A (inactive) comes first.
        assert_eq!(ids, ["u1", "a1", "u2", "a2", "u3", "a3"]);
        assert_eq!(lines[0].gutter, []);
        assert_eq!(lines[2].gutter, [Gutter::Tee]);
        assert_eq!(lines[3].gutter, [Gutter::Pipe]);
        assert_eq!(lines[4].gutter, [Gutter::Corner]);
        assert_eq!(lines[5].gutter, [Gutter::Blank]);
        assert_eq!(current, Some(5));
        assert!(lines[5].current && lines[4].active && !lines[2].active);
        assert_eq!(lines[2].label.as_deref(), Some("idea"));
    }

    #[test]
    fn transcript_messages_are_found_on_the_active_path() {
        let data = sample();
        let find =
            |kind, from_end, text| jump_target(&data, kind, from_end, text).map(|line| line.id);
        // The active path is u1, a1, u3, a3: branch A is never a match.
        assert_eq!(find(NodeKind::User, 0, "branch B").as_deref(), Some("u3"));
        assert_eq!(find(NodeKind::User, 1, "first").as_deref(), Some("u1"));
        assert_eq!(
            find(NodeKind::Assistant, 1, "answer").as_deref(),
            Some("a1")
        );
        assert_eq!(find(NodeKind::User, 0, "branch A"), None);
        // Whitespace differs between a streamed answer and the stored one.
        assert_eq!(
            find(NodeKind::Assistant, 0, "answer\n\nB").as_deref(),
            Some("a3")
        );
        // A wrong position (rows the tree does not have) falls back to the text.
        assert_eq!(find(NodeKind::User, 5, "first").as_deref(), Some("u1"));
    }

    #[test]
    fn a_jump_to_an_answer_keeps_the_results_of_its_tools() {
        let result = |id: &str, parent: &str| json!({ "type": "message", "id": id, "parentId": parent, "message": { "role": "toolResult", "content": [] } });
        // u1 → a1 (calls two tools) → r1 → r2 → model change → a2 → u2 → a3.
        let data = json!({
            "leafId": "a3",
            "entries": [
                message("u1", None, "user", "fix it"),
                message("a1", Some("u1"), "assistant", "looking"),
                result("r1", "a1"),
                result("r2", "r1"),
                { "type": "model_change", "id": "m1", "parentId": "r2" },
                message("a2", Some("m1"), "assistant", "fixed"),
                message("u2", Some("a2"), "user", "thanks"),
                message("a3", Some("u2"), "assistant", "welcome"),
            ],
        });
        let jump =
            |from_end, text| jump_target(&data, NodeKind::Assistant, from_end, text).unwrap();
        assert_eq!(jump(2, "looking").id, "r2");
        assert_eq!(jump(1, "fixed").id, "a2");
        assert!(!jump(1, "fixed").current);
        // The last answer is where the session already is.
        assert!(jump(0, "welcome").current);
        // A user message is never moved past: the session goes to before it.
        let user = jump_target(&data, NodeKind::User, 0, "thanks").unwrap();
        assert_eq!((user.id.as_str(), user.current), ("u2", false));
    }

    #[test]
    fn a_long_linear_session_flattens() {
        let mut entries = Vec::new();
        let mut parent: Option<String> = None;
        for index in 0..5000 {
            let id = format!("m{index}");
            let role = if index % 2 == 0 { "user" } else { "assistant" };
            entries.push(message(&id, parent.as_deref(), role, "text"));
            parent = Some(id);
        }
        let data = json!({ "leafId": parent, "entries": entries });
        let (lines, current) = flatten(&data);
        assert_eq!(lines.len(), 5000);
        assert_eq!(current, Some(4999));
        assert!(lines.iter().all(|line| line.gutter.is_empty()));
    }

    #[test]
    fn branch_keys_jump_between_branch_starts() {
        let (lines, _) = flatten(&sample());
        assert_eq!(next_branch(&lines, 0), Some(2));
        assert_eq!(next_branch(&lines, 2), Some(4));
        assert_eq!(branch_start(&lines, 5), 4);
        assert_eq!(branch_start(&lines, 3), 2);
    }

    #[test]
    fn mixed_phase_assistant_entry_matches_final_answer_text() {
        let data = json!({
            "leafId": "a1",
            "entries": [
                message("u1", None, "user", "summarize"),
                {
                    "type": "message",
                    "id": "a1",
                    "parentId": "u1",
                    "message": {
                        "role": "assistant",
                        "stopReason": "stop",
                        "content": [
                            { "type": "text", "text": "Reviewing changes.", "phase": "commentary" },
                            { "type": "text", "text": "All done.", "phase": "final_answer" }
                        ]
                    }
                }
            ]
        });
        let target = jump_target(&data, NodeKind::Assistant, 0, "All done.").unwrap();
        assert_eq!(target.id, "a1");
        assert_eq!(target.text, "All done.");
    }

    #[test]
    fn computes_sibling_branches_for_active_user_messages() {
        let siblings = compute_user_branch_siblings(&sample());
        assert_eq!(siblings.len(), 2);
        assert_eq!(siblings[0].active_entry_id, "u1");
        assert_eq!(siblings[0].sibling_leaf_ids.len(), 1);
        assert_eq!(siblings[1].active_entry_id, "u3");
        assert_eq!(siblings[1].current_index, 1);
        assert_eq!(siblings[1].sibling_leaf_ids, vec!["a2", "a3"]);
    }

    #[test]
    fn user_jump_target_resolves_parent_anchor_skipping_config_entries() {
        let data = json!({
            "leafId": "a2_alt",
            "entries": [
                { "type": "model_change", "id": "m0", "parentId": null },
                message("u1", Some("m0"), "user", "first"),
                message("a1", Some("u1"), "assistant", "reply 1"),
                { "type": "model_change", "id": "m1", "parentId": "a1" },
                { "type": "thinking_level_change", "id": "t1", "parentId": "m1" },
                message("u2", Some("t1"), "user", "original"),
                message("a2", Some("u2"), "assistant", "reply 2"),
                message("u2_alt", Some("a1"), "user", "edited"),
                message("a2_alt", Some("u2_alt"), "assistant", "reply 2 alt"),
            ],
        });

        let u1 = jump_target(&data, NodeKind::User, 1, "first").unwrap();
        assert_eq!(u1.id, "u1");
        assert_eq!(u1.parent_id.as_deref(), Some("m0"));

        let u2_alt = jump_target(&data, NodeKind::User, 0, "edited").unwrap();
        assert_eq!(u2_alt.id, "u2_alt");
        assert_eq!(u2_alt.parent_id.as_deref(), Some("a1"));

        let (lines, _) = flatten(&data);
        let u2 = lines.iter().find(|line| line.id == "u2").unwrap();
        assert_eq!(u2.parent_id.as_deref(), Some("a1"));

        // Both branches group together despite passthrough config entries before `u2`.
        let siblings = compute_user_branch_siblings(&data);
        assert_eq!(siblings.len(), 2);
        assert_eq!(siblings[1].active_entry_id, "u2_alt");
        assert_eq!(siblings[1].current_index, 1);
        assert_eq!(siblings[1].sibling_leaf_ids, vec!["a2", "a2_alt"]);

        // A user message at the absolute root (no parent entry) has no parent anchor.
        let root_only = json!({
            "leafId": "a1",
            "entries": [
                message("u1", None, "user", "solo"),
                message("a1", Some("u1"), "assistant", "answer"),
            ],
        });
        let solo = jump_target(&root_only, NodeKind::User, 0, "solo").unwrap();
        assert_eq!(solo.parent_id, None);
    }
}
