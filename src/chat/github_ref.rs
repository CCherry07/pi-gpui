//! `#` GitHub Pull Request and Issue completion powered by `gh` CLI.
//!
//! Scans for `#query` tokens (ignoring Markdown headings like `##` or `# `),
//! queries `gh pr list` / `gh issue list` off the UI thread with per-workspace
//! caching, and attaches a structured `PromptContext::GitHubRef` chip on accept.

use std::ops::Range;
use std::path::Path;
use std::process::Command;

use gpui::{FontWeight, div, prelude::*, px};
use serde_json::Value;

use super::context_chips::PromptContextKind;
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GitHubRefItem {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub url: String,
    pub is_pr: bool,
}

impl GitHubRefItem {
    pub fn token(&self) -> String {
        format!("#{}", self.number)
    }

    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return true;
        }
        self.number.to_string().contains(&q) || self.title.to_ascii_lowercase().contains(&q)
    }

    pub fn context_heading(&self) -> String {
        if self.is_pr {
            format!("PR #{}", self.number)
        } else {
            format!("Issue #{}", self.number)
        }
    }

    pub fn context_body(&self) -> String {
        let kind = if self.is_pr { "Pull Request" } else { "Issue" };
        let mut out = format!("{kind} #{}: {} [{}]", self.number, self.title, self.state);
        if !self.url.is_empty() {
            out.push('\n');
            out.push_str(&self.url);
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub(super) enum GitHubRefState {
    #[default]
    Unloaded,
    Loading,
    Loaded(Vec<GitHubRefItem>),
}

/// Detects an active `#query` token immediately preceding `cursor` (byte offset).
/// Ignores Markdown headings (`##` or `#` followed by space).
pub(super) fn active_hash_trigger(text: &str, cursor: usize) -> Option<(Range<usize>, String)> {
    let cursor = cursor.min(text.len());
    if cursor == 0 {
        return None;
    }
    let before = &text[..cursor];
    let token_start = before
        .rfind(|ch: char| ch.is_whitespace())
        .map_or(0, |pos| pos + before[pos..].chars().next().map_or(1, char::len_utf8));
    let token = &before[token_start..];
    let query = token.strip_prefix('#')?;
    // Do not trigger on Markdown heading hashes (`##`, `###`).
    if query.starts_with('#') {
        return None;
    }
    Some((token_start..cursor, query.to_string()))
}

/// Finds all numeric `#123` GitHub reference tokens in `text` for rendering-layer highlight.
pub(crate) fn find_hash_refs(text: &str) -> Vec<Range<usize>> {
    if !text.contains('#') {
        return Vec::new();
    }
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let at_word_start =
            i == 0 || bytes[i - 1].is_ascii_whitespace() || matches!(bytes[i - 1], b'(' | b'[');
        if at_word_start && bytes[i] == b'#' {
            let mut end = i + 1;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            let ends_word = end == bytes.len()
                || (!bytes[end].is_ascii_alphanumeric()
                    && bytes[end] != b'_'
                    && bytes[end] != b'-');
            if end > i + 1 && ends_word {
                out.push(i..end);
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

pub(super) fn parse_gh_json(raw: &str, is_pr: bool) -> Vec<GitHubRefItem> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter_map(|item| {
            let number = item["number"].as_u64()?;
            let title = item["title"].as_str()?.trim().to_string();
            let state = item["state"].as_str().unwrap_or("OPEN").to_string();
            let url = item["url"].as_str().unwrap_or_default().to_string();
            Some(GitHubRefItem {
                number,
                title,
                state,
                url,
                is_pr,
            })
        })
        .collect()
}

pub(super) fn fetch_github_refs(workspace: &Path) -> Vec<GitHubRefItem> {
    if remote_path::is_remote(workspace) || !workspace.exists() {
        return Vec::new();
    }
    let mut all = Vec::new();
    for (subcmd, is_pr) in [("pr", true), ("issue", false)] {
        if let Ok(output) = Command::new("gh")
            .current_dir(workspace)
            .args([
                subcmd,
                "list",
                "--limit",
                "15",
                "--json",
                "number,title,state,url",
            ])
            .output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            all.extend(parse_gh_json(&stdout, is_pr));
        }
    }
    all
}

impl ChatView {
    pub(super) fn github_ref_token(&self, cx: &App) -> Option<(Range<usize>, String)> {
        if self.dialog.is_some() || remote_path::is_remote(&self.workspace) {
            return None;
        }
        let composer = self.composer.read(cx);
        let text = composer.text();
        if self.github_ref_dismissed.as_ref() == Some(&text) {
            return None;
        }
        let cursor = composer.cursor_byte_offset();
        active_hash_trigger(&text, cursor)
    }

    pub(super) fn ensure_github_refs(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.github_ref_state, GitHubRefState::Unloaded) {
            return;
        }
        self.github_ref_state = GitHubRefState::Loading;
        let workspace = self.workspace.clone();
        let task = cx.background_spawn(async move { fetch_github_refs(&workspace) });
        self._github_ref_task = cx.spawn(async move |this, cx| {
            let items = task.await;
            this.update(cx, |this, cx| {
                this.github_ref_state = GitHubRefState::Loaded(items);
                cx.notify();
            })
            .ok();
        });
    }

    pub(super) fn github_ref_loading_visible(&self, cx: &App) -> bool {
        matches!(self.github_ref_state, GitHubRefState::Loading)
            && self.github_ref_token(cx).is_some()
    }

    pub(super) fn move_github_ref_highlight(&mut self, delta: isize, cx: &mut Context<Self>) -> bool {
        let count = self.github_ref_matches(cx).len();
        if count == 0 {
            return false;
        }
        self.github_ref_highlight =
            (self.github_ref_highlight as isize + delta).rem_euclid(count as isize) as usize;
        cx.notify();
        true
    }

    pub(super) fn github_ref_matches(&self, cx: &App) -> Vec<usize> {
        let Some((_, query)) = self.github_ref_token(cx) else {
            return Vec::new();
        };
        let GitHubRefState::Loaded(items) = &self.github_ref_state else {
            return Vec::new();
        };
        items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.matches(&query))
            .take(24)
            .map(|(idx, _)| idx)
            .collect()
    }

    pub(super) fn accept_github_ref(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some((range, _)) = self.github_ref_token(cx) else {
            return;
        };
        let item = match &self.github_ref_state {
            GitHubRefState::Loaded(items) => items.get(index).cloned(),
            _ => None,
        };
        let Some(item) = item else {
            return;
        };
        let token = format!("{} ", item.token());
        self.composer.update(cx, |composer, cx| {
            composer.replace_byte_range(range, &token, cx);
        });
        self.append_composer_context(
            PromptContextKind::GitHubRef,
            Some(item.context_heading()),
            item.context_body(),
            cx,
        );
        self.github_ref_highlight = 0;
        self.github_ref_dismissed = None;
        cx.notify();
    }

    pub(super) fn render_github_ref_menu(
        &self,
        matches: &[usize],
        loading: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        let items = match &self.github_ref_state {
            GitHubRefState::Loaded(items) => items.as_slice(),
            _ => &[],
        };
        let highlighted = self
            .github_ref_highlight
            .min(matches.len().saturating_sub(1));

        let body: AnyElement = if matches.is_empty() && loading {
            h_flex()
                .h(ui_px(34., cx))
                .px(px(12.))
                .gap(px(8.))
                .child(Spinner::new().size(IconSize::XSmall).color(Color::Muted))
                .child(
                    Label::new(t!("gh-ref-loading"))
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                )
                .into_any_element()
        } else {
            let mut children: Vec<AnyElement> = Vec::new();
            let mut last_pr: Option<bool> = None;
            for (pos, &idx) in matches.iter().enumerate() {
                let Some(item) = items.get(idx) else {
                    continue;
                };
                if last_pr != Some(item.is_pr) {
                    last_pr = Some(item.is_pr);
                    children.push(
                        div()
                            .px(px(10.))
                            .pt(px(if pos == 0 { 2. } else { 6. }))
                            .pb(px(2.))
                            .child(
                                Label::new(if item.is_pr {
                                    t!("gh-ref-group-prs")
                                } else {
                                    t!("gh-ref-group-issues")
                                })
                                .size(LabelSize::XSmall)
                                .weight(FontWeight::SEMIBOLD)
                                .color(Color::Placeholder),
                            )
                            .into_any_element(),
                    );
                }
                let active = pos == highlighted;
                children.push(
                    h_flex()
                        .id(("gh-ref-row", idx))
                        .h(ui_px(30., cx))
                        .px(px(10.))
                        .gap(px(8.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .when(active, |this| this.bg(colors.element_active))
                        .hover(|style| style.bg(colors.element_hover))
                        .on_click(cx.listener(move |this, _, _, cx| this.accept_github_ref(idx, cx)))
                        .child(
                            Icon::new(if item.is_pr {
                                IconName::Fork
                            } else {
                                IconName::Info
                            })
                            .size(IconSize::XSmall)
                            .color(if item.is_pr {
                                Color::Accent
                            } else {
                                Color::Muted
                            }),
                        )
                        .child(
                            Label::new(item.token())
                                .size(LabelSize::Small)
                                .weight(FontWeight::MEDIUM)
                                .monospace(),
                        )
                        .child(
                            div().flex_1().min_w(px(0.)).child(
                                Label::new(item.title.clone())
                                    .size(LabelSize::Small)
                                    .color(Color::Muted)
                                    .truncate(),
                            ),
                        )
                        .into_any_element(),
                );
            }
            div()
                .id("gh-ref-entries")
                .max_h(ui_px(260., cx))
                .overflow_y_scroll()
                .p(px(4.))
                .children(children)
                .into_any_element()
        };

        gpuicn::theme::primitives::surface::popover(
            v_flex()
                .absolute()
                .left_0()
                .right_0()
                .bottom_full()
                .mb(px(6.))
                .occlude()
                .overflow_hidden(),
            cx.ui_theme(),
        )
            .child(body)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_hash_triggers_and_ignores_markdown_headings() {
        assert_eq!(
            active_hash_trigger("Look at #42", 11),
            Some((8..11, "42".to_string()))
        );
        assert_eq!(active_hash_trigger("#", 1), Some((0..1, String::new())));
        assert_eq!(active_hash_trigger("## Heading", 2), None);
        assert_eq!(active_hash_trigger("# Heading", 9), None);
    }

    #[test]
    fn finds_numeric_hash_refs_only() {
        let text = "Fix #42 and #108, ignore ##12 and #abc";
        let refs = find_hash_refs(text);
        let tokens: Vec<&str> = refs.into_iter().map(|r| &text[r]).collect();
        assert_eq!(tokens, vec!["#42", "#108"]);
    }

    #[test]
    fn parses_gh_cli_json_items() {
        let raw = r#"[{"number":12,"title":"Add feature","state":"OPEN","url":"https://github.com/o/r/pull/12"}]"#;
        let items = parse_gh_json(raw, true);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].number, 12);
        assert!(items[0].is_pr);
        assert!(items[0].matches("feat"));
        assert!(items[0].matches("12"));
    }
}
