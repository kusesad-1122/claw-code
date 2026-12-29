//! Full 1:1 Codex-style GitHub Pull Request Code Review page (`代码审查`):
//! - Left column: `代码审查` header, refresh + filter toggle (`已打开` / `已关闭` / `全部` / `本地`),
//!   `搜索或粘贴 Pull Request 链接`, `置顶` + `我创建的` PR lists with circular avatars & timestamps.
//! - Right column:
//!   - Top bar: `概览 | 差异 +add -del` segmented pill, `💬 N` (left icon + unread dot + comment popover),
//!     `...` more menu (`自动换行` / `词级差异` / `隐藏导入内容` / `默认折叠测试文件` / `在侧边栏置顶` /
//!     `复制 GitHub 链接` / `在 GitHub 中打开`), `合并 ⌄` menu.
//!   - `差异` sub-toolbar (`[split/unified]`, `[折叠全部差异]`, `[...]`, right `[PanelRight]`) + `pr_diff.rs`.
//!   - `概览` status card with `已打开 ⌄` state popover (`草稿`/`已打开`/`已关闭`), `#N`, expandable
//!     `合并冲突 ⌃` + `修复 ›`, expandable `+ 请求审查 ⌃` tree + `...` reviewer search popover,
//!     CI status, and labels row + `+` `应用标签` popover.
//!   - Inline expandable bottom composer (`私下审查此内容` <-> `正在审查 repo #N ⌄` + `ⓘ 合并冲突 - PR #N`).

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, Ui, Vec2,
};

use crate::icons::{BrandIcon, IconStore, VecIcon, compact_tooltip, icon_button, paint_icon};
use crate::local_data::{GitReviewReport, home_dir};
use crate::markdown::render_markdown;
use crate::pages::{PageAction, render_review_page};
use crate::pr_diff::{DiffAction, DiffViewPrefs, parse_unified_diff, render_pr_diff_files};
use crate::theme::{Palette, strong_text};

#[derive(Debug, Clone)]
pub struct PrLabel {
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone)]
pub struct PrComment {
    pub author: String,
    pub body: String,
    pub created_at: String,
    pub resolved: bool,
    pub outdated: bool,
    pub is_bot: bool,
}

#[derive(Debug, Clone)]
pub struct RepoUser {
    pub login: String,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct RepoMeta {
    pub labels: Vec<PrLabel>,
    pub users: Vec<RepoUser>,
}

#[derive(Debug, Clone)]
pub struct PrSummary {
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub author: String,
    pub author_name: String,
    pub avatar_url: String,
    pub head_ref: String,
    pub base_ref: String,
    pub additions: usize,
    pub deletions: usize,
    pub mergeable: String,
    pub state: String,
    pub is_draft: bool,
    pub comments_count: usize,
    pub comments: Vec<PrComment>,
    pub reviewers: Vec<String>,
    pub check_state: String,
    pub updated_at: String,
    pub url: String,
    pub body: String,
    pub labels: Vec<PrLabel>,
}

impl PrSummary {
    fn display_author(&self) -> &str {
        if self.author_name.trim().is_empty() {
            &self.author
        } else {
            &self.author_name
        }
    }

    fn unresolved_count(&self) -> usize {
        self.comments
            .iter()
            .filter(|c| !c.resolved && !c.outdated)
            .count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpenPopup {
    #[default]
    None,
    StateMenu,
    ReviewerSearch,
    LabelPicker,
    Comments,
    MoreMenu,
    DiffDisplayMenu,
    MergeMenu,
    ComposerMenu,
}

#[derive(Debug, Clone, Default)]
pub struct PrReviewState {
    pub loaded: bool,
    pub loading: bool,
    pub error: String,
    pub filter_open: bool,
    pub state_filter: String,
    pub show_local: bool,
    pub search: String,
    pub prs: Vec<PrSummary>,
    pub selected_idx: usize,
    pub diff_tab: bool,
    pub desc_open: bool,
    pub conflict_expanded: bool,
    pub reviewers_expanded: bool,
    pub agents_expanded: bool,
    pub diff_loading: bool,
    pub diff_cache: BTreeMap<String, String>,
    pub diff_prefs: DiffViewPrefs,
    pub avatars: BTreeMap<String, String>,
    pub avatar_inflight: BTreeSet<String>,
    pub repo_meta: BTreeMap<String, RepoMeta>,
    pub repo_meta_inflight: BTreeSet<String>,
    pub pinned_prs: BTreeSet<String>,
    pub open_popup: OpenPopup,
    pub label_search: String,
    pub reviewer_search: String,
    pub comment_tab: u8, // 0 unresolved, 1 resolved, 2 outdated
    pub review_draft: String,
    pub composer_expanded: bool,
    pub composer_context: Option<String>,
    pub focus_composer_req: bool,
    pub attach_diff: bool,
}

impl PrReviewState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state_filter: "open".to_owned(),
            desc_open: true,
            reviewers_expanded: true,
            agents_expanded: true,
            ..Default::default()
        }
    }

    pub fn key_of(pr: &PrSummary) -> String {
        format!("{}#{}", pr.repo, pr.number)
    }
}

pub enum PrAction {
    Refresh,
    LookupPr {
        repo: String,
        number: u64,
    },
    LoadDiff {
        repo: String,
        number: u64,
    },
    FetchAvatar {
        login: String,
        url: String,
    },
    FetchRepoMeta {
        repo: String,
    },
    MutateState {
        repo: String,
        number: u64,
        target: &'static str,
    },
    ToggleLabel {
        repo: String,
        number: u64,
        label: String,
        add: bool,
    },
    AddReviewer {
        repo: String,
        number: u64,
        reviewer: String,
    },
    OpenUrl(String),
    CopyText(String),
    AskAi(String),
}

fn find_gh_bin() -> std::path::PathBuf {
    let pixi_gh = crate::local_data::home_dir().join(".pixi/bin/gh");
    if pixi_gh.is_file() {
        return pixi_gh;
    }
    for cand in ["/opt/homebrew/bin/gh", "/usr/local/bin/gh"] {
        let p = std::path::Path::new(cand);
        if p.is_file() {
            return p.to_path_buf();
        }
    }
    std::path::PathBuf::from("gh")
}

fn parse_hex_color(hex: &str, fallback: Color32) -> Color32 {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return fallback;
    }
    let (Ok(r), Ok(g), Ok(b)) = (
        u8::from_str_radix(&s[0..2], 16),
        u8::from_str_radix(&s[2..4], 16),
        u8::from_str_radix(&s[4..6], 16),
    ) else {
        return fallback;
    };
    Color32::from_rgb(r, g, b)
}

fn is_bot_login(login: &str) -> bool {
    let low = login.to_ascii_lowercase();
    low.ends_with("[bot]") || low.contains("actions") || low.contains("dependabot") || low == "bot"
}

fn parse_pr_node(n: &serde_json::Value) -> Option<PrSummary> {
    let number = n.get("number").and_then(serde_json::Value::as_u64)?;
    let repo = n
        .pointer("/repository/nameWithOwner")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let title = n
        .get("title")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let author = n
        .pointer("/author/login")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let author_name = n
        .pointer("/author/name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let avatar_url = n
        .pointer("/author/avatarUrl")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let head_ref = n
        .get("headRefName")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let base_ref = n
        .get("baseRefName")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let additions = n
        .get("additions")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    let deletions = n
        .get("deletions")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    let mergeable = n
        .get("mergeable")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let state = n
        .get("state")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("OPEN")
        .to_owned();
    let is_draft = n
        .get("isDraft")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let mut comments = Vec::new();
    let mut reviewers: Vec<String> = Vec::new();
    if let Some(arr) = n
        .pointer("/comments/nodes")
        .and_then(serde_json::Value::as_array)
    {
        for c in arr {
            let c_auth = c
                .pointer("/author/login")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned();
            let body = c
                .get("body")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned();
            let created_at = c
                .get("createdAt")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned();
            if !c_auth.is_empty() && !reviewers.contains(&c_auth) {
                reviewers.push(c_auth.clone());
            }
            comments.push(PrComment {
                is_bot: is_bot_login(&c_auth),
                author: c_auth,
                body,
                created_at,
                resolved: false,
                outdated: false,
            });
        }
    }
    if let Some(threads) = n
        .pointer("/reviewThreads/nodes")
        .and_then(serde_json::Value::as_array)
    {
        for th in threads {
            let resolved = th
                .get("isResolved")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            let outdated = th
                .get("isOutdated")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            if let Some(tc_arr) = th
                .pointer("/comments/nodes")
                .and_then(serde_json::Value::as_array)
            {
                for c in tc_arr {
                    let c_auth = c
                        .pointer("/author/login")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let body = c
                        .get("body")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let created_at = c
                        .get("createdAt")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    if !c_auth.is_empty() && !reviewers.contains(&c_auth) {
                        reviewers.push(c_auth.clone());
                    }
                    comments.push(PrComment {
                        is_bot: is_bot_login(&c_auth),
                        author: c_auth,
                        body,
                        created_at,
                        resolved,
                        outdated,
                    });
                }
            }
        }
    }
    if let Some(reqs) = n
        .pointer("/reviewRequests/nodes")
        .and_then(serde_json::Value::as_array)
    {
        for rq in reqs {
            let name = rq
                .pointer("/requestedReviewer/login")
                .or_else(|| rq.pointer("/requestedReviewer/name"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            if !name.is_empty() && !reviewers.iter().any(|r| r == name) {
                reviewers.push(name.to_owned());
            }
        }
    }
    let total_raw = n
        .pointer("/comments/totalCount")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    let comments_count = total_raw.max(comments.len());
    let check_state = n
        .pointer("/statusCheckRollup/state")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let updated_at = n
        .get("updatedAt")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let url = n
        .get("url")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let body = n
        .get("body")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    let labels = n
        .pointer("/labels/nodes")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|x| {
                    let name = x.get("name").and_then(serde_json::Value::as_str)?;
                    let color = x
                        .get("color")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("6b7280");
                    Some(PrLabel {
                        name: name.to_owned(),
                        color: color.to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(PrSummary {
        repo,
        number,
        title,
        author,
        author_name,
        avatar_url,
        head_ref,
        base_ref,
        additions,
        deletions,
        mergeable,
        state,
        is_draft,
        comments_count,
        comments,
        reviewers,
        check_state,
        updated_at,
        url,
        body,
        labels,
    })
}

const PR_FIELDS: &str = "number title state isDraft repository { nameWithOwner } author { login avatarUrl ... on User { name } } headRefName baseRefName additions deletions mergeable comments(first: 20) { totalCount nodes { author { login avatarUrl } body createdAt } } reviewThreads(first: 20) { nodes { isResolved isOutdated path line comments(first: 3) { nodes { author { login avatarUrl } body createdAt } } } } reviewRequests(first: 10) { nodes { requestedReviewer { ... on User { login avatarUrl } ... on Bot { login avatarUrl } ... on Team { name } } } } statusCheckRollup { state } updatedAt url body labels(first: 10) { nodes { name color } }";

pub fn fetch_my_pull_requests(state_filter: &str) -> Result<Vec<PrSummary>, String> {
    let state_q = match state_filter {
        "closed" => "is:closed",
        "all" => "",
        _ => "is:open",
    };
    let gql = format!(
        r#"{{ search(query: "is:pr author:@me {state_q} sort:updated-desc", type: ISSUE, first: 25) {{ nodes {{ ... on PullRequest {{ {PR_FIELDS} }} }} }} }}"#
    );
    let out = Command::new(find_gh_bin())
        .args(["api", "graphql", "-f", &format!("query={gql}")])
        .output()
        .map_err(|e| format!("无法调用 gh CLI：{e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(if err.is_empty() {
            "gh api 查询失败（请确认已登录 gh auth login）".to_owned()
        } else {
            err
        });
    }
    let root: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("解析 GitHub 响应失败：{e}"))?;
    let nodes = root
        .pointer("/data/search/nodes")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(nodes.iter().filter_map(parse_pr_node).collect())
}

pub fn fetch_single_pull_request(repo: &str, number: u64) -> Result<PrSummary, String> {
    let (owner, name) = repo
        .split_once('/')
        .ok_or_else(|| "PR 仓库格式应为 owner/repo".to_owned())?;
    let gql = format!(
        r#"query($owner: String!, $name: String!, $num: Int!) {{ repository(owner: $owner, name: $name) {{ pullRequest(number: $num) {{ {PR_FIELDS} }} }} }}"#
    );
    let out = Command::new(find_gh_bin())
        .args([
            "api",
            "graphql",
            "-f",
            &format!("query={gql}"),
            "-F",
            &format!("owner={owner}"),
            "-F",
            &format!("name={name}"),
            "-F",
            &format!("num={number}"),
        ])
        .output()
        .map_err(|e| format!("无法调用 gh CLI：{e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(if err.is_empty() {
            "未能找到该 Pull Request".to_owned()
        } else {
            err
        });
    }
    let root: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("解析 GitHub 响应失败：{e}"))?;
    let node = root
        .pointer("/data/repository/pullRequest")
        .ok_or_else(|| format!("未找到 PR {repo}#{number}"))?;
    parse_pr_node(node).ok_or_else(|| format!("未找到 PR {repo}#{number}"))
}

pub fn fetch_repo_meta(repo: &str) -> Result<RepoMeta, String> {
    let (owner, name) = repo
        .split_once('/')
        .ok_or_else(|| "仓库格式错误".to_owned())?;
    let gql = r#"query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { labels(first: 30) { nodes { name color } } assignableUsers(first: 25) { nodes { login name } } } }"#;
    let out = Command::new(find_gh_bin())
        .args([
            "api",
            "graphql",
            "-f",
            &format!("query={gql}"),
            "-F",
            &format!("owner={owner}"),
            "-F",
            &format!("name={name}"),
        ])
        .output()
        .map_err(|e| format!("拉取仓库元数据失败：{e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    let root: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("解析元数据失败：{e}"))?;
    let labels = root
        .pointer("/data/repository/labels/nodes")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|x| {
                    let n = x.get("name").and_then(serde_json::Value::as_str)?;
                    let c = x
                        .get("color")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("6b7280");
                    Some(PrLabel {
                        name: n.to_owned(),
                        color: c.to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let users = root
        .pointer("/data/repository/assignableUsers/nodes")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|x| {
                    let login = x.get("login").and_then(serde_json::Value::as_str)?;
                    let name = x
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    Some(RepoUser {
                        login: login.to_owned(),
                        name,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(RepoMeta { labels, users })
}

pub fn mutate_pr_state(repo: &str, number: u64, target: &str) -> Result<String, String> {
    let n = number.to_string();
    let args: Vec<&str> = match target {
        "draft" => vec!["pr", "ready", "--undo", &n, "-R", repo],
        "closed" => vec!["pr", "close", &n, "-R", repo],
        _ => vec!["pr", "reopen", &n, "-R", repo],
    };
    let out = Command::new(find_gh_bin())
        .args(&args)
        .output()
        .map_err(|e| format!("执行 gh 失败：{e}"))?;
    if !out.status.success() && target == "open" {
        let out2 = Command::new(find_gh_bin())
            .args(["pr", "ready", &n, "-R", repo])
            .output()
            .map_err(|e| format!("执行 gh 失败：{e}"))?;
        if !out2.status.success() {
            return Err(String::from_utf8_lossy(&out2.stderr).trim().to_owned());
        }
        return Ok("已切换为已打开".to_owned());
    }
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(match target {
        "draft" => "已切换为草稿".to_owned(),
        "closed" => "已关闭 PR".to_owned(),
        _ => "已打开 PR".to_owned(),
    })
}

pub fn mutate_pr_label(repo: &str, number: u64, label: &str, add: bool) -> Result<String, String> {
    let flag = if add { "--add-label" } else { "--remove-label" };
    let out = Command::new(find_gh_bin())
        .args(["pr", "edit", &number.to_string(), "-R", repo, flag, label])
        .output()
        .map_err(|e| format!("更新标签失败：{e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(if add {
        format!("已添加标签 {label}")
    } else {
        format!("已移除标签 {label}")
    })
}

pub fn mutate_pr_reviewer(repo: &str, number: u64, reviewer: &str) -> Result<String, String> {
    let out = Command::new(find_gh_bin())
        .args([
            "pr",
            "edit",
            &number.to_string(),
            "-R",
            repo,
            "--add-reviewer",
            reviewer,
        ])
        .output()
        .map_err(|e| format!("请求审查失败：{e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(format!("已请求 {reviewer} 审查"))
}

pub fn fetch_pr_diff(repo: &str, number: u64) -> Result<String, String> {
    let out = Command::new(find_gh_bin())
        .args(["pr", "diff", &number.to_string(), "-R", repo])
        .output()
        .map_err(|e| format!("拉取 PR Diff 失败：{e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if text.len() > 260_000 {
        Ok(format!(
            "{}\n\n... (diff 已截断，共 {} 字节)",
            text.chars().take(160_000).collect::<String>(),
            text.len()
        ))
    } else {
        Ok(text)
    }
}

pub fn fetch_avatar_to_cache(login: &str, url: &str) -> Option<String> {
    if !url.starts_with("https://") {
        return None;
    }
    let safe: String = login
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if safe.is_empty() {
        return None;
    }
    let dir = home_dir().join("Library/Application Support/AgyLite/plugin_logos");
    let _ = std::fs::create_dir_all(&dir);
    let dst = dir.join(format!("gh-avatar-{safe}.png"));
    if dst.is_file() && std::fs::metadata(&dst).is_ok_and(|m| m.len() > 64) {
        return Some(dst.to_string_lossy().into_owned());
    }
    let st = Command::new("/usr/bin/curl")
        .args(["-fsSL", "--max-time", "6", "-o"])
        .arg(&dst)
        .arg(url)
        .status()
        .ok()?;
    if st.success() && std::fs::metadata(&dst).is_ok_and(|m| m.len() > 64) {
        Some(dst.to_string_lossy().into_owned())
    } else {
        let _ = std::fs::remove_file(&dst);
        None
    }
}

pub fn parse_pr_url(raw: &str) -> Option<(String, u64)> {
    let s = raw.trim().trim_end_matches('/');
    let after = s
        .strip_prefix("https://github.com/")
        .or_else(|| s.strip_prefix("http://github.com/"))
        .or_else(|| s.strip_prefix("github.com/"))?;
    let mut parts = after.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    let kind = parts.next()?;
    let num_raw = parts.next()?;
    if kind != "pull" || owner.is_empty() || repo.is_empty() {
        return None;
    }
    let num_digits: String = num_raw.chars().take_while(char::is_ascii_digit).collect();
    let number = num_digits.parse::<u64>().ok()?;
    Some((format!("{owner}/{repo}"), number))
}

fn middle_truncate(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 6 {
        return s.to_owned();
    }
    let head = (max_chars * 3) / 5;
    let tail = max_chars - head - 1;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn rel_time(raw: &str) -> String {
    if raw.len() < 10 {
        return String::new();
    }
    let (Some(y), Some(m), Some(d)) = (
        raw[0..4].parse::<i64>().ok(),
        raw[5..7].parse::<u32>().ok(),
        raw[8..10].parse::<u32>().ok(),
    ) else {
        return String::new();
    };
    let (hh, mm, ss) = if raw.len() >= 19 {
        (
            raw[11..13].parse::<i64>().unwrap_or(0),
            raw[14..16].parse::<i64>().unwrap_or(0),
            raw[17..19].parse::<i64>().unwrap_or(0),
        )
    } else {
        (0, 0, 0)
    };
    let ts = days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |dur| dur.as_secs() as i64);
    let diff = (now - ts).max(0);
    if diff < 3600 {
        format!("{} 分钟前", (diff / 60).max(1))
    } else if diff < 86_400 {
        format!("{} 小时前", diff / 3600)
    } else if diff < 86_400 * 14 {
        format!("{} 天前", diff / 86_400)
    } else if diff < 86_400 * 30 {
        format!("{} 周前", diff / (86_400 * 7))
    } else {
        format!("{} 个月前", diff / (86_400 * 30))
    }
}

fn paint_avatar(
    ui: &mut Ui,
    icons: &mut IconStore,
    st: &PrReviewState,
    login: &str,
    display_name: &str,
    size: f32,
    pal: &Palette,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if let Some(lp) = st.avatars.get(login)
        && let Some(tex) = icons.plugin_file(ui.ctx(), lp)
    {
        let rad = (size * 0.5).round().clamp(1.0, 255.0) as u8;
        egui::Image::from_texture((tex.id(), Vec2::splat(size)))
            .corner_radius(CornerRadius::same(rad))
            .paint_at(ui, rect);
        ui.painter()
            .circle_stroke(rect.center(), size * 0.5, Stroke::new(0.6, pal.border));
    } else {
        ui.painter()
            .circle_filled(rect.center(), size * 0.5, pal.surface_tertiary);
        let init: String = display_name
            .chars()
            .take(2)
            .flat_map(char::to_uppercase)
            .collect();
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            init,
            FontId::proportional((size * 0.45).max(8.0)),
            pal.text_secondary,
        );
    }
}

fn status_row(ui: &mut Ui, draw: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(30.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        draw(ui);
    });
}

fn menu_row(ui: &mut Ui, label: &str, checked: Option<bool>, width: f32, pal: &Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.hover);
    }
    ui.painter().text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.2),
        pal.text_emphasis,
    );
    if checked == Some(true) {
        paint_icon(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(rect.right() - 14.0, rect.center().y),
                Vec2::splat(12.0),
            ),
            VecIcon::Check,
            pal.text_emphasis,
        );
    }
    resp.clicked()
}

fn paint_diff_mode_glyph(p: &egui::Painter, rect: Rect, split: bool, pal: &Palette) {
    let r = rect.shrink(2.0);
    p.rect_stroke(
        r,
        CornerRadius::same(3),
        Stroke::new(1.1, pal.text_secondary),
        egui::StrokeKind::Inside,
    );
    if split {
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(r.left() + 2.0, r.top() + 2.0),
                Pos2::new(r.center().x - 0.5, r.bottom() - 2.0),
            ),
            CornerRadius::same(1),
            Color32::from_rgba_unmultiplied(pal.del.r(), pal.del.g(), pal.del.b(), 150),
        );
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(r.center().x + 0.5, r.top() + 2.0),
                Pos2::new(r.right() - 2.0, r.bottom() - 2.0),
            ),
            CornerRadius::same(1),
            Color32::from_rgba_unmultiplied(pal.add.r(), pal.add.g(), pal.add.b(), 150),
        );
    } else {
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(r.left() + 2.0, r.top() + 2.0),
                Pos2::new(r.right() - 2.0, r.center().y - 0.5),
            ),
            CornerRadius::same(1),
            Color32::from_rgba_unmultiplied(pal.del.r(), pal.del.g(), pal.del.b(), 150),
        );
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(r.left() + 2.0, r.center().y + 0.5),
                Pos2::new(r.right() - 2.0, r.bottom() - 2.0),
            ),
            CornerRadius::same(1),
            Color32::from_rgba_unmultiplied(pal.add.r(), pal.add.g(), pal.add.b(), 150),
        );
    }
}

fn paint_collapse_glyph(p: &egui::Painter, rect: Rect, col: Color32) {
    let cx = rect.left() + rect.width() * 0.34;
    let cy = rect.center().y;
    let s = Stroke::new(1.2, col);
    // down arrow into line
    p.line_segment(
        [Pos2::new(cx, rect.top() + 2.0), Pos2::new(cx, cy - 2.0)],
        s,
    );
    p.line_segment([Pos2::new(cx - 2.3, cy - 4.2), Pos2::new(cx, cy - 1.8)], s);
    p.line_segment([Pos2::new(cx + 2.3, cy - 4.2), Pos2::new(cx, cy - 1.8)], s);
    // up arrow
    p.line_segment(
        [Pos2::new(cx, rect.bottom() - 2.0), Pos2::new(cx, cy + 2.0)],
        s,
    );
    p.line_segment([Pos2::new(cx - 2.3, cy + 4.2), Pos2::new(cx, cy + 1.8)], s);
    p.line_segment([Pos2::new(cx + 2.3, cy + 4.2), Pos2::new(cx, cy + 1.8)], s);
    // right bars
    let lx = rect.left() + rect.width() * 0.62;
    p.line_segment(
        [
            Pos2::new(lx, cy - 2.2),
            Pos2::new(rect.right() - 1.5, cy - 2.2),
        ],
        s,
    );
    p.line_segment(
        [
            Pos2::new(lx, cy + 2.2),
            Pos2::new(rect.right() - 3.5, cy + 2.2),
        ],
        s,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn render_pr_review_page(
    ui: &mut Ui,
    st: &mut PrReviewState,
    local_report: Option<&GitReviewReport>,
    icons: &mut IconStore,
    pal: &Palette,
    font_size: f32,
    actions: &mut Vec<PageAction>,
    pr_actions: &mut Vec<PrAction>,
) {
    if !st.loaded && !st.loading {
        st.loading = true;
        pr_actions.push(PrAction::Refresh);
    }
    let dark = pal.is_dark();
    let total_rect = ui.max_rect();
    let list_w = (total_rect.width() * 0.34).clamp(240.0, 316.0);

    let prev_popup = st.open_popup;
    let mut popup_anchor: Option<(OpenPopup, Pos2)> = None;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        // ---- Left PR List Column ----
        let list_rect =
            Rect::from_min_size(total_rect.left_top(), Vec2::new(list_w, total_rect.height()));
        let mut lui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(list_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        lui.painter()
            .rect_filled(list_rect, CornerRadius::ZERO, pal.surface);
        lui.painter().vline(
            list_rect.right(),
            list_rect.top()..=list_rect.bottom(),
            Stroke::new(0.6, pal.sidebar_divider),
        );

        egui::Frame::NONE
            .inner_margin(Margin {
                left: 14,
                right: 12,
                top: 12,
                bottom: 8,
            })
            .show(&mut lui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(strong_text("代码审查", 14.0, pal.text_emphasis));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let fb = icon_button(
                            ui,
                            VecIcon::FilterLines,
                            24.0,
                            if st.filter_open {
                                pal.text_emphasis
                            } else {
                                pal.text_muted
                            },
                            pal.hover,
                            "筛选状态",
                        );
                        if fb.clicked() {
                            st.filter_open = !st.filter_open;
                        }
                        if icon_button(
                            ui,
                            VecIcon::Refresh,
                            22.0,
                            pal.text_muted,
                            pal.hover,
                            "刷新 PR",
                        )
                        .clicked()
                        {
                            st.loading = true;
                            st.error.clear();
                            st.avatar_inflight.clear();
                            pr_actions.push(PrAction::Refresh);
                        }
                    });
                });
                if st.filter_open {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for (val, lbl) in [
                            ("open", "已打开"),
                            ("closed", "已关闭"),
                            ("all", "全部"),
                        ] {
                            let act = !st.show_local && st.state_filter == val;
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(lbl).size(11.0).color(
                                        if act {
                                            pal.text_emphasis
                                        } else {
                                            pal.text_muted
                                        },
                                    ))
                                    .fill(if act {
                                        pal.surface_tertiary
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .corner_radius(CornerRadius::same(6)),
                                )
                                .clicked()
                                && !act
                            {
                                st.show_local = false;
                                if st.state_filter != val {
                                    st.state_filter = val.to_owned();
                                    st.loading = true;
                                    st.error.clear();
                                    pr_actions.push(PrAction::Refresh);
                                }
                            }
                        }
                        let local_act = st.show_local;
                        let local_lbl = local_report
                            .filter(|r| r.is_repo && !r.files.is_empty())
                            .map_or_else(
                                || "本地".to_owned(),
                                |r| format!("本地 ({})", r.files.len()),
                            );
                        if ui
                            .add(
                                egui::Button::new(RichText::new(local_lbl).size(11.0).color(
                                    if local_act {
                                        pal.text_emphasis
                                    } else {
                                        pal.text_muted
                                    },
                                ))
                                .fill(if local_act {
                                    pal.surface_tertiary
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(CornerRadius::same(6)),
                            )
                            .clicked()
                        {
                            st.show_local = !st.show_local;
                        }
                    });
                }
                ui.add_space(10.0);
                let sb_w = ui.available_width().max(120.0);
                let mut search_enter = false;
                egui::Frame::NONE
                    .fill(pal.surface_secondary)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width((sb_w - 22.0).max(80.0));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (sr, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                            paint_icon(ui.painter(), sr, VecIcon::Search, pal.text_muted);
                            let te = ui.add(
                                egui::TextEdit::singleline(&mut st.search)
                                    .frame(egui::Frame::NONE)
                                    .hint_text("搜索或粘贴 Pull Request 链接")
                                    .desired_width(ui.available_width().max(40.0)),
                            );
                            if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                search_enter = true;
                            }
                        });
                    });
                if search_enter && let Some((repo, number)) = parse_pr_url(&st.search) {
                    if let Some(pos) = st
                        .prs
                        .iter()
                        .position(|p| p.repo.eq_ignore_ascii_case(&repo) && p.number == number)
                    {
                        st.selected_idx = pos;
                        st.show_local = false;
                        st.diff_tab = false;
                        st.search.clear();
                    } else {
                        st.loading = true;
                        st.show_local = false;
                        pr_actions.push(PrAction::LookupPr { repo, number });
                    }
                }
                ui.add_space(12.0);

                if st.loading && st.prs.is_empty() {
                    ui.label(
                        RichText::new("正在拉取 GitHub Pull Requests…")
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                    return;
                }
                if !st.error.is_empty() && st.prs.is_empty() {
                    ui.add(
                        egui::Label::new(RichText::new(&st.error).size(11.4).color(pal.del)).wrap(),
                    );
                    return;
                }

                let q = st.search.trim().to_ascii_lowercase();
                let mut picked_idx: Option<usize> = None;
                let mut avatar_reqs: Vec<(String, String)> = Vec::new();
                let hover_bg = if dark {
                    Color32::from_white_alpha(12)
                } else {
                    Color32::from_black_alpha(10)
                };
                let draw_pr_row =
                    |ui: &mut Ui, idx: usize, pr: &PrSummary, icons: &mut IconStore, st: &PrReviewState| -> bool {
                        let sel = !st.show_local && idx == st.selected_idx;
                        let rw = ui.available_width().max(120.0);
                        let bg_idx = ui.painter().add(egui::Shape::Noop);
                        let resp = egui::Frame::NONE
                            .fill(if sel {
                                pal.sidebar_active
                            } else {
                                Color32::TRANSPARENT
                            })
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width((rw - 22.0).max(80.0));
                                ui.horizontal(|ui| {
                                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                                        if pr.comments_count > 0
                                            || pr.check_state == "FAILURE"
                                            || pr.is_draft
                                        {
                                            let (ir, _) = ui.allocate_exact_size(
                                                Vec2::splat(13.0),
                                                Sense::hover(),
                                            );
                                            paint_icon(
                                                ui.painter(),
                                                ir,
                                                VecIcon::Sliders,
                                                pal.text_muted,
                                            );
                                        }
                                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&pr.title).size(12.6).color(
                                                        if sel {
                                                            pal.text_emphasis
                                                        } else {
                                                            pal.text
                                                        },
                                                    ),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    });
                                });
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let name = pr.display_author();
                                    paint_avatar(ui, icons, st, &pr.author, name, 15.0, pal);
                                    ui.label(
                                        RichText::new(format!(
                                            "{name} · {}",
                                            rel_time(&pr.updated_at)
                                        ))
                                        .size(11.0)
                                        .color(pal.text_muted),
                                    );
                                });
                            })
                            .response
                            .interact(Sense::click());
                        if resp.hovered() && !sel {
                            ui.painter().set(
                                bg_idx,
                                egui::epaint::RectShape::filled(
                                    resp.rect,
                                    CornerRadius::same(10),
                                    hover_bg,
                                ),
                            );
                        }
                        resp.clicked()
                    };

                ScrollArea::vertical()
                    .id_salt("pr-list-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let matched: Vec<usize> = st
                            .prs
                            .iter()
                            .enumerate()
                            .filter(|(_, pr)| {
                                q.is_empty()
                                    || pr.title.to_ascii_lowercase().contains(&q)
                                    || pr.repo.to_ascii_lowercase().contains(&q)
                                    || pr.url.to_ascii_lowercase().contains(&q)
                                    || format!("#{}", pr.number).contains(&q)
                            })
                            .map(|(i, _)| i)
                            .collect();
                        let pinned: Vec<usize> = matched
                            .iter()
                            .copied()
                            .filter(|&i| st.pinned_prs.contains(&PrReviewState::key_of(&st.prs[i])))
                            .collect();
                        let regular: Vec<usize> = matched
                            .iter()
                            .copied()
                            .filter(|&i| !st.pinned_prs.contains(&PrReviewState::key_of(&st.prs[i])))
                            .collect();
                        if !pinned.is_empty() {
                            ui.label(RichText::new("置顶").size(11.6).color(pal.text_muted));
                            ui.add_space(3.0);
                            for idx in pinned {
                                let pr = &st.prs[idx];
                                if !st.avatars.contains_key(&pr.author)
                                    && !st.avatar_inflight.contains(&pr.author)
                                    && !pr.avatar_url.is_empty()
                                {
                                    avatar_reqs.push((pr.author.clone(), pr.avatar_url.clone()));
                                }
                                if draw_pr_row(ui, idx, pr, icons, st) {
                                    picked_idx = Some(idx);
                                }
                            }
                            ui.add_space(8.0);
                        }
                        ui.label(RichText::new("我创建的").size(11.6).color(pal.text_muted));
                        ui.add_space(3.0);
                        for idx in regular {
                            let pr = &st.prs[idx];
                            if !st.avatars.contains_key(&pr.author)
                                && !st.avatar_inflight.contains(&pr.author)
                                && !pr.avatar_url.is_empty()
                            {
                                avatar_reqs.push((pr.author.clone(), pr.avatar_url.clone()));
                            }
                            if draw_pr_row(ui, idx, pr, icons, st) {
                                picked_idx = Some(idx);
                            }
                        }
                        avatar_reqs.dedup_by(|a, b| a.0 == b.0);
                        for (login, url) in avatar_reqs.into_iter().take(4) {
                            st.avatar_inflight.insert(login.clone());
                            pr_actions.push(PrAction::FetchAvatar { login, url });
                        }
                    });
                if let Some(idx) = picked_idx {
                    st.selected_idx = idx;
                    st.show_local = false;
                    st.diff_tab = false;
                    st.open_popup = OpenPopup::None;
                    st.conflict_expanded = false;
                    st.composer_expanded = false;
                    st.composer_context = None;
                }
            });

        // ---- Right PR Detail Column ----
        let detail_rect = Rect::from_min_max(
            Pos2::new(list_rect.right() + 1.0, total_rect.top()),
            total_rect.right_bottom(),
        );
        let mut rui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(detail_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        rui.painter()
            .rect_filled(detail_rect, CornerRadius::ZERO, pal.surface);

        if st.show_local {
            render_review_page(&mut rui, local_report, pal, actions);
            return;
        }

        let Some(pr) = st.prs.get(st.selected_idx).cloned() else {
            rui.vertical_centered(|ui| {
                ui.add_space(120.0);
                if let Some(lr) = local_report
                    && lr.is_repo
                {
                    ui.label(strong_text(
                        format!("{} · {} 个本地变动文件", lr.branch, lr.files.len()),
                        13.0,
                        pal.text_secondary,
                    ));
                    ui.add_space(8.0);
                    if ui.button("查看本地 Git Diff").clicked() {
                        st.show_local = true;
                    }
                } else {
                    ui.label(
                        RichText::new("选择左侧 Pull Request 查看详情").color(pal.text_muted),
                    );
                }
            });
            return;
        };

        let pr_key = PrReviewState::key_of(&pr);
        let pill_active_bg = if dark {
            pal.surface_tertiary
        } else {
            pal.surface
        };
        let card_bg = if dark {
            pal.surface_secondary
        } else {
            pal.surface
        };
        let unresolved_n = pr.unresolved_count();

        // ---- Top toolbar: 概览 | 差异 +add -del ... 💬 N | ... | 合并 ⌄ ----
        egui::Frame::NONE
            .inner_margin(Margin {
                left: 22,
                right: 18,
                top: 10,
                bottom: 8,
            })
            .show(&mut rui, |ui| {
                ui.horizontal(|ui| {
                    egui::Frame::NONE
                        .fill(pal.surface_secondary)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(3, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                let ov_act = !st.diff_tab;
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("概览").size(11.8).color(if ov_act {
                                                pal.text_emphasis
                                            } else {
                                                pal.text_muted
                                            }),
                                        )
                                        .fill(if ov_act {
                                            pill_active_bg
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .stroke(if ov_act {
                                            Stroke::new(0.6, pal.border)
                                        } else {
                                            Stroke::NONE
                                        })
                                        .corner_radius(CornerRadius::same(14))
                                        .min_size(Vec2::new(46.0, 22.0)),
                                    )
                                    .clicked()
                                {
                                    st.diff_tab = false;
                                }
                                let df_act = st.diff_tab;
                                let diff_btn = egui::Frame::NONE
                                    .fill(if df_act {
                                        pill_active_bg
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(if df_act {
                                        Stroke::new(0.6, pal.border)
                                    } else {
                                        Stroke::NONE
                                    })
                                    .corner_radius(CornerRadius::same(14))
                                    .inner_margin(Margin::symmetric(9, 3))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            ui.label(
                                                RichText::new("差异").size(11.8).color(if df_act {
                                                    pal.text_emphasis
                                                } else {
                                                    pal.text_muted
                                                }),
                                            );
                                            ui.label(
                                                RichText::new(format!("+{}", pr.additions))
                                                    .size(11.2)
                                                    .color(pal.add),
                                            );
                                            ui.label(
                                                RichText::new(format!("-{}", pr.deletions))
                                                    .size(11.2)
                                                    .color(pal.del),
                                            );
                                        });
                                    })
                                    .response
                                    .interact(Sense::click());
                                if diff_btn.clicked() {
                                    st.diff_tab = true;
                                    if !st.diff_cache.contains_key(&pr_key) && !st.diff_loading {
                                        st.diff_loading = true;
                                        pr_actions.push(PrAction::LoadDiff {
                                            repo: pr.repo.clone(),
                                            number: pr.number,
                                        });
                                    }
                                }
                            });
                        });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let mb = ui.add(
                            egui::Button::new(
                                RichText::new("合并 ⌄")
                                    .size(11.8)
                                    .color(pal.text_secondary),
                            )
                            .fill(pal.surface_secondary)
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(CornerRadius::same(14))
                            .min_size(Vec2::new(62.0, 26.0)),
                        );
                        if mb.clicked() {
                            st.open_popup = if st.open_popup == OpenPopup::MergeMenu {
                                OpenPopup::None
                            } else {
                                OpenPopup::MergeMenu
                            };
                        }
                        if st.open_popup == OpenPopup::MergeMenu {
                            popup_anchor = Some((
                                OpenPopup::MergeMenu,
                                Pos2::new(mb.rect.right() - 168.0, mb.rect.bottom() + 5.0),
                            ));
                        }
                        let more = icon_button(
                            ui,
                            VecIcon::MoreVert,
                            24.0,
                            if st.open_popup == OpenPopup::MoreMenu {
                                pal.text_emphasis
                            } else {
                                pal.text_muted
                            },
                            pal.hover,
                            "更多操作",
                        );
                        if more.clicked() {
                            st.open_popup = if st.open_popup == OpenPopup::MoreMenu {
                                OpenPopup::None
                            } else {
                                OpenPopup::MoreMenu
                            };
                        }
                        if st.open_popup == OpenPopup::MoreMenu {
                            popup_anchor = Some((
                                OpenPopup::MoreMenu,
                                Pos2::new(more.rect.right() - 190.0, more.rect.bottom() + 5.0),
                            ));
                        }
                        // Comment pill: compact fixed-width, icon strictly on LEFT (`💬 N`) + blue dot
                        let cnt_str = pr.comments_count.to_string();
                        let pill_w = 34.0 + (cnt_str.len().saturating_sub(1) as f32) * 7.0 + 10.0;
                        let (c_rect, c_resp) =
                            ui.allocate_exact_size(Vec2::new(pill_w, 26.0), Sense::click());
                        ui.painter().rect_filled(
                            c_rect,
                            CornerRadius::same(13),
                            if st.open_popup == OpenPopup::Comments {
                                pal.surface_tertiary
                            } else if c_resp.hovered() {
                                pal.hover
                            } else {
                                pal.surface_secondary
                            },
                        );
                        ui.painter().rect_stroke(
                            c_rect,
                            CornerRadius::same(13),
                            Stroke::new(1.0, pal.border),
                            egui::StrokeKind::Inside,
                        );
                        let ir = Rect::from_center_size(
                            Pos2::new(c_rect.left() + 14.0, c_rect.center().y),
                            Vec2::splat(13.0),
                        );
                        paint_icon(ui.painter(), ir, VecIcon::ChatDots, pal.text_secondary);
                        if unresolved_n > 0 {
                            ui.painter().circle_filled(
                                Pos2::new(ir.right() - 0.5, ir.top() + 1.0),
                                3.0,
                                Color32::from_rgb(0x2F, 0x81, 0xF7),
                            );
                        }
                        ui.painter().text(
                            Pos2::new(ir.right() + 5.0, c_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            &cnt_str,
                            FontId::proportional(11.6),
                            pal.text_emphasis,
                        );
                        compact_tooltip(c_resp.clone(), "查看评论");
                        if c_resp.clicked() {
                            st.open_popup = if st.open_popup == OpenPopup::Comments {
                                OpenPopup::None
                            } else {
                                OpenPopup::Comments
                            };
                        }
                        if st.open_popup == OpenPopup::Comments {
                            popup_anchor = Some((
                                OpenPopup::Comments,
                                Pos2::new(
                                    (c_resp.rect.right() - 320.0).max(detail_rect.left() + 12.0),
                                    c_resp.rect.bottom() + 6.0,
                                ),
                            ));
                        }
                    });
                });
            });

        // ---- Diff sub-toolbar (`[split/unified]`, `[折叠全部差异]`, `[...]`, right `[PanelRight]`) ----
        if st.diff_tab {
            egui::Frame::NONE
                .inner_margin(Margin {
                    left: 22,
                    right: 18,
                    top: 0,
                    bottom: 8,
                })
                .show(&mut rui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (dm_r, dm_resp) =
                            ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                        if dm_resp.hovered() || st.diff_prefs.split_mode {
                            ui.painter().rect_filled(
                                dm_r,
                                CornerRadius::same(7),
                                if dm_resp.hovered() {
                                    pal.hover
                                } else {
                                    pal.surface_tertiary
                                },
                            );
                        }
                        paint_diff_mode_glyph(
                            ui.painter(),
                            dm_r.shrink(4.0),
                            st.diff_prefs.split_mode,
                            pal,
                        );
                        compact_tooltip(
                            dm_resp.clone(),
                            if st.diff_prefs.split_mode {
                                "切换统一视图"
                            } else {
                                "切换并排视图"
                            },
                        );
                        if dm_resp.clicked() {
                            st.diff_prefs.split_mode = !st.diff_prefs.split_mode;
                        }

                        let all_collapsed = !st.diff_prefs.collapsed_files.is_empty();
                        let (cl_r, cl_resp) =
                            ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                        if cl_resp.hovered() {
                            ui.painter()
                                .rect_filled(cl_r, CornerRadius::same(7), pal.hover);
                        }
                        paint_collapse_glyph(
                            ui.painter(),
                            cl_r.shrink(5.0),
                            pal.text_secondary,
                        );
                        compact_tooltip(
                            cl_resp.clone(),
                            if all_collapsed {
                                "展开全部差异"
                            } else {
                                "折叠全部差异"
                            },
                        );
                        if cl_resp.clicked() {
                            if all_collapsed {
                                st.diff_prefs.collapsed_files.clear();
                                if let Some(raw) = st.diff_cache.get(&pr_key) {
                                    for f in parse_unified_diff(raw) {
                                        st.diff_prefs
                                            .expanded_hunks
                                            .insert(format!("open:{}:{}", pr.number, f.path));
                                    }
                                }
                            } else if let Some(raw) = st.diff_cache.get(&pr_key) {
                                for f in parse_unified_diff(raw) {
                                    let k = format!("{}:{}", pr.number, f.path);
                                    st.diff_prefs.collapsed_files.insert(k.clone());
                                    st.diff_prefs.expanded_hunks.remove(&format!("open:{k}"));
                                }
                            }
                        }

                        let dm_more = icon_button(
                            ui,
                            VecIcon::MoreVert,
                            24.0,
                            if st.open_popup == OpenPopup::DiffDisplayMenu {
                                pal.text_emphasis
                            } else {
                                pal.text_muted
                            },
                            pal.hover,
                            "差异显示选项",
                        );
                        if dm_more.clicked() {
                            st.open_popup = if st.open_popup == OpenPopup::DiffDisplayMenu {
                                OpenPopup::None
                            } else {
                                OpenPopup::DiffDisplayMenu
                            };
                        }
                        if st.open_popup == OpenPopup::DiffDisplayMenu {
                            popup_anchor = Some((
                                OpenPopup::DiffDisplayMenu,
                                Pos2::new(dm_more.rect.left(), dm_more.rect.bottom() + 5.0),
                            ));
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(
                                ui,
                                VecIcon::PanelRight,
                                24.0,
                                if st.diff_prefs.show_file_tree {
                                    pal.text_emphasis
                                } else {
                                    pal.text_muted
                                },
                                pal.hover,
                                "文件列表",
                            )
                            .clicked()
                            {
                                st.diff_prefs.show_file_tree = !st.diff_prefs.show_file_tree;
                            }
                        });
                    });
                });
        }

        // ---- Main scrollable body ----
        let composer_reserve = if st.composer_expanded {
            154.0
        } else if st.attach_diff {
            126.0
        } else {
            102.0
        };
        let body_h = (rui.available_height() - composer_reserve).max(120.0);
        ScrollArea::vertical()
            .id_salt(("pr-detail-scroll", pr.number, st.diff_tab))
            .max_height(body_h)
            .auto_shrink([false, false])
            .show(&mut rui, |ui| {
                egui::Frame::NONE
                    .inner_margin(Margin {
                        left: 24,
                        right: 24,
                        top: 6,
                        bottom: 18,
                    })
                    .show(ui, |ui| {
                        if st.diff_tab {
                            if st.diff_loading && !st.diff_cache.contains_key(&pr_key) {
                                ui.label(
                                    RichText::new("正在拉取完整 PR Diff…").color(pal.text_muted),
                                );
                                return;
                            }
                            if let Some(diff) = st.diff_cache.get(&pr_key) {
                                let mut d_acts = Vec::new();
                                render_pr_diff_files(
                                    ui,
                                    pr.number,
                                    diff,
                                    &mut st.diff_prefs,
                                    icons,
                                    pal,
                                    &mut d_acts,
                                );
                                for da in d_acts {
                                    match da {
                                        DiffAction::CopyPath(p) => {
                                            pr_actions.push(PrAction::CopyText(p));
                                        }
                                    }
                                }
                            }
                            return;
                        }

                        // Overview header
                        let repo_short = pr.repo.split('/').next_back().unwrap_or(&pr.repo);
                        let author_display = pr.display_author();
                        ui.add(
                            egui::Label::new(strong_text(&pr.title, 20.5, pal.text_emphasis))
                                .wrap(),
                        );
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
                            paint_avatar(ui, icons, st, &pr.author, author_display, 18.0, pal);
                            ui.label(
                                RichText::new(author_display)
                                    .size(12.2)
                                    .color(pal.text_secondary),
                            );
                            ui.label(RichText::new("·").color(pal.text_muted));
                            ui.label(
                                RichText::new(format!("{} ⌄", middle_truncate(&pr.head_ref, 28)))
                                    .size(12.0)
                                    .color(pal.text_muted),
                            )
                            .on_hover_text(format!("{} → {}", pr.head_ref, pr.base_ref));
                            ui.label(
                                RichText::new(format!("({repo_short})"))
                                    .size(12.0)
                                    .color(pal.text_muted),
                            );
                            ui.label(RichText::new("·").color(pal.text_muted));
                            ui.label(
                                RichText::new(rel_time(&pr.updated_at))
                                    .size(12.0)
                                    .color(pal.text_muted),
                            );
                        });
                        ui.add_space(16.0);

                        // GitHub status summary card
                        let card_inner_w = (ui.available_width() - 28.0).max(160.0);
                        egui::Frame::NONE
                            .fill(card_bg)
                            .stroke(Stroke::new(1.0, pal.border))
                            .corner_radius(CornerRadius::same(14))
                            .inner_margin(Margin::symmetric(14, 8))
                            .show(ui, |ui| {
                                ui.set_width(card_inner_w);
                                let sep = |ui: &mut Ui| {
                                    let (sr, _) = ui.allocate_exact_size(
                                        Vec2::new(card_inner_w, 6.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().hline(
                                        sr.left()..=sr.right(),
                                        sr.center().y,
                                        Stroke::new(0.6, pal.border),
                                    );
                                };

                                // Row 1: State dropdown (`已打开 ⌄`)
                                status_row(ui, |ui| {
                                    let state_zh = if pr.is_draft {
                                        "草稿"
                                    } else if pr.state == "MERGED" {
                                        "已合并"
                                    } else if pr.state == "CLOSED" {
                                        "已关闭"
                                    } else {
                                        "已打开"
                                    };
                                    let col = if pr.state == "OPEN" && !pr.is_draft {
                                        pal.add
                                    } else if pr.state == "MERGED" {
                                        pal.accent
                                    } else {
                                        pal.text_muted
                                    };
                                    let (ir, _) =
                                        ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                                    paint_icon(ui.painter(), ir, VecIcon::Review, col);
                                    let sb = ui.add(
                                        egui::Button::new(
                                            RichText::new(format!("{state_zh} ⌄"))
                                                .size(12.4)
                                                .color(pal.text_emphasis),
                                        )
                                        .frame(false),
                                    );
                                    if sb.clicked() {
                                        st.open_popup = if st.open_popup == OpenPopup::StateMenu {
                                            OpenPopup::None
                                        } else {
                                            OpenPopup::StateMenu
                                        };
                                    }
                                    if st.open_popup == OpenPopup::StateMenu {
                                        popup_anchor = Some((
                                            OpenPopup::StateMenu,
                                            Pos2::new(ir.left() - 4.0, sb.rect.bottom() + 4.0),
                                        ));
                                    }
                                });
                                sep(ui);

                                // Row 2: GitHub `#N`
                                status_row(ui, |ui| {
                                    icons.draw_brand(ui, BrandIcon::GitHub, 14.0, dark);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(format!("#{}", pr.number))
                                                    .size(12.4)
                                                    .color(pal.text_secondary),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        pr_actions.push(PrAction::OpenUrl(pr.url.clone()));
                                    }
                                });
                                sep(ui);

                                // Row 3: Expandable `合并冲突 ⌃` + `修复 ›`
                                let conflict = pr.mergeable == "CONFLICTING";
                                status_row(ui, |ui| {
                                    let col = if conflict { pal.del } else { pal.add };
                                    let (ir, _) =
                                        ui.allocate_exact_size(Vec2::splat(13.5), Sense::hover());
                                    ui.painter().circle_filled(ir.center(), 6.0, col);
                                    paint_icon(
                                        ui.painter(),
                                        ir.shrink(3.2),
                                        if conflict {
                                            VecIcon::XClose
                                        } else {
                                            VecIcon::Check
                                        },
                                        Color32::WHITE,
                                    );
                                    let lbl = if conflict {
                                        if st.conflict_expanded {
                                            "合并冲突 ⌃"
                                        } else {
                                            "合并冲突 ⌄"
                                        }
                                    } else {
                                        "无合并冲突"
                                    };
                                    let cb = ui.add(
                                        egui::Button::new(
                                            RichText::new(lbl)
                                                .size(12.4)
                                                .color(pal.text_emphasis),
                                        )
                                        .frame(false),
                                    );
                                    if conflict && cb.clicked() {
                                        st.conflict_expanded = !st.conflict_expanded;
                                    }
                                    if conflict {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("修复 ›")
                                                                .size(12.0)
                                                                .color(pal.text_muted),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    st.composer_expanded = true;
                                                    st.composer_context = Some(format!(
                                                        "合并冲突 - PR #{}",
                                                        pr.number
                                                    ));
                                                    st.focus_composer_req = true;
                                                }
                                            },
                                        );
                                    }
                                });
                                if conflict && st.conflict_expanded {
                                    egui::Frame::NONE
                                        .inner_margin(Margin {
                                            left: 22,
                                            right: 4,
                                            top: 2,
                                            bottom: 8,
                                        })
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "此分支与 {} 存在冲突。请先解决冲突，再进行合并。",
                                                    pr.base_ref
                                                ))
                                                .size(12.2)
                                                .color(pal.text_secondary),
                                            );
                                        });
                                }
                                sep(ui);

                                // Row 4: Expandable `+ 请求审查 ⌃` + nested reviewer tree + `...` popover
                                status_row(ui, |ui| {
                                    let (ir, _) =
                                        ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                    paint_icon(ui.painter(), ir, VecIcon::Plus, pal.text_muted);
                                    let has_tree = !pr.reviewers.is_empty();
                                    let r_lbl = if has_tree {
                                        if st.reviewers_expanded {
                                            "请求审查 ⌃"
                                        } else {
                                            "请求审查 ⌄"
                                        }
                                    } else {
                                        "请求审查"
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(r_lbl)
                                                    .size(12.4)
                                                    .color(pal.text_secondary),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        if has_tree {
                                            st.reviewers_expanded = !st.reviewers_expanded;
                                        } else {
                                            st.open_popup = OpenPopup::ReviewerSearch;
                                            if !st.repo_meta.contains_key(&pr.repo)
                                                && !st.repo_meta_inflight.contains(&pr.repo)
                                            {
                                                st.repo_meta_inflight.insert(pr.repo.clone());
                                                pr_actions.push(PrAction::FetchRepoMeta {
                                                    repo: pr.repo.clone(),
                                                });
                                            }
                                        }
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let rb = icon_button(
                                            ui,
                                            VecIcon::MoreVert,
                                            20.0,
                                            pal.text_muted,
                                            pal.hover,
                                            "请求谁来评审",
                                        );
                                        if rb.clicked() {
                                            st.open_popup =
                                                if st.open_popup == OpenPopup::ReviewerSearch {
                                                    OpenPopup::None
                                                } else {
                                                    OpenPopup::ReviewerSearch
                                                };
                                            if st.open_popup == OpenPopup::ReviewerSearch
                                                && !st.repo_meta.contains_key(&pr.repo)
                                                && !st.repo_meta_inflight.contains(&pr.repo)
                                            {
                                                st.repo_meta_inflight.insert(pr.repo.clone());
                                                pr_actions.push(PrAction::FetchRepoMeta {
                                                    repo: pr.repo.clone(),
                                                });
                                            }
                                        }
                                        if st.open_popup == OpenPopup::ReviewerSearch {
                                            popup_anchor = Some((
                                                OpenPopup::ReviewerSearch,
                                                Pos2::new(
                                                    (rb.rect.right() - 250.0)
                                                        .max(detail_rect.left() + 14.0),
                                                    rb.rect.bottom() + 4.0,
                                                ),
                                            ));
                                        }
                                    });
                                });
                                if !pr.reviewers.is_empty() && st.reviewers_expanded {
                                    let (bots, humans): (Vec<&String>, Vec<&String>) =
                                        pr.reviewers.iter().partition(|r| is_bot_login(r));
                                    if !bots.is_empty() {
                                        egui::Frame::NONE
                                            .inner_margin(Margin {
                                                left: 24,
                                                right: 4,
                                                top: 2,
                                                bottom: 4,
                                            })
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                    let (cr, _) = ui.allocate_exact_size(
                                                        Vec2::splat(12.0),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().circle_stroke(
                                                        cr.center(),
                                                        5.0,
                                                        Stroke::new(1.1, pal.text_muted),
                                                    );
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new(
                                                                    if st.agents_expanded {
                                                                        "智能体 ⌄"
                                                                    } else {
                                                                        "智能体 ›"
                                                                    },
                                                                )
                                                                .size(12.2)
                                                                .color(pal.text_emphasis),
                                                            )
                                                            .frame(false),
                                                        )
                                                        .clicked()
                                                    {
                                                        st.agents_expanded = !st.agents_expanded;
                                                    }
                                                });
                                                if st.agents_expanded {
                                                    for bot in bots {
                                                        let cnt = pr
                                                            .comments
                                                            .iter()
                                                            .filter(|c| &c.author == bot)
                                                            .count();
                                                        ui.horizontal(|ui| {
                                                            let (lr, _) = ui.allocate_exact_size(
                                                                Vec2::new(20.0, 22.0),
                                                                Sense::hover(),
                                                            );
                                                            let stroke =
                                                                Stroke::new(1.0, pal.border);
                                                            ui.painter().line_segment(
                                                                [
                                                                    Pos2::new(
                                                                        lr.left() + 6.0,
                                                                        lr.top(),
                                                                    ),
                                                                    Pos2::new(
                                                                        lr.left() + 6.0,
                                                                        lr.center().y,
                                                                    ),
                                                                ],
                                                                stroke,
                                                            );
                                                            ui.painter().line_segment(
                                                                [
                                                                    Pos2::new(
                                                                        lr.left() + 6.0,
                                                                        lr.center().y,
                                                                    ),
                                                                    Pos2::new(
                                                                        lr.right() - 2.0,
                                                                        lr.center().y,
                                                                    ),
                                                                ],
                                                                stroke,
                                                            );
                                                            icons.draw_brand(
                                                                ui,
                                                                BrandIcon::GitHub,
                                                                14.0,
                                                                dark,
                                                            );
                                                            ui.label(
                                                                RichText::new(bot)
                                                                    .size(12.2)
                                                                    .color(pal.text_emphasis),
                                                            );
                                                            if cnt > 0 {
                                                                ui.with_layout(
                                                                    Layout::right_to_left(
                                                                        Align::Center,
                                                                    ),
                                                                    |ui| {
                                                                        ui.spacing_mut()
                                                                            .item_spacing
                                                                            .x = 3.0;
                                                                        let (ir, _) = ui
                                                                            .allocate_exact_size(
                                                                                Vec2::splat(12.0),
                                                                                Sense::hover(),
                                                                            );
                                                                        paint_icon(
                                                                            ui.painter(),
                                                                            ir,
                                                                            VecIcon::ChatDots,
                                                                            pal.text_muted,
                                                                        );
                                                                        ui.label(
                                                                            RichText::new(
                                                                                cnt.to_string(),
                                                                            )
                                                                            .size(11.6)
                                                                            .color(pal.text_muted),
                                                                        );
                                                                    },
                                                                );
                                                            }
                                                        });
                                                    }
                                                }
                                            });
                                    }
                                    for h in humans {
                                        egui::Frame::NONE
                                            .inner_margin(Margin {
                                                left: 24,
                                                right: 4,
                                                top: 1,
                                                bottom: 3,
                                            })
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                    paint_avatar(
                                                        ui, icons, st, h, h, 15.0, pal,
                                                    );
                                                    ui.label(
                                                        RichText::new(h)
                                                            .size(12.0)
                                                            .color(pal.text_secondary),
                                                    );
                                                });
                                            });
                                    }
                                }
                                sep(ui);

                                // Row 5: CI checks
                                status_row(ui, |ui| {
                                    let (lbl, col) = match pr.check_state.as_str() {
                                        "SUCCESS" => ("CI 检查全部通过", pal.add),
                                        "FAILURE" => ("CI 检查存在失败项", pal.del),
                                        "PENDING" => ("CI 检查运行中", pal.warn),
                                        _ => ("未报告检查项", pal.text_muted),
                                    };
                                    let (ir, _) =
                                        ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                    ui.painter()
                                        .circle_stroke(ir.center(), 5.2, Stroke::new(1.2, col));
                                    ui.label(
                                        RichText::new(lbl).size(12.4).color(pal.text_secondary),
                                    );
                                });
                                sep(ui);

                                // Row 6: Labels + right `+` (`应用标签` popover)
                                status_row(ui, |ui| {
                                    let (ir, _) =
                                        ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                    paint_icon(ui.painter(), ir, VecIcon::PlanBox, pal.text_muted);
                                    if pr.labels.is_empty() {
                                        ui.label(
                                            RichText::new("无标签")
                                                .size(12.4)
                                                .color(pal.text_muted),
                                        );
                                    } else {
                                        for l in &pr.labels {
                                            let dot_c = parse_hex_color(&l.color, pal.accent);
                                            egui::Frame::NONE
                                                .fill(pal.surface_tertiary)
                                                .corner_radius(CornerRadius::same(8))
                                                .inner_margin(Margin::symmetric(6, 1))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 4.0;
                                                        let (dr, _) = ui.allocate_exact_size(
                                                            Vec2::splat(7.0),
                                                            Sense::hover(),
                                                        );
                                                        ui.painter().circle_filled(
                                                            dr.center(),
                                                            3.2,
                                                            dot_c,
                                                        );
                                                        ui.label(
                                                            RichText::new(&l.name)
                                                                .size(11.0)
                                                                .color(pal.text_secondary),
                                                        );
                                                    });
                                                });
                                        }
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let lb = icon_button(
                                            ui,
                                            VecIcon::Plus,
                                            22.0,
                                            pal.text_muted,
                                            pal.hover,
                                            "应用标签",
                                        );
                                        if lb.clicked() {
                                            st.open_popup =
                                                if st.open_popup == OpenPopup::LabelPicker {
                                                    OpenPopup::None
                                                } else {
                                                    OpenPopup::LabelPicker
                                                };
                                            if st.open_popup == OpenPopup::LabelPicker
                                                && !st.repo_meta.contains_key(&pr.repo)
                                                && !st.repo_meta_inflight.contains(&pr.repo)
                                            {
                                                st.repo_meta_inflight.insert(pr.repo.clone());
                                                pr_actions.push(PrAction::FetchRepoMeta {
                                                    repo: pr.repo.clone(),
                                                });
                                            }
                                        }
                                        if st.open_popup == OpenPopup::LabelPicker {
                                            popup_anchor = Some((
                                                OpenPopup::LabelPicker,
                                                Pos2::new(
                                                    (lb.rect.right() - 228.0)
                                                        .max(detail_rect.left() + 14.0),
                                                    lb.rect.bottom() + 4.0,
                                                ),
                                            ));
                                        }
                                    });
                                });
                            });

                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            let dr = ui.add(
                                egui::Button::new(
                                    RichText::new(if st.desc_open {
                                        "⌄ 描述"
                                    } else {
                                        "› 描述"
                                    })
                                    .size(12.6)
                                    .color(pal.text_secondary),
                                )
                                .frame(false),
                            );
                            if dr.clicked() {
                                st.desc_open = !st.desc_open;
                            }
                            if icon_button(
                                ui,
                                VecIcon::EditPencil,
                                20.0,
                                pal.text_muted,
                                pal.hover,
                                "在 GitHub 编辑描述",
                            )
                            .clicked()
                            {
                                pr_actions.push(PrAction::OpenUrl(pr.url.clone()));
                            }
                        });
                        if st.desc_open {
                            ui.add_space(8.0);
                            if pr.body.trim().is_empty() {
                                ui.label(RichText::new("（暂无描述）").color(pal.text_muted));
                            } else {
                                let md = render_markdown(ui, &pr.body, icons, pal, font_size);
                                if let Some(u) = md.open_url {
                                    actions.push(PageAction::OpenUrl(u));
                                }
                                if let Some(c) = md.copied {
                                    actions.push(PageAction::CopyText(c));
                                }
                            }
                        }
                    });
            });

        // ---- Bottom private review composer (Collapsed or Expanded matching Screenshot 1) ----
        egui::Frame::NONE
            .inner_margin(Margin {
                left: 20,
                right: 20,
                top: 6,
                bottom: 14,
            })
            .show(&mut rui, |ui| {
                egui::Frame::NONE
                    .fill(pal.composer_bg)
                    .stroke(Stroke::new(1.0, pal.composer_border))
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width((ui.available_width() - 4.0).max(160.0));
                        if st.composer_expanded {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let (mr, mresp) =
                                    ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                                ui.painter().hline(
                                    mr.left() + 4.0..=mr.right() - 4.0,
                                    mr.center().y,
                                    Stroke::new(1.4, pal.text_muted),
                                );
                                compact_tooltip(mresp.clone(), "收起审查框");
                                if mresp.clicked() {
                                    st.composer_expanded = false;
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "正在审查 {} #{} ⌄",
                                        pr.repo, pr.number
                                    ))
                                    .size(11.8)
                                    .color(pal.text_secondary),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let cm = icon_button(
                                        ui,
                                        VecIcon::MoreVert,
                                        20.0,
                                        pal.text_muted,
                                        pal.hover,
                                        "审查菜单",
                                    );
                                    if cm.clicked() {
                                        st.open_popup = if st.open_popup == OpenPopup::ComposerMenu
                                        {
                                            OpenPopup::None
                                        } else {
                                            OpenPopup::ComposerMenu
                                        };
                                    }
                                    if st.open_popup == OpenPopup::ComposerMenu {
                                        popup_anchor = Some((
                                            OpenPopup::ComposerMenu,
                                            Pos2::new(cm.rect.right() - 150.0, cm.rect.top() - 96.0),
                                        ));
                                    }
                                });
                            });
                            if let Some(ctx_lbl) = st.composer_context.clone() {
                                ui.add_space(6.0);
                                egui::Frame::NONE
                                    .fill(pal.surface_secondary)
                                    .stroke(Stroke::new(0.8, pal.border))
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::symmetric(8, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            let (ir, _) = ui.allocate_exact_size(
                                                Vec2::splat(13.0),
                                                Sense::hover(),
                                            );
                                            paint_icon(
                                                ui.painter(),
                                                ir,
                                                VecIcon::InfoCircle,
                                                pal.text_secondary,
                                            );
                                            ui.label(
                                                RichText::new(&ctx_lbl)
                                                    .size(11.6)
                                                    .color(pal.text_emphasis),
                                            );
                                            if icon_button(
                                                ui,
                                                VecIcon::XClose,
                                                14.0,
                                                pal.text_muted,
                                                pal.hover,
                                                "移除上下文",
                                            )
                                            .clicked()
                                            {
                                                st.composer_context = None;
                                            }
                                        });
                                    });
                            }
                            ui.add_space(6.0);
                        } else if st.attach_diff {
                            ui.horizontal(|ui| {
                                egui::Frame::NONE
                                    .fill(pal.surface_tertiary)
                                    .stroke(Stroke::new(0.8, pal.border))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            let tag = if st.diff_cache.contains_key(&pr_key) {
                                                format!("已附加 PR #{} Diff", pr.number)
                                            } else {
                                                format!("正在加载 PR #{} Diff…", pr.number)
                                            };
                                            ui.label(
                                                RichText::new(tag)
                                                    .size(11.0)
                                                    .color(pal.text_secondary),
                                            );
                                            if icon_button(
                                                ui,
                                                VecIcon::XClose,
                                                14.0,
                                                pal.text_muted,
                                                pal.hover,
                                                "移除 Diff 附件",
                                            )
                                            .clicked()
                                            {
                                                st.attach_diff = false;
                                            }
                                        });
                                    });
                            });
                            ui.add_space(5.0);
                        }

                        let te = ui.add(
                            egui::TextEdit::singleline(&mut st.review_draft)
                                .frame(egui::Frame::NONE)
                                .hint_text(if st.composer_expanded {
                                    "就此拉取请求提问"
                                } else {
                                    "私下审查此内容：查找缺陷和回归问题。"
                                })
                                .desired_width(ui.available_width()),
                        );
                        if st.focus_composer_req {
                            te.request_focus();
                            st.focus_composer_req = false;
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if icon_button(
                                ui,
                                VecIcon::Plus,
                                22.0,
                                if st.attach_diff {
                                    pal.accent
                                } else {
                                    pal.text_muted
                                },
                                pal.hover,
                                "附加 PR Diff 上下文",
                            )
                            .clicked()
                            {
                                st.attach_diff = !st.attach_diff;
                                if st.attach_diff
                                    && !st.diff_cache.contains_key(&pr_key)
                                    && !st.diff_loading
                                {
                                    st.diff_loading = true;
                                    pr_actions.push(PrAction::LoadDiff {
                                        repo: pr.repo.clone(),
                                        number: pr.number,
                                    });
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let send_ready =
                                    !st.review_draft.trim().is_empty() || st.composer_expanded;
                                let (sr, sresp) =
                                    ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                                ui.painter().circle_filled(
                                    sr.center(),
                                    13.0,
                                    if send_ready {
                                        pal.send_ready
                                    } else {
                                        pal.send_idle
                                    },
                                );
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(sr.center(), Vec2::splat(12.5)),
                                    VecIcon::ArrowUp,
                                    Color32::WHITE,
                                );
                                if icon_button(
                                    ui,
                                    VecIcon::Mic,
                                    22.0,
                                    pal.text_muted,
                                    pal.hover,
                                    "语音输入",
                                )
                                .clicked()
                                {
                                    st.focus_composer_req = true;
                                }
                                if icon_button(
                                    ui,
                                    VecIcon::Sliders,
                                    22.0,
                                    if st.diff_tab {
                                        pal.accent
                                    } else {
                                        pal.text_muted
                                    },
                                    pal.hover,
                                    "切换差异视图",
                                )
                                .clicked()
                                {
                                    st.diff_tab = !st.diff_tab;
                                    if st.diff_tab
                                        && !st.diff_cache.contains_key(&pr_key)
                                        && !st.diff_loading
                                    {
                                        st.diff_loading = true;
                                        pr_actions.push(PrAction::LoadDiff {
                                            repo: pr.repo.clone(),
                                            number: pr.number,
                                        });
                                    }
                                }
                                let submit = sresp.clicked()
                                    || (te.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                                if submit {
                                    let q = if st.review_draft.trim().is_empty() {
                                        if let Some(ctx) = &st.composer_context {
                                            format!("请协助处理：{ctx}。")
                                        } else {
                                            "查找此 PR 的潜在缺陷、边界问题和回归风险。".to_owned()
                                        }
                                    } else {
                                        std::mem::take(&mut st.review_draft)
                                    };
                                    let ctx_line = st
                                        .composer_context
                                        .as_deref()
                                        .map(|c| format!("\n上下文：{c}"))
                                        .unwrap_or_default();
                                    let mut prompt = format!(
                                        "针对 PR {}#{}（{}，{}）：{ctx_line}\n{q}",
                                        pr.repo, pr.number, pr.title, pr.url
                                    );
                                    if st.attach_diff
                                        && let Some(diff) = st.diff_cache.get(&pr_key)
                                    {
                                        let snippet: String = diff.chars().take(16_000).collect();
                                        prompt.push_str("\n\n```diff\n");
                                        prompt.push_str(&snippet);
                                        prompt.push_str("\n```");
                                    }
                                    st.attach_diff = false;
                                    st.composer_expanded = false;
                                    st.composer_context = None;
                                    pr_actions.push(PrAction::AskAi(prompt));
                                }
                            });
                        });
                    });
            });

        // ---- Anchored Floating Popovers matching all 12 screenshots ----
        if let Some((kind, pos)) = popup_anchor {
            let pop_id = egui::Id::unique("pr-active-popup");
            let mut close_pop = false;
            let resp = egui::Area::new(pop_id)
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ui.ctx(), |ui| {
                    egui::Frame::NONE
                        .fill(pal.menu_bg)
                        .stroke(Stroke::new(1.0, pal.menu_border))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(6))
                        .shadow(egui::Shadow {
                            offset: [0, 6],
                            blur: 20,
                            spread: 0,
                            color: Color32::from_black_alpha(if dark { 110 } else { 32 }),
                        })
                        .show(ui, |ui| match kind {
                            OpenPopup::StateMenu => {
                                ui.set_width(142.0);
                                let cur = if pr.is_draft {
                                    "draft"
                                } else if pr.state == "CLOSED" {
                                    "closed"
                                } else {
                                    "open"
                                };
                                for (k, lbl) in [
                                    ("draft", "草稿"),
                                    ("open", "已打开"),
                                    ("closed", "已关闭"),
                                ] {
                                    if menu_row(ui, lbl, Some(cur == k), 142.0, pal) {
                                        if cur != k {
                                            pr_actions.push(PrAction::MutateState {
                                                repo: pr.repo.clone(),
                                                number: pr.number,
                                                target: k,
                                            });
                                        }
                                        close_pop = true;
                                    }
                                }
                            }
                            OpenPopup::DiffDisplayMenu => {
                                ui.set_width(184.0);
                                if menu_row(ui, "自动换行", Some(st.diff_prefs.wrap_diff), 184.0, pal) {
                                    st.diff_prefs.wrap_diff = !st.diff_prefs.wrap_diff;
                                }
                                if menu_row(ui, "词级差异", Some(st.diff_prefs.word_diff), 184.0, pal) {
                                    st.diff_prefs.word_diff = !st.diff_prefs.word_diff;
                                }
                                if menu_row(ui, "隐藏导入内容", Some(st.diff_prefs.hide_imports), 184.0, pal) {
                                    st.diff_prefs.hide_imports = !st.diff_prefs.hide_imports;
                                }
                                if menu_row(
                                    ui,
                                    "默认折叠测试文件",
                                    Some(st.diff_prefs.collapse_tests),
                                    184.0,
                                    pal,
                                ) {
                                    st.diff_prefs.collapse_tests = !st.diff_prefs.collapse_tests;
                                }
                            }
                            OpenPopup::MoreMenu => {
                                ui.set_width(188.0);
                                if st.diff_tab {
                                    if menu_row(ui, "自动换行", Some(st.diff_prefs.wrap_diff), 188.0, pal) {
                                        st.diff_prefs.wrap_diff = !st.diff_prefs.wrap_diff;
                                    }
                                    if menu_row(ui, "词级差异", Some(st.diff_prefs.word_diff), 188.0, pal) {
                                        st.diff_prefs.word_diff = !st.diff_prefs.word_diff;
                                    }
                                    if menu_row(ui, "隐藏导入内容", Some(st.diff_prefs.hide_imports), 188.0, pal) {
                                        st.diff_prefs.hide_imports = !st.diff_prefs.hide_imports;
                                    }
                                    if menu_row(
                                        ui,
                                        "默认折叠测试文件",
                                        Some(st.diff_prefs.collapse_tests),
                                        188.0,
                                        pal,
                                    ) {
                                        st.diff_prefs.collapse_tests = !st.diff_prefs.collapse_tests;
                                    }
                                    let (sr, _) = ui.allocate_exact_size(
                                        Vec2::new(188.0, 6.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().hline(
                                        sr.left() + 8.0..=sr.right() - 8.0,
                                        sr.center().y,
                                        Stroke::new(0.6, pal.border),
                                    );
                                }
                                let is_pin = st.pinned_prs.contains(&pr_key);
                                if menu_row(
                                    ui,
                                    if is_pin {
                                        "取消侧边栏置顶"
                                    } else {
                                        "在侧边栏置顶"
                                    },
                                    None,
                                    188.0,
                                    pal,
                                ) {
                                    if is_pin {
                                        st.pinned_prs.remove(&pr_key);
                                    } else {
                                        st.pinned_prs.insert(pr_key.clone());
                                    }
                                    close_pop = true;
                                }
                                if menu_row(ui, "复制 GitHub 链接", None, 188.0, pal) {
                                    pr_actions.push(PrAction::CopyText(pr.url.clone()));
                                    close_pop = true;
                                }
                                if menu_row(ui, "在 GitHub 中打开", None, 188.0, pal) {
                                    pr_actions.push(PrAction::OpenUrl(pr.url.clone()));
                                    close_pop = true;
                                }
                                if !st.diff_tab
                                    && menu_row(ui, "查看本地 Git 差异", None, 188.0, pal)
                                {
                                    st.show_local = true;
                                    close_pop = true;
                                }
                            }
                            OpenPopup::MergeMenu => {
                                ui.set_width(164.0);
                                if menu_row(ui, "在 GitHub 合并", None, 164.0, pal) {
                                    pr_actions.push(PrAction::OpenUrl(pr.url.clone()));
                                    close_pop = true;
                                }
                                if menu_row(ui, "复制 GitHub 链接", None, 164.0, pal) {
                                    pr_actions.push(PrAction::CopyText(pr.url.clone()));
                                    close_pop = true;
                                }
                                if menu_row(ui, "让 AI 审查此 PR", None, 164.0, pal) {
                                    st.composer_expanded = true;
                                    st.composer_context = Some(format!("代码审查 - PR #{}", pr.number));
                                    st.focus_composer_req = true;
                                    close_pop = true;
                                }
                                if menu_row(ui, "查看本地 Git 差异", None, 164.0, pal) {
                                    st.show_local = true;
                                    close_pop = true;
                                }
                            }
                            OpenPopup::ComposerMenu => {
                                ui.set_width(150.0);
                                if menu_row(ui, "切换差异视图", None, 150.0, pal) {
                                    st.diff_tab = !st.diff_tab;
                                    close_pop = true;
                                }
                                if menu_row(ui, "在 GitHub 打开", None, 150.0, pal) {
                                    pr_actions.push(PrAction::OpenUrl(pr.url.clone()));
                                    close_pop = true;
                                }
                                if menu_row(ui, "收起审查框", None, 150.0, pal) {
                                    st.composer_expanded = false;
                                    close_pop = true;
                                }
                            }
                            OpenPopup::LabelPicker => {
                                ui.set_width(220.0);
                                ui.label(
                                    RichText::new("应用标签")
                                        .size(11.4)
                                        .color(pal.text_muted),
                                );
                                ui.add_space(4.0);
                                egui::Frame::NONE
                                    .fill(pal.surface_secondary)
                                    .stroke(Stroke::new(0.8, pal.border))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(8, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            let (sr, _) = ui.allocate_exact_size(
                                                Vec2::splat(12.0),
                                                Sense::hover(),
                                            );
                                            paint_icon(
                                                ui.painter(),
                                                sr,
                                                VecIcon::Search,
                                                pal.text_muted,
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(&mut st.label_search)
                                                    .frame(egui::Frame::NONE)
                                                    .hint_text("搜索标签")
                                                    .desired_width(176.0),
                                            );
                                        });
                                    });
                                ui.add_space(5.0);
                                let q = st.label_search.trim().to_ascii_lowercase();
                                if let Some(meta) = st.repo_meta.get(&pr.repo) {
                                    let vis_n = meta
                                        .labels
                                        .iter()
                                        .filter(|lbl| {
                                            q.is_empty()
                                                || lbl.name.to_ascii_lowercase().contains(&q)
                                        })
                                        .count();
                                    let list_h = (vis_n as f32 * 26.5).clamp(28.0, 260.0);
                                    ScrollArea::vertical()
                                        .id_salt("pr-labels-scroll")
                                        .max_height(260.0)
                                        .min_scrolled_height(list_h)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            for lbl in &meta.labels {
                                                if !q.is_empty()
                                                    && !lbl.name.to_ascii_lowercase().contains(&q)
                                                {
                                                    continue;
                                                }
                                                let active =
                                                    pr.labels.iter().any(|x| x.name == lbl.name);
                                                let dot = parse_hex_color(&lbl.color, pal.accent);
                                                let (rr, rresp) = ui.allocate_exact_size(
                                                    Vec2::new(212.0, 26.0),
                                                    Sense::click(),
                                                );
                                                if rresp.hovered() {
                                                    ui.painter().rect_filled(
                                                        rr,
                                                        CornerRadius::same(6),
                                                        pal.hover,
                                                    );
                                                }
                                                ui.painter().circle_filled(
                                                    Pos2::new(rr.left() + 10.0, rr.center().y),
                                                    4.0,
                                                    dot,
                                                );
                                                ui.painter().text(
                                                    Pos2::new(rr.left() + 22.0, rr.center().y),
                                                    egui::Align2::LEFT_CENTER,
                                                    &lbl.name,
                                                    FontId::proportional(12.0),
                                                    pal.text_emphasis,
                                                );
                                                if active {
                                                    paint_icon(
                                                        ui.painter(),
                                                        Rect::from_center_size(
                                                            Pos2::new(rr.right() - 12.0, rr.center().y),
                                                            Vec2::splat(11.0),
                                                        ),
                                                        VecIcon::Check,
                                                        pal.accent,
                                                    );
                                                }
                                                if rresp.clicked() {
                                                    pr_actions.push(PrAction::ToggleLabel {
                                                        repo: pr.repo.clone(),
                                                        number: pr.number,
                                                        label: lbl.name.clone(),
                                                        add: !active,
                                                    });
                                                }
                                            }
                                        });
                                } else {
                                    ui.label(
                                        RichText::new("正在加载仓库标签…")
                                            .size(11.6)
                                            .color(pal.text_muted),
                                    );
                                }
                            }
                            OpenPopup::ReviewerSearch => {
                                ui.set_width(240.0);
                                let mut submit_rev = false;
                                egui::Frame::NONE
                                    .fill(pal.surface_secondary)
                                    .stroke(Stroke::new(0.8, pal.border))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(8, 5))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            let (sr, _) = ui.allocate_exact_size(
                                                Vec2::splat(12.0),
                                                Sense::hover(),
                                            );
                                            paint_icon(
                                                ui.painter(),
                                                sr,
                                                VecIcon::Search,
                                                pal.text_muted,
                                            );
                                            let te = ui.add(
                                                egui::TextEdit::singleline(&mut st.reviewer_search)
                                                    .frame(egui::Frame::NONE)
                                                    .hint_text("请求谁来评审...")
                                                    .desired_width(196.0),
                                            );
                                            if te.lost_focus()
                                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                            {
                                                submit_rev = true;
                                            }
                                        });
                                    });
                                ui.add_space(5.0);
                                let q = st.reviewer_search.trim().to_ascii_lowercase();
                                if submit_rev && !q.is_empty() {
                                    let rev = st.reviewer_search.trim().to_owned();
                                    st.reviewer_search.clear();
                                    pr_actions.push(PrAction::AddReviewer {
                                        repo: pr.repo.clone(),
                                        number: pr.number,
                                        reviewer: rev,
                                    });
                                    close_pop = true;
                                }
                                if let Some(meta) = st.repo_meta.get(&pr.repo) {
                                    let matches: Vec<&RepoUser> = meta
                                        .users
                                        .iter()
                                        .filter(|u| {
                                            q.is_empty()
                                                || u.login.to_ascii_lowercase().contains(&q)
                                                || u.name.to_ascii_lowercase().contains(&q)
                                        })
                                        .collect();
                                    if matches.is_empty() {
                                        ui.label(
                                            RichText::new("按名字或 GitHub 用户名搜索")
                                                .size(11.4)
                                                .color(pal.text_muted),
                                        );
                                    } else {
                                        for u in matches.into_iter().take(8) {
                                            let lbl = if u.name.is_empty() {
                                                u.login.clone()
                                            } else {
                                                format!("{} ({})", u.name, u.login)
                                            };
                                            if menu_row(ui, &lbl, None, 236.0, pal) {
                                                pr_actions.push(PrAction::AddReviewer {
                                                    repo: pr.repo.clone(),
                                                    number: pr.number,
                                                    reviewer: u.login.clone(),
                                                });
                                                close_pop = true;
                                            }
                                        }
                                    }
                                } else {
                                    ui.label(
                                        RichText::new("按名字或 GitHub 用户名搜索")
                                            .size(11.4)
                                            .color(pal.text_muted),
                                    );
                                }
                            }
                            OpenPopup::Comments => {
                                ui.set_width(316.0);
                                let res_n = pr.comments.iter().filter(|c| c.resolved).count();
                                let out_n = pr.comments.iter().filter(|c| c.outdated).count();
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for (idx, lbl) in [
                                        (0u8, format!("{unresolved_n} 条未解决")),
                                        (1, if res_n > 0 { format!("{res_n} 已解决") } else { "已解决".to_owned() }),
                                        (2, if out_n > 0 { format!("{out_n} 已过时") } else { "已过时".to_owned() }),
                                    ] {
                                        let act = st.comment_tab == idx;
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(lbl).size(11.2).color(
                                                        if act {
                                                            pal.text_emphasis
                                                        } else {
                                                            pal.text_muted
                                                        },
                                                    ),
                                                )
                                                .fill(if act {
                                                    pal.surface_tertiary
                                                } else {
                                                    Color32::TRANSPARENT
                                                })
                                                .corner_radius(CornerRadius::same(10)),
                                            )
                                            .clicked()
                                        {
                                            st.comment_tab = idx;
                                        }
                                    }
                                });
                                ui.add_space(6.0);
                                let filtered: Vec<&PrComment> = pr
                                    .comments
                                    .iter()
                                    .filter(|c| match st.comment_tab {
                                        1 => c.resolved,
                                        2 => c.outdated,
                                        _ => !c.resolved && !c.outdated,
                                    })
                                    .collect();
                                if filtered.is_empty() {
                                    ui.label(
                                        RichText::new("暂无评论记录")
                                            .size(11.8)
                                            .color(pal.text_muted),
                                    );
                                } else {
                                    let section = if filtered.iter().any(|c| c.is_bot) {
                                        "Agents"
                                    } else {
                                        "Reviewers"
                                    };
                                    ui.label(
                                        RichText::new(section)
                                            .size(11.0)
                                            .color(pal.text_muted),
                                    );
                                    ui.add_space(4.0);
                                    let c_h = (filtered.len() as f32 * 64.0).clamp(64.0, 260.0);
                                    ScrollArea::vertical()
                                        .id_salt("pr-comments-pop")
                                        .max_height(260.0)
                                        .min_scrolled_height(c_h)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            for c in filtered {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 5.0;
                                                    if !c.resolved && !c.outdated {
                                                        let (dr, _) = ui.allocate_exact_size(
                                                            Vec2::splat(6.0),
                                                            Sense::hover(),
                                                        );
                                                        ui.painter().circle_filled(
                                                            dr.center(),
                                                            2.6,
                                                            Color32::from_rgb(0x2F, 0x81, 0xF7),
                                                        );
                                                    }
                                                    icons.draw_brand(
                                                        ui,
                                                        BrandIcon::GitHub,
                                                        13.0,
                                                        dark,
                                                    );
                                                    ui.label(
                                                        strong_text(
                                                            &c.author,
                                                            11.8,
                                                            pal.text_emphasis,
                                                        ),
                                                    );
                                                    ui.label(
                                                        RichText::new(rel_time(&c.created_at))
                                                            .size(11.0)
                                                            .color(pal.text_muted),
                                                    );
                                                });
                                                let preview: String =
                                                    c.body.replace('\n', " ").chars().take(110).collect();
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(preview)
                                                            .size(11.4)
                                                            .color(pal.text_secondary),
                                                    )
                                                    .wrap(),
                                                );
                                                ui.add_space(6.0);
                                            }
                                        });
                                }
                            }
                            OpenPopup::None => {}
                        });
                })
                .response;
            if close_pop
                || ui.input(|i| i.key_pressed(egui::Key::Escape))
                || (prev_popup == kind
                    && ui.input(|i| i.pointer.any_click())
                    && !resp.rect.contains(
                        ui.input(|i| i.pointer.interact_pos())
                            .unwrap_or(Pos2::new(-1.0, -1.0)),
                    ))
            {
                st.open_popup = OpenPopup::None;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{middle_truncate, parse_pr_url, rel_time};

    #[test]
    fn parse_github_pr_urls() {
        assert_eq!(
            parse_pr_url("https://github.com/BreezellCode/BreezellCode/pull/6"),
            Some(("BreezellCode/BreezellCode".to_owned(), 6))
        );
        assert_eq!(
            parse_pr_url("github.com/owner/repo/pull/42/files"),
            Some(("owner/repo".to_owned(), 42))
        );
        assert_eq!(parse_pr_url("not a url"), None);
        assert_eq!(parse_pr_url("https://github.com/owner/repo/issues/5"), None);
    }

    #[test]
    fn truncate_and_rel_time_work() {
        assert_eq!(middle_truncate("short", 16), "short");
        let long = middle_truncate("plugin/kusesad1122-anti-loop-guard-0.2.0", 24);
        assert!(long.contains('…'));
        assert!(long.chars().count() <= 24);
        assert_eq!(rel_time(""), "");
    }
}
