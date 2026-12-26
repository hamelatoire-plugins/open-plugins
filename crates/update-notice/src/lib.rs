//! The update notice, the same in every plugin that has one (ADR 0017): an opt-in, once-a-day check
//! for a newer release, and the menu that shows it and links to the release page. It never downloads
//! or installs anything. Open Bass Pedalboard's ADR 0051 has the reasons for the design.
//!
//! Off by default. When the user turns it on, the editor starts one background thread that reads the
//! release's `latest.json` (or the REST API, if the file is missing) with a timeout, and stores the
//! answer in a shared slot the UI reads without waiting. Failures are silent. Nothing here runs on
//! the audio thread, and `process` never touches it.
//!
//! A plugin passes its [`Product`] to [`Updates::new`], calls [`Updates::start`] when its window opens
//! and draws [`Updates::menu`] in it.

use egui::{Color32, RichText};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How wide the menu's button is, in points, for editors that place it by hand. It just holds
/// "New version", so the button doesn't grow when a release is out.
pub const MENU_WIDTH: f32 = 106.0;
/// How wide the open menu is, in points. The note on what is sent wraps to it.
const OPEN_WIDTH: f32 = 260.0;
/// The button's text when a newer release is out.
const NEW_VERSION: Color32 = Color32::from_rgb(230, 200, 80);
const NOTE: &str = "Off by default. When on, at most once a day, it asks GitHub for the latest release. Sent: your IP address and this plugin's version. Nothing is downloaded or installed.";

const TIMEOUT: Duration = Duration::from_secs(5);
/// Larger than any `latest.json` or release-API answer we need, so a huge response stops early.
const MAX_BYTES: u64 = 64 * 1024;
const DAY: u64 = 24 * 60 * 60;

/// What differs between plugins.
#[derive(Clone, Copy, Debug)]
pub struct Product {
    /// The plugin's repository, its release home (ADR 0007), such as `open-gate`. It is also the
    /// folder `update.json` is in, so it never changes: a new one would forget the user's choice.
    pub repo: &'static str,
    /// The name the check sends as its User-Agent, such as `OpenGate`.
    pub name: &'static str,
    /// The plugin's own `env!("CARGO_PKG_VERSION")`, which CI stamps from the release tag.
    pub version: &'static str,
}

impl Product {
    /// Every release URL must start with this, so a bad file never opens another site.
    fn repo_prefix(&self) -> String {
        format!("https://github.com/hamelatoire-plugins/{}/", self.repo)
    }

    fn latest_asset(&self) -> String {
        format!("{}releases/latest/download/latest.json", self.repo_prefix())
    }

    fn latest_api(&self) -> String {
        format!("https://api.github.com/repos/hamelatoire-plugins/{}/releases/latest", self.repo)
    }

    /// The only User-Agent the check sends: the plugin's name and version.
    fn user_agent(&self) -> String {
        format!("{}/{}", self.name, self.version)
    }

    /// Where `update.json` lives: the per-user data folder, under the plugin's name.
    fn state_path(&self) -> Option<PathBuf> {
        dirs::data_dir().map(|dir| dir.join(self.repo).join("update.json"))
    }
}

/// A version as the tags are written: `v<major>.<minor>.<patch>`.
type Version = (u64, u64, u64);

/// A release newer than the running build, as the check found it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Notice {
    version: Version,
    tag: String,
    url: String,
}

/// What the plugin keeps between sessions, in `update.json` . Global, not per session,
/// so every instance shares one daily check and one skipped version. Missing or unreadable means
/// the defaults: off, never checked, nothing skipped.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct State {
    enabled: bool,
    /// Unix seconds of the last attempt. A failed attempt counts, so an offline machine doesn't retry on every open.
    last_attempt: Option<u64>,
    /// The tag the user chose to skip.
    skipped: Option<String>,
    /// The newest release the last successful check found, kept so the notice survives the daily throttle.
    found: Option<Notice>,
}

/// A version as the tags are written. A leading `v` is accepted; anything else (a pre-release
/// suffix, a fourth part, an empty part) is `None`, so a malformed tag never makes a notice.
fn parse_version(text: &str) -> Option<Version> {
    let text = text.strip_prefix('v').unwrap_or(text);
    let mut parts = text.split('.');
    let major = parse_part(parts.next()?)?;
    let minor = parse_part(parts.next()?)?;
    let patch = parse_part(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn parse_part(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

/// Builds a notice from a tag and URL, refusing a tag that isn't a version or a URL outside this repository.
fn notice_from(tag: &str, url: &str, repo_prefix: &str) -> Option<Notice> {
    let version = parse_version(tag)?;
    if !url.starts_with(repo_prefix) {
        return None;
    }
    Some(Notice { version, tag: tag.to_string(), url: url.to_string() })
}

/// Reads the `latest.json` each release carries. Malformed input is `None`.
fn parse_latest(json: &str, repo_prefix: &str) -> Option<Notice> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    notice_from(value.get("tag")?.as_str()?, value.get("url")?.as_str()?, repo_prefix)
}

/// Reads the REST API's answer for `releases/latest` (the fallback for releases without the file).
fn parse_release_api(json: &str, repo_prefix: &str) -> Option<Notice> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    notice_from(value.get("tag_name")?.as_str()?, value.get("html_url")?.as_str()?, repo_prefix)
}

/// Whether to show a notice: the release is newer than the running build and not skipped.
fn should_show(notice: &Notice, current: Version, skipped: Option<&str>) -> bool {
    notice.version > current && skipped != Some(notice.tag.as_str())
}

/// The daily throttle: a check runs when the last attempt was at least 24 hours ago, or never.
/// A clock that moved backwards doesn't count as due.
fn check_due(last_attempt: Option<u64>, now: u64) -> bool {
    match last_attempt {
        None => true,
        Some(last) => now.saturating_sub(last) >= DAY,
    }
}

/// Serialises every read and write of the state file, so a check and a menu click can't clobber each other.
static STATE_FILE: Mutex<()> = Mutex::new(());

fn load(path: &Path) -> State {
    let _guard = STATE_FILE.lock().unwrap_or_else(|e| e.into_inner());
    read_state(path)
}

fn read_state(path: &Path) -> State {
    fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Loads, changes and saves the state in one locked step. Write errors are ignored: the notice
/// is a convenience, and a folder that can't be written just means the choice isn't remembered.
fn update<T>(path: &Path, change: impl FnOnce(&mut State) -> T) -> T {
    let _guard = STATE_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut state = read_state(path);
    let out = change(&mut state);
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(&state) {
        let _ = fs::write(path, text);
    }
    out
}

/// One check, with the network passed in so tests never make a request. Returns the release to
/// show, or `None`. Off means no fetch at all. Within a day of the last attempt it returns the
/// cached answer without fetching. Otherwise it records the attempt first, then fetches, and
/// keeps the previous answer if the fetch fails.
fn run_check(path: &Path, now: u64, fetch: impl FnOnce() -> Option<Notice>) -> Option<Notice> {
    enum Step {
        Off,
        Cached(Option<Notice>),
        Fetch,
    }
    let step = update(path, |s| {
        if !s.enabled {
            return Step::Off;
        }
        if !check_due(s.last_attempt, now) {
            return Step::Cached(s.found.clone());
        }
        s.last_attempt = Some(now);
        Step::Fetch
    });
    match step {
        Step::Off => None,
        Step::Cached(found) => found,
        Step::Fetch => {
            let fetched = fetch();
            update(path, |s| {
                if let Some(found) = fetched {
                    s.found = Some(found);
                }
                s.found.clone()
            })
        }
    }
}

/// The real fetch: `latest.json` from the release, then the REST API if that file is missing.
/// Every error is `None`. Only called from the background thread.
fn fetch_notice(product: &Product) -> Option<Notice> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).user_agent(product.user_agent()).build().into();
    let prefix = product.repo_prefix();
    match get_text(&agent, &product.latest_asset()) {
        Ok(text) => parse_latest(&text, &prefix),
        Err(ureq::Error::StatusCode(404)) => get_text(&agent, &product.latest_api()).ok().and_then(|t| parse_release_api(&t, &prefix)),
        Err(_) => None,
    }
}

fn get_text(agent: &ureq::Agent, url: &str) -> Result<String, ureq::Error> {
    let mut response = agent.get(url).call()?;
    response.body_mut().with_config().limit(MAX_BYTES).read_to_string()
}

/// Opens the release page in the user's browser. Only ever called with a URL that passed [`Product::repo_prefix`].
fn open_release_page(url: &str) {
    let mut command = if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler").arg(url);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    let _ = command.spawn();
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The editor's view of the update check: the saved choices, the last answer and the thread
/// that fetches it. Lives in the editor only; `process` never sees it.
pub struct Updates {
    product: Product,
    path: Option<PathBuf>,
    /// A copy of the saved state for the menu. The check thread also writes the file.
    state: State,
    /// The last answer, written by the check thread and read by the UI without waiting.
    found: Arc<Mutex<Option<Notice>>>,
    /// Dismissed for this window only.
    dismissed: bool,
}

impl Updates {
    /// Reads the saved choices. Makes no request.
    pub fn new(product: Product) -> Self {
        Self::with_path(product, product.state_path())
    }

    fn with_path(product: Product, path: Option<PathBuf>) -> Self {
        let state = path.as_deref().map(load).unwrap_or_default();
        let found = Arc::new(Mutex::new(state.found.clone()));
        Self { product, path, state, found, dismissed: false }
    }

    /// Called when the window opens. If the user has turned the check on, starts one background
    /// check (which does nothing on the network within a day of the last attempt).
    pub fn start(&mut self) {
        if self.state.enabled {
            self.spawn_check();
        }
    }

    fn spawn_check(&self) {
        let (product, slot) = (self.product, self.found.clone());
        let Some(path) = self.path.clone() else {
            return;
        };
        std::thread::spawn(move || {
            let result = run_check(&path, now_secs(), || fetch_notice(&product));
            if let Ok(mut found) = slot.lock() {
                *found = result;
            }
        });
    }

    fn set_enabled(&mut self, on: bool) {
        let Some(path) = self.path.clone() else {
            return;
        };
        self.state = update(&path, |s| {
            s.enabled = on;
            s.clone()
        });
        if on {
            self.spawn_check();
        }
    }

    fn skip(&mut self, tag: &str) {
        let Some(path) = self.path.clone() else {
            return;
        };
        self.state = update(&path, |s| {
            s.skipped = Some(tag.to_string());
            s.clone()
        });
    }

    /// The notice to show now, if any: the check is on, the user hasn't dismissed it or skipped that release,
    /// and the release is newer than this build. Never waits for the check thread.
    fn visible(&self) -> Option<Notice> {
        if !self.state.enabled || self.dismissed {
            return None;
        }
        let found = self.found.try_lock().ok()?.clone()?;
        let current = parse_version(self.product.version)?;
        should_show(&found, current, self.state.skipped.as_deref()).then_some(found)
    }

    /// Draws the menu: the notice when a newer release is out, and the opt-in setting, with exactly
    /// what is sent. The words, colour and sizes are the same in every plugin, so a plugin chooses
    /// only where it goes: after the preset menu, where there is one and room for it.
    pub fn menu(&mut self, ui: &mut egui::Ui) {
        let notice = self.visible();
        // A new release changes the button's words, not just its colour.
        let (words, text) = match &notice {
            Some(_) => ("New version", RichText::new("New version").color(NEW_VERSION).strong()),
            None => ("Updates", RichText::new("Updates")),
        };
        let menu = egui::ComboBox::from_id_salt("update-menu").width(MENU_WIDTH).selected_text(text);
        let response = menu.show_ui(ui, |ui| self.contents(ui, notice.as_ref())).response;
        // The combo box has no label of its own, so a screen reader would hear only its value.
        response.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Update menu");
            info.current_text_value = Some(words.to_owned());
            info
        });
    }

    /// What the open menu holds.
    fn contents(&mut self, ui: &mut egui::Ui, notice: Option<&Notice>) {
        ui.set_width(OPEN_WIDTH);
        if let Some(n) = notice {
            ui.label(format!("{} is out.", n.tag));
            if ui.button("Open release page").clicked() {
                open_release_page(&n.url);
            }
            if ui.button("Skip this version").clicked() {
                self.skip(&n.tag);
            }
            if ui.button("Dismiss").clicked() {
                self.dismissed = true;
            }
            ui.separator();
        }
        let mut on = self.state.enabled;
        if ui.checkbox(&mut on, "Check for updates").changed() {
            self.set_enabled(on);
        }
        // Wrapped by name: a combo box's menu doesn't wrap its text otherwise.
        ui.add(egui::Label::new(RichText::new(NOTE).small()).wrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREFIX: &str = "https://github.com/hamelatoire-plugins/open-bass-pedalboard/";
    const PRODUCT: Product = Product { repo: "open-bass-pedalboard", name: "OpenBassPedalboard", version: "0.6.0" };

    fn latest(tag: &str, url: &str) -> String {
        format!(r#"{{"version":"{}","tag":"{tag}","url":"{url}","published":"2026-12-01T10:00:00Z"}}"#, tag.trim_start_matches('v'))
    }

    fn notice(tag: &str) -> Notice {
        parse_latest(&latest(tag, &format!("{PREFIX}releases/tag/{tag}")), PREFIX).expect("valid")
    }

    /// A scratch file in the temp folder, unique to the test, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("update-notice-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir.join("update.json"))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            if let Some(dir) = self.0.parent() {
                let _ = fs::remove_dir_all(dir);
            }
        }
    }

    #[test]
    fn parses_tags_with_and_without_the_v() {
        assert_eq!(parse_version("v0.6.0"), Some((0, 6, 0)));
        assert_eq!(parse_version("1.2.3"), Some((1, 2, 3)));
    }

    #[test]
    fn rejects_what_is_not_a_plain_three_part_version() {
        for bad in ["", "v", "v1.2", "v1.2.3.4", "v1.2.3-rc1", "v1.x.3", "v.1.2", "v1..2", "v-1.2.3", "latest"] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
    }

    #[test]
    fn compares_numbers_not_text() {
        // As text, "0.10.0" sorts before "0.9.0"; as versions it is newer.
        assert!(parse_version("v0.10.0") > parse_version("v0.9.0"));
        assert!(parse_version("v0.6.1") > parse_version("v0.6.0"));
        assert!(parse_version("v1.0.0") > parse_version("v0.99.99"));
        assert!(!(parse_version("v0.6.0") > parse_version("v0.6.0")));
    }

    #[test]
    fn parses_a_latest_json_for_this_plugin() {
        let json = latest("v0.6.0", "https://github.com/hamelatoire-plugins/open-bass-pedalboard/releases/tag/v0.6.0");
        let notice = parse_latest(&json, PREFIX).expect("valid file");
        assert_eq!(notice.version, (0, 6, 0));
        assert_eq!(notice.tag, "v0.6.0");
    }

    #[test]
    fn parses_the_rest_api_answer_for_this_plugin() {
        let json = r#"{"tag_name":"v0.6.1","html_url":"https://github.com/hamelatoire-plugins/open-bass-pedalboard/releases/tag/v0.6.1","draft":false}"#;
        let notice = parse_release_api(json, PREFIX).expect("valid answer");
        assert_eq!(notice.version, (0, 6, 1));
        assert_eq!(parse_release_api(r#"{"tag_name":"v0.6.1"}"#, PREFIX), None, "no page URL");
    }

    #[test]
    fn refuses_a_url_outside_this_repository() {
        let json = latest("v0.6.0", "https://example.com/evil");
        assert_eq!(parse_latest(&json, PREFIX), None);
        let other_repo = latest("v0.6.0", "https://github.com/hamelatoire-plugins/open-lofi/releases/tag/v0.6.0");
        assert_eq!(parse_latest(&other_repo, PREFIX), None);
    }

    #[test]
    fn malformed_files_fail_silently() {
        assert_eq!(parse_latest("", PREFIX), None);
        assert_eq!(parse_latest("not json", PREFIX), None);
        assert_eq!(parse_latest(r#"{"tag":"v0.6.0"}"#, PREFIX), None);
        assert_eq!(parse_latest(&latest("latest", &format!("{PREFIX}releases/tag/latest")), PREFIX), None);
    }

    #[test]
    fn shows_only_a_newer_unskipped_release() {
        let n = notice("v0.6.1");
        assert!(should_show(&n, (0, 6, 0), None));
        assert!(!should_show(&n, (0, 6, 1), None), "same version");
        assert!(!should_show(&n, (0, 7, 0), None), "running newer");
        assert!(!should_show(&n, (0, 6, 0), Some("v0.6.1")), "skipped");
        assert!(should_show(&n, (0, 6, 0), Some("v0.6.0")), "skipping an older one");
    }

    #[test]
    fn checks_at_most_once_a_day() {
        assert!(check_due(None, 1_000));
        assert!(!check_due(Some(1_000), 1_000 + DAY - 1));
        assert!(check_due(Some(1_000), 1_000 + DAY));
        // A clock that moved backwards doesn't underflow into a check every time.
        assert!(!check_due(Some(2_000), 1_000));
    }

    #[test]
    fn user_agent_carries_no_identifiers() {
        assert_eq!(PRODUCT.user_agent(), "OpenBassPedalboard/0.6.0");
    }

    #[test]
    fn the_default_is_off_and_nothing_is_fetched() {
        let scratch = Scratch::new("default-off");
        assert!(!load(&scratch.0).enabled);
        let result = run_check(&scratch.0, 1_000, || panic!("off must not fetch"));
        assert_eq!(result, None);
    }

    #[test]
    fn a_check_runs_once_a_day_and_keeps_the_answer() {
        let scratch = Scratch::new("throttle");
        update(&scratch.0, |s| s.enabled = true);
        let mut calls = 0;
        let first = run_check(&scratch.0, 1_000, || {
            calls += 1;
            Some(notice("v0.6.1"))
        });
        assert_eq!(first.map(|n| n.tag), Some("v0.6.1".to_string()));
        // Within a day: the cached answer, no fetch.
        let again = run_check(&scratch.0, 1_000 + 60, || panic!("throttled"));
        assert_eq!(again.map(|n| n.tag), Some("v0.6.1".to_string()));
        // After a day: fetches again. A failed fetch keeps the previous answer.
        let later = run_check(&scratch.0, 1_000 + DAY, || None);
        assert_eq!(later.map(|n| n.tag), Some("v0.6.1".to_string()));
        assert_eq!(calls, 1);
    }

    #[test]
    fn an_offline_attempt_counts_against_the_day() {
        let scratch = Scratch::new("offline");
        update(&scratch.0, |s| s.enabled = true);
        assert_eq!(run_check(&scratch.0, 5_000, || None), None);
        assert_eq!(load(&scratch.0).last_attempt, Some(5_000));
        run_check(&scratch.0, 5_000 + 60, || panic!("failed attempt must throttle"));
    }

    #[test]
    fn the_state_survives_a_round_trip_and_missing_files_are_defaults() {
        let scratch = Scratch::new("round-trip");
        assert_eq!(load(&scratch.0), State::default());
        update(&scratch.0, |s| {
            s.enabled = true;
            s.skipped = Some("v0.6.1".into());
            s.found = Some(notice("v0.6.2"));
        });
        let state = load(&scratch.0);
        assert!(state.enabled);
        assert_eq!(state.skipped.as_deref(), Some("v0.6.1"));
        assert_eq!(state.found.map(|n| n.version), Some((0, 6, 2)));
    }

    #[test]
    fn the_state_file_holds_only_the_choices_and_the_answer() {
        let scratch = Scratch::new("contents");
        update(&scratch.0, |s| s.enabled = true);
        let text = fs::read_to_string(&scratch.0).expect("written");
        for key in ["enabled", "last_attempt", "skipped", "found"] {
            assert!(text.contains(key), "{key}");
        }
        let value: serde_json::Value = serde_json::from_str(&text).expect("json");
        let keys: Vec<&str> = value.as_object().expect("object").keys().map(String::as_str).collect();
        assert_eq!(keys.len(), 4, "no identifiers beyond the four fields: {keys:?}");
    }

    /// Installed copies read these addresses and this file, so they never change here (ADR 0007).
    #[test]
    fn the_addresses_and_the_saved_file_are_the_plugins_own() {
        assert_eq!(PRODUCT.repo_prefix(), PREFIX);
        assert_eq!(
            PRODUCT.latest_asset(),
            "https://github.com/hamelatoire-plugins/open-bass-pedalboard/releases/latest/download/latest.json"
        );
        assert_eq!(PRODUCT.latest_api(), "https://api.github.com/repos/hamelatoire-plugins/open-bass-pedalboard/releases/latest");
        if let Some(path) = PRODUCT.state_path() {
            assert!(path.ends_with("open-bass-pedalboard/update.json"), "{path:?}");
        }
    }

    /// Every piece of text drawn, in order, and the width it was laid out to.
    fn drawn(add: impl FnMut(&mut egui::Ui)) -> Vec<(String, f32)> {
        fn collect(shape: &egui::Shape, out: &mut Vec<(String, f32)>) {
            match shape {
                egui::Shape::Text(t) => out.push((t.galley.text().to_owned(), t.galley.size().x)),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        let mut output = egui::Context::default().run_ui(egui::RawInput::default(), add);
        output.textures_delta.clear();
        let mut out = Vec::new();
        output.shapes.iter().for_each(|s| collect(&s.shape, &mut out));
        out
    }

    fn words(drawn: Vec<(String, f32)>) -> Vec<String> {
        drawn.into_iter().map(|(text, _)| text).collect()
    }

    /// The editor's side with the check on and `v0.6.1` found, without a thread.
    fn with_a_newer_release(scratch: &Scratch) -> Updates {
        update(&scratch.0, |s| {
            s.enabled = true;
            s.found = Some(notice("v0.6.1"));
        });
        Updates::with_path(PRODUCT, Some(scratch.0.clone()))
    }

    #[test]
    fn the_button_says_updates_until_a_newer_release_is_out() {
        let scratch = Scratch::new("button");
        let mut idle = Updates::with_path(PRODUCT, Some(scratch.0.clone()));
        assert_eq!(words(drawn(|ui| idle.menu(ui))), ["Updates"]);
        let mut lit = with_a_newer_release(&scratch);
        assert_eq!(words(drawn(|ui| lit.menu(ui))), ["New version"]);
    }

    #[test]
    fn the_button_is_the_same_width_with_and_without_a_newer_release() {
        let scratch = Scratch::new("width");
        for mut updates in [Updates::with_path(PRODUCT, None), with_a_newer_release(&scratch)] {
            let mut width = 0.0;
            drawn(|ui| {
                ui.horizontal(|ui| {
                    updates.menu(ui);
                    width = ui.min_rect().width();
                });
            });
            assert_eq!(width, MENU_WIDTH);
        }
    }

    #[test]
    fn the_open_menu_offers_the_release_and_says_what_is_sent() {
        let scratch = Scratch::new("contents-of-menu");
        let mut updates = with_a_newer_release(&scratch);
        let shown = updates.visible();
        let text = drawn(|ui| updates.contents(ui, shown.as_ref()));
        assert!(text.iter().all(|(_, width)| *width <= OPEN_WIDTH), "the note wraps: {text:?}");
        let expected = ["v0.6.1 is out.", "Open release page", "Skip this version", "Dismiss", "Check for updates", NOTE];
        assert_eq!(words(text), expected);
        assert_eq!(words(drawn(|ui| updates.contents(ui, None))), ["Check for updates", NOTE]);
    }

    #[test]
    fn skipping_is_remembered_and_dismissing_lasts_one_window() {
        let scratch = Scratch::new("skip-dismiss");
        let mut updates = with_a_newer_release(&scratch);
        updates.dismissed = true;
        assert_eq!(updates.visible(), None);
        let mut reopened = Updates::with_path(PRODUCT, Some(scratch.0.clone()));
        assert!(reopened.visible().is_some());
        reopened.skip("v0.6.1");
        assert_eq!(reopened.visible(), None);
        assert_eq!(Updates::with_path(PRODUCT, Some(scratch.0.clone())).visible(), None);
    }

    #[test]
    fn turning_the_check_off_hides_the_notice() {
        let scratch = Scratch::new("off");
        let mut updates = with_a_newer_release(&scratch);
        updates.set_enabled(false);
        assert_eq!(updates.visible(), None);
        assert!(!load(&scratch.0).enabled);
    }
}
