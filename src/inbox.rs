// SPDX-License-Identifier: GPL-3.0-or-later
//! Multi-session inbox: discover pending agent turns across all repositories,
//! route `verdict hook` Stop events into a running inbox window via atomic files
//! under `<config_dir>/inbox/`, and switch or auto-advance between sessions.

use crate::config;
use crate::followup::Asked;
use crate::git;
use crate::hook_session::{self, SessionState};
use crate::review::{Review, Submitted};
use crate::risk::{self, Severity};
use crate::session;
use crate::store;
use crate::ui::{Mode, UiConfig};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A running inbox refreshes its heartbeat every 2 seconds; hooks treat a lease
/// older than this as stale so a crashed inbox can never wedge an agent.
const LEASE_STALE_SECS: u64 = 10;
const LEASE_HEARTBEAT: Duration = Duration::from_secs(2);
const POLL_INTERVAL: Duration = Duration::from_secs(1);
const LAUNCH_LOCK_STALE_SECS: u64 = 15;
const LAUNCH_WAIT_TIMEOUT: Duration = Duration::from_secs(6);

/// `<config_dir>/inbox/`.
pub fn inbox_dir() -> PathBuf {
    crate::highlight::config_dir().join("inbox")
}

fn active_path() -> PathBuf {
    inbox_dir().join("active.json")
}

fn launch_lock_path() -> PathBuf {
    inbox_dir().join("launch.lock")
}

/// Result of attempting to route a `verdict hook` Stop event into the inbox.
pub enum RouteResult {
    /// The reviewer submitted a decision in the inbox.
    Handled(InboxResponse),
    /// The inbox was running and accepted the request, then closed before submitting.
    ClosedBeforeSubmit,
    /// No inbox was running and one could not be spawned (caller should fall back).
    Unavailable,
}

struct LaunchLock {
    path: PathBuf,
}

impl LaunchLock {
    fn try_acquire_at(path: PathBuf) -> Option<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // Recover stale lockfiles left by a crashed launcher.
        if let Ok(meta) = std::fs::metadata(&path)
            && let Ok(mtime) = meta.modified()
            && mtime
                .elapsed()
                .is_ok_and(|d| d.as_secs() > LAUNCH_LOCK_STALE_SECS)
        {
            let _ = std::fs::remove_file(&path);
        }
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .ok()?;
        Some(Self { path })
    }
}

impl Drop for LaunchLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn spawn_detached_inbox() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["inbox", "--gui"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Start in its own session so the agent closing its hook process group
        // never kills the persistent inbox window.
        unsafe {
            cmd.pre_exec(|| {
                let _ = rustix::process::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn().is_ok()
}

fn wait_for_running(timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if is_running() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    is_running()
}

/// Ensure a single-instance `verdict inbox` is running (spawning a detached GUI
/// window on demand when `can_spawn_gui` is true) and route `req` into it.
pub fn ensure_running_and_route(req: &InboxRequest, can_spawn_gui: bool) -> RouteResult {
    if !is_running() {
        if !can_spawn_gui {
            return RouteResult::Unavailable;
        }
        if let Some(_lock) = LaunchLock::try_acquire_at(launch_lock_path()) {
            if !is_running() {
                if !spawn_detached_inbox() {
                    return RouteResult::Unavailable;
                }
                if !wait_for_running(LAUNCH_WAIT_TIMEOUT) {
                    return RouteResult::Unavailable;
                }
            }
        } else if !wait_for_running(LAUNCH_WAIT_TIMEOUT) {
            return RouteResult::Unavailable;
        }
    }
    match route_hook(req) {
        Some(resp) => RouteResult::Handled(resp),
        None => RouteResult::ClosedBeforeSubmit,
    }
}

fn request_path(id: &str) -> Option<PathBuf> {
    Some(
        inbox_dir()
            .join("requests")
            .join(format!("{}.json", session::safe_id(id)?)),
    )
}

fn response_path(id: &str) -> Option<PathBuf> {
    Some(
        inbox_dir()
            .join("responses")
            .join(format!("{}.json", session::safe_id(id)?)),
    )
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ActiveLease {
    pid: u32,
    updated: u64,
}

/// RAII lease advertising a running `verdict inbox` process to hooks.
pub struct InboxLease {
    pid: u32,
    last_beat: Instant,
}

impl InboxLease {
    /// Claim the inbox lease and write the initial heartbeat.
    pub fn acquire() -> Self {
        let lease = Self {
            pid: std::process::id(),
            last_beat: Instant::now() - LEASE_HEARTBEAT,
        };
        let mut lease = lease;
        lease.beat();
        lease
    }

    /// Refresh the heartbeat file if at least `LEASE_HEARTBEAT` has elapsed.
    pub fn beat(&mut self) {
        if self.last_beat.elapsed() < LEASE_HEARTBEAT {
            return;
        }
        let body = ActiveLease {
            pid: self.pid,
            updated: now_secs(),
        };
        if let Ok(json) = serde_json::to_vec(&body) {
            let _ = store::write_atomic(&active_path(), &json);
        }
        self.last_beat = Instant::now();
    }
}

impl Drop for InboxLease {
    fn drop(&mut self) {
        let p = active_path();
        if let Ok(text) = std::fs::read_to_string(&p)
            && let Ok(cur) = serde_json::from_str::<ActiveLease>(&text)
            && cur.pid == self.pid
        {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// True when a `verdict inbox` instance is currently alive and heartbeating.
pub fn is_running() -> bool {
    let Ok(text) = std::fs::read_to_string(active_path()) else {
        return false;
    };
    let Ok(cur) = serde_json::from_str::<ActiveLease>(&text) else {
        return false;
    };
    now_secs().saturating_sub(cur.updated) <= LEASE_STALE_SECS
}

/// Payload written by a `verdict hook` Stop process when routing into the inbox.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InboxRequest {
    pub id: String,
    pub repo_root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_to: Option<u64>,
    pub created: u64,
}

/// Reply written by `verdict inbox` when the reviewer submits a waiting hook session.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InboxResponse {
    pub submitted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<Asked>,
}

/// Hand a Stop-hook review to a running `verdict inbox` and wait for its decision.
/// Returns `None` if no inbox is running or if the inbox closes before submitting.
pub fn route_hook(req: &InboxRequest) -> Option<InboxResponse> {
    if !is_running() {
        return None;
    }
    let req_path = request_path(&req.id)?;
    let resp_path = response_path(&req.id)?;
    let _ = std::fs::remove_file(&resp_path);
    let bytes = serde_json::to_vec(req).ok()?;
    store::write_atomic(&req_path, &bytes).ok()?;

    loop {
        if let Ok(text) = std::fs::read_to_string(&resp_path)
            && let Ok(resp) = serde_json::from_str::<InboxResponse>(&text)
        {
            let _ = std::fs::remove_file(&resp_path);
            let _ = std::fs::remove_file(&req_path);
            return Some(resp);
        }
        if !is_running() {
            let _ = std::fs::remove_file(&req_path);
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn read_request(id: &str) -> Option<InboxRequest> {
    let p = request_path(id)?;
    let text = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(&text).ok()
}

fn read_all_requests() -> HashMap<String, InboxRequest> {
    let mut out = HashMap::new();
    let Ok(entries) = std::fs::read_dir(inbox_dir().join("requests")) else {
        return out;
    };
    for e in entries.flatten() {
        let Ok(text) = std::fs::read_to_string(e.path()) else {
            continue;
        };
        if let Ok(req) = serde_json::from_str::<InboxRequest>(&text) {
            out.insert(req.id.clone(), req);
        }
    }
    out
}

/// One pending session shown in the multi-session inbox sidebar/switcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboxItem {
    pub id: String,
    pub short_id: String,
    pub repo_name: String,
    pub repo_root: PathBuf,
    /// All distinct git repositories touched by this session.
    pub repos: Vec<PathBuf>,
    pub agent: String,
    pub summary: String,
    pub files: usize,
    pub pending_hunks: usize,
    pub high_flags: usize,
    /// True when a live `verdict hook` Stop process is waiting on this review.
    pub waiting_hook: bool,
    pub updated_at: u64,
}

impl InboxItem {
    /// Compact human-readable age (`"now"`, `"4m"`, `"2h"`, `"3d"`).
    pub fn age_label(&self) -> String {
        format_age(self.updated_at, now_secs())
    }
}

/// Format an elapsed duration between two Unix timestamps.
pub fn format_age(updated_at: u64, now: u64) -> String {
    let diff = now.saturating_sub(updated_at);
    if diff < 60 {
        "now".into()
    } else if diff < 3600 {
        format!("{}m", diff / 60)
    } else if diff < 86_400 {
        format!("{}h", diff / 3600)
    } else {
        format!("{}d", diff / 86_400)
    }
}

#[derive(Clone)]
struct CachedScan {
    stamp: u64,
    file_count: usize,
    waiting_hook: bool,
    item: Option<InboxItem>,
}

/// Scan all sessions with pending changes across all repositories.
fn scan_items(cache: &mut HashMap<String, CachedScan>) -> Vec<InboxItem> {
    let requests = read_all_requests();
    let entries = hook_session::list();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();

    for entry in entries {
        let waiting = requests.get(&entry.id);
        if entry.files == 0 && waiting.is_none() {
            cache.remove(&entry.id);
            continue;
        }
        seen.insert(entry.id.clone());
        let stamp = session_stamp(&entry.id).max(waiting.map_or(0, |r| r.created));
        let waiting_hook = waiting.is_some();
        if let Some(hit) = cache.get(&entry.id)
            && hit.stamp == stamp
            && hit.file_count == entry.files
            && hit.waiting_hook == waiting_hook
        {
            if let Some(item) = &hit.item {
                out.push(item.clone());
            }
            continue;
        }

        let built = build_item(&entry.id, waiting, stamp);
        cache.insert(
            entry.id.clone(),
            CachedScan {
                stamp,
                file_count: entry.files,
                waiting_hook,
                item: built.clone(),
            },
        );
        if let Some(item) = built {
            out.push(item);
        }
    }
    cache.retain(|k, _| seen.contains(k));

    out.sort_by(|a, b| {
        b.waiting_hook
            .cmp(&a.waiting_hook)
            .then_with(|| (b.high_flags > 0).cmp(&(a.high_flags > 0)))
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

fn session_stamp(id: &str) -> u64 {
    let Some(safe) = session::safe_id(id) else {
        return 0;
    };
    let sp = crate::highlight::config_dir()
        .join("sessions")
        .join(safe)
        .join("state.json");
    std::fs::metadata(sp)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

fn format_repo_names(repos: &[PathBuf], fallback: &Path) -> String {
    let names: Vec<String> = repos
        .iter()
        .filter_map(|r| r.file_name().and_then(|n| n.to_str()))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    match names.as_slice() {
        [] => fallback
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(".")
            .to_owned(),
        [only] => only.clone(),
        [a, b] => format!("{a}, {b}"),
        [a, b, rest @ ..] => format!("{a}, {b} +{}", rest.len()),
    }
}

fn build_item(id: &str, waiting: Option<&InboxRequest>, updated_at: u64) -> Option<InboxItem> {
    let state = hook_session::load(id)?;
    let (repo_root, files) = hook_session::load_diffs(id, waiting.is_some(), None)?;
    if files.is_empty() {
        return None;
    }
    let repos = hook_session::active_repos(id);
    if repos.is_empty() {
        return None;
    }
    let review_cfg = config::load_for(&repo_root);
    let insights = risk::analyze_fast(&files, &review_cfg);
    let high_flags: usize = insights
        .iter()
        .flat_map(|ins| &ins.flags)
        .filter(|f| f.severity() == Severity::High)
        .count();
    let pending_hunks: usize = files.iter().map(|f| f.hunks.len()).sum();
    let repo_name = format_repo_names(&repos, &repo_root);
    let short_id: String = id.chars().take(8).collect();
    Some(InboxItem {
        id: id.to_owned(),
        short_id,
        repo_name,
        repo_root,
        repos,
        agent: state.agent().name.clone(),
        summary: state.summary_text(),
        files: files.len(),
        pending_hunks,
        high_flags,
        waiting_hook: waiting.is_some(),
        updated_at,
    })
}

/// Shared multi-session inbox controller used by both GUI and TUI.
pub struct Inbox {
    lease: Option<InboxLease>,
    pub items: Vec<InboxItem>,
    pub active_id: Option<String>,
    cache: HashMap<String, CachedScan>,
    last_poll: Instant,
}

impl Inbox {
    /// Open an inbox, optionally claiming the live heartbeat lease for hook routing.
    pub fn open(acquire_lease: bool) -> Self {
        let mut inbox = Self {
            lease: acquire_lease.then(InboxLease::acquire),
            items: Vec::new(),
            active_id: None,
            cache: HashMap::new(),
            last_poll: Instant::now(),
        };
        inbox.refresh();
        inbox
    }

    /// Re-scan all pending sessions right now. Returns `true` if the list changed.
    pub fn refresh(&mut self) -> bool {
        let next = scan_items(&mut self.cache);
        let changed = next != self.items;
        self.items = next;
        self.last_poll = Instant::now();
        changed
    }

    /// Keep the heartbeat alive and periodically re-scan for new or updated sessions.
    pub fn poll(&mut self) -> bool {
        if let Some(lease) = &mut self.lease {
            lease.beat();
        }
        if self.last_poll.elapsed() < POLL_INTERVAL {
            return false;
        }
        self.refresh()
    }

    /// The first pending session to open initially (waiting hook first).
    pub fn first_id(&self) -> Option<String> {
        self.items.first().map(|i| i.id.clone())
    }

    /// The [`InboxItem`] for the currently active session, if still pending.
    pub fn active_item(&self) -> Option<&InboxItem> {
        let id = self.active_id.as_deref()?;
        self.items.iter().find(|i| i.id == id)
    }

    /// Build a [`Review`] for session `id`, ready to display in GUI or TUI.
    pub fn load_session(
        &mut self,
        id: &str,
        ui_cfg: &UiConfig,
    ) -> Result<(PathBuf, Review, Mode), String> {
        let state =
            hook_session::load(id).ok_or_else(|| format!("session {id} is no longer available"))?;
        let req = read_request(id);
        let waiting = req.is_some();
        let (review_root, files) = hook_session::load_diffs(id, waiting, None)
            .filter(|(_, f)| !f.is_empty())
            .ok_or_else(|| format!("session {id} has no pending changes left"))?;
        let review_cfg = config::load_for(&review_root);
        let source = git::Source::Session { id: id.to_owned() };
        let mut review = Review::new(files, ui_cfg.split, source);
        review.auto_split = ui_cfg.auto_split;
        review.cfg = review_cfg;
        apply_turn_meta(&state, req.as_ref(), &review_root, &mut review);
        // `Source::Session` already scopes reloads to this session's files via
        // `hook_session::load_diffs`; don't freeze `Watch::only` to the initial set.
        review.watch = Some(crate::watch::Watch::lazy(&review_root, None, Vec::new()));
        review.prepare_fast(&review_root);
        self.active_id = Some(id.to_owned());
        let mode = if waiting { Mode::Hook } else { Mode::Session };
        Ok((review_root, review, mode))
    }

    /// Refresh Turn-tab metadata (`session`, `prior`, `agent_message`, `turn`) for
    /// the currently active inbox session from the latest `SessionState` and any
    /// waiting `InboxRequest`. Call before reloading so `prepare_fast` re-links `prior`.
    #[cfg(feature = "gui")]
    pub fn refresh_active_turn_meta(&self, repo: &Path, review: &mut Review) {
        let Some(id) = self.active_id.as_deref() else {
            return;
        };
        let Some(state) = hook_session::load(id) else {
            return;
        };
        let req = read_request(id);
        apply_turn_meta(&state, req.as_ref(), repo, review);
    }

    /// Empty placeholder review shown when the inbox has no pending sessions yet.
    pub fn empty_review(ui_cfg: &UiConfig) -> (PathBuf, Review, Mode) {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut review = Review::new(Vec::new(), ui_cfg.split, git::Source::Worktree);
        review.auto_split = ui_cfg.auto_split;
        (cwd, review, Mode::Session)
    }

    /// Deliver feedback for the active session after `Review::submit`, refresh the
    /// inbox list, and return `(optional_notice, next_session_id)`.
    pub fn complete_submit(
        &mut self,
        submitted: &Submitted,
        ui_cfg: &UiConfig,
    ) -> (Option<String>, Option<String>) {
        let Some(id) = self.active_id.clone() else {
            return (Some("No active session.".into()), self.first_id());
        };
        let notice = deliver_session_submit(&id, submitted, ui_cfg);
        self.cache.remove(&id);
        self.active_id = None;
        self.refresh();
        let next = self
            .items
            .iter()
            .find(|i| i.id != id)
            .or_else(|| self.items.first())
            .map(|i| i.id.clone());
        (notice, next)
    }

    /// Dismiss and remove session `id` from the inbox without touching any repo files.
    /// If a live `verdict hook` Stop process is waiting on it, unblock the hook cleanly.
    /// Returns `(status_notice, switch_target)` where `switch_target` is `Some(next)`
    /// only when the removed session was the currently active one.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub fn remove_session(&mut self, id: &str) -> (String, Option<Option<String>>) {
        if read_request(id).is_some() {
            let resp = InboxResponse {
                submitted: false,
                message: None,
                asked: Vec::new(),
            };
            if let (Some(resp_p), Ok(bytes)) = (response_path(id), serde_json::to_vec(&resp)) {
                let _ = store::write_atomic(&resp_p, &bytes);
            }
            if let Some(req_p) = request_path(id) {
                let _ = std::fs::remove_file(req_p);
            }
        }
        hook_session::remove(id);
        self.cache.remove(id);
        let was_active = self.active_id.as_deref() == Some(id);
        if was_active {
            self.active_id = None;
        }
        self.refresh();
        let short: String = id.chars().take(8).collect();
        let notice = format!("Removed session {short} from inbox.");
        let switch = was_active.then(|| self.first_id());
        (notice, switch)
    }

    /// Format pending inbox items as a plain-text table for `verdict inbox --list`.
    pub fn format_table(items: &[InboxItem]) -> String {
        if items.is_empty() {
            return "No pending sessions.\n".into();
        }
        let repo_w = items
            .iter()
            .map(|i| i.repo_name.len())
            .max()
            .unwrap_or(4)
            .max(4);
        let agent_w = items
            .iter()
            .map(|i| i.agent.len())
            .max()
            .unwrap_or(5)
            .max(5);
        let mut out = format!(
            "{:<4}  {:<repo_w$}  {:<agent_w$}  {:>5}  {:>5}  {:>4}  SUMMARY\n",
            "LIVE", "REPO", "AGENT", "HUNKS", "HIGH", "AGE"
        );
        for i in items {
            let live = if i.waiting_hook { "●" } else { " " };
            out.push_str(&format!(
                "{:<4}  {:<repo_w$}  {:<agent_w$}  {:>5}  {:>5}  {:>4}  {}\n",
                live,
                i.repo_name,
                i.agent,
                i.pending_hunks,
                i.high_flags,
                i.age_label(),
                i.summary
            ));
        }
        out
    }
}

fn apply_turn_meta(
    state: &SessionState,
    req: Option<&InboxRequest>,
    review_root: &Path,
    review: &mut Review,
) {
    review.session = Some(state.label());
    review.prior = state.asked.clone();
    let transcript = req
        .and_then(|r| r.transcript.as_deref())
        .or(state.transcript.as_deref())
        .map(Path::new);
    let turn_to = req
        .and_then(|r| r.turn_to)
        .or(state.turn_to)
        .filter(|&to| state.turn_from.is_none_or(|from| to >= from));
    review.agent_message = req
        .and_then(|r| r.agent_message.clone())
        .or_else(|| transcript.and_then(|t| state.agent().last_reply(t, turn_to)));
    review.turn =
        transcript.and_then(|t| state.agent().turn(t, review_root, state.turn_from, turn_to));
}

fn deliver_session_submit(id: &str, submitted: &Submitted, ui_cfg: &UiConfig) -> Option<String> {
    if read_request(id).is_some() {
        let resp = InboxResponse {
            submitted: true,
            message: submitted.message.clone(),
            asked: submitted.asked.clone(),
        };
        if let (Some(resp_p), Ok(bytes)) = (response_path(id), serde_json::to_vec(&resp)) {
            let _ = store::write_atomic(&resp_p, &bytes);
        }
        if let Some(req_p) = request_path(id) {
            let _ = std::fs::remove_file(req_p);
        }
        return None;
    }

    let continues = submitted.message.is_some();
    let asked = if continues {
        submitted.asked.clone()
    } else {
        Vec::new()
    };
    hook_session::finish_stop(id, continues, Some(asked), None);
    let state: Option<SessionState> = hook_session::load(id);
    if let (Some(msg), Some(st)) = (&submitted.message, state) {
        Some(hook_session::deliver(&st, msg, &ui_cfg.terminal))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_age_buckets_seconds_minutes_hours_days() {
        assert_eq!(format_age(100, 120), "now");
        assert_eq!(format_age(100, 340), "4m");
        assert_eq!(format_age(100, 7400), "2h");
        assert_eq!(format_age(100, 260_000), "3d");
    }

    #[test]
    fn format_table_lists_waiting_and_counts() {
        let items = vec![InboxItem {
            id: "sess-12345678".into(),
            short_id: "sess-123".into(),
            repo_name: "verdict".into(),
            repo_root: PathBuf::from("/tmp/verdict"),
            repos: vec![PathBuf::from("/tmp/verdict")],
            agent: "claude".into(),
            summary: "Fix token bucket".into(),
            files: 2,
            pending_hunks: 5,
            high_flags: 1,
            waiting_hook: true,
            updated_at: now_secs(),
        }];
        let t = Inbox::format_table(&items);
        assert!(t.contains("verdict"), "{t}");
        assert!(t.contains("claude"), "{t}");
        assert!(t.contains("Fix token bucket"), "{t}");
        assert!(t.contains('●'), "{t}");
    }

    #[test]
    fn active_item_tracks_currently_selected_session() {
        let mut inbox = Inbox {
            lease: None,
            items: vec![InboxItem {
                id: "sess-a".into(),
                short_id: "sess-a".into(),
                repo_name: "verdict".into(),
                repo_root: PathBuf::from("/tmp/verdict"),
                repos: vec![PathBuf::from("/tmp/verdict")],
                agent: "claude".into(),
                summary: "Work".into(),
                files: 1,
                pending_hunks: 2,
                high_flags: 0,
                waiting_hook: false,
                updated_at: 100,
            }],
            active_id: Some("sess-a".into()),
            cache: HashMap::new(),
            last_poll: Instant::now(),
        };
        assert_eq!(inbox.active_item().map(|i| i.pending_hunks), Some(2));
        inbox.items[0].pending_hunks = 10;
        assert_eq!(inbox.active_item().map(|i| i.pending_hunks), Some(10));
        inbox.active_id = None;
        assert!(inbox.active_item().is_none());
    }

    #[test]
    fn format_repo_names_handles_single_and_multi_repo() {
        let fb = Path::new("/tmp/fallback");
        assert_eq!(
            format_repo_names(&[PathBuf::from("/work/verdict")], fb),
            "verdict"
        );
        assert_eq!(
            format_repo_names(
                &[
                    PathBuf::from("/work/frontend"),
                    PathBuf::from("/work/backend")
                ],
                fb,
            ),
            "frontend, backend"
        );
        assert_eq!(
            format_repo_names(
                &[
                    PathBuf::from("/work/a"),
                    PathBuf::from("/work/b"),
                    PathBuf::from("/work/c"),
                ],
                fb,
            ),
            "a, b +1"
        );
    }

    #[test]
    fn launch_lock_is_exclusive_until_dropped() {
        let dir = crate::testutil::temp_dir("inbox-lock");
        let lock_path = dir.join("launch.lock");
        {
            let first = LaunchLock::try_acquire_at(lock_path.clone());
            assert!(first.is_some());
            assert!(LaunchLock::try_acquire_at(lock_path.clone()).is_none());
        }
        assert!(LaunchLock::try_acquire_at(lock_path).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
