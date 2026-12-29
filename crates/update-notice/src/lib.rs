//! The update notice, the same in every plugin that has one (ADR 0017): an opt-in, once-a-day check
//! for a newer release, and the menu that shows it and links to the release page. It never downloads
//! or installs anything. Open Bass Pedalboard's ADR 0051 has the reasons for the design.
//!
//! Off by default. When the user turns it on, the editor starts one background thread that reads the
//! plugin's `latest.json`, which says which release is its newest (ADR 0020), with a timeout, and
//! stores the answer in a shared slot the UI reads without waiting. Failures are silent. Nothing here
//! runs on the audio thread, and `process` never touches it.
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
/// Larger than any `latest.json`, which is about 4 KB, so a huge response stops early.
const MAX_BYTES: u64 = 64 * 1024;
const DAY: u64 = 24 * 60 * 60;

/// What differs between plugins.
#[derive(Clone, Copy, Debug)]
pub struct Product {
    /// The plugin's directory in `plugins/`, and its release home's name (ADR 0007), such as
    /// `open-gate`. It is also the folder `update.json` is in, so it never changes: a new one would
    /// forget the user's choice.
    pub repo: &'static str,
    /// The name the check sends as its User-Agent, such as `OpenGate`.
    pub name: &'static str,
    /// The plugin's own `env!("CARGO_PKG_VERSION")`, which CI stamps from the release tag.
    pub version: &'static str,
}

impl Product {
    /// The file that says which release is the newest. Every installed copy reads this address, so
    /// it never changes (ADR 0020).
    fn latest_file(&self) -> String {
        format!("https://hamelatoire-plugins.github.io/open-plugins/{}/latest.json", self.repo)
    }

    /// The only pages a notice may open: this version's release in the plugins' shared repository,
    /// or in the plugin's release home. Compared whole, because a browser follows a `/../` in an
    /// address that only starts right to another project's page.
    fn is_release_page(&self, url: &str, version: Version) -> bool {
        let (repo, tag) = (self.repo, tag_of(version));
        url == format!("https://github.com/hamelatoire-plugins/open-plugins/releases/tag/{repo}/{tag}")
            || url == format!("https://github.com/hamelatoire-plugins/{repo}/releases/tag/{tag}")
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

/// A version as it is shown and as "Skip this version" saves it, the same wherever it was released.
fn tag_of((major, minor, patch): Version) -> String {
    format!("v{major}.{minor}.{patch}")
}

/// The newest release, as the check found it. Older installed copies read this from `update.json`
/// too, and a missing field would turn their check off, so the fields stay as they are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Notice {
    version: Version,
    /// Always [`tag_of`] the version.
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

/// Reads `latest.json`. Malformed input, a version that isn't one, or a page that isn't that
/// version's release is `None`. The file's own `tag` isn't used: it depends on where the release is.
fn parse_latest(json: &str, product: &Product) -> Option<Notice> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let version = parse_version(value.get("version")?.as_str()?)?;
    let url = value.get("url")?.as_str()?;
    product.is_release_page(url, version).then(|| Notice { version, tag: tag_of(version), url: url.to_string() })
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

/// One GET of `latest.json` at `address`. Every error is `None`. Only called from the background thread.
fn fetch_notice(product: &Product, agent: &ureq::Agent, address: &str) -> Option<Notice> {
    let mut response = agent.get(address).call().ok()?;
    let text = response.body_mut().with_config().limit(MAX_BYTES).read_to_string().ok()?;
    parse_latest(&text, product)
}

/// What makes the request. `timeout` covers all of it, from the name lookup to the last byte. With
/// `https_only`, which only the tests turn off, a redirect to plain HTTP fails too.
fn agent(product: &Product, timeout: Duration, https_only: bool) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).https_only(https_only).user_agent(product.user_agent()).build().into()
}

/// Opens the release page in the user's browser. Only ever called with a URL that passed [`Product::is_release_page`].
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
            let result = run_check(&path, now_secs(), || fetch_notice(&product, &agent(&product, TIMEOUT, true), &product.latest_file()));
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
    /// and the release is newer than this build. Its page is checked again here, because the notice can
    /// come from `update.json`, which older copies write too. Never waits for the check thread.
    fn visible(&self) -> Option<Notice> {
        if !self.state.enabled || self.dismissed {
            return None;
        }
        let found = self.found.try_lock().ok()?.clone()?;
        let current = parse_version(self.product.version)?;
        let genuine = self.product.is_release_page(&found.url, found.version) && found.tag == tag_of(found.version);
        (genuine && should_show(&found, current, self.state.skipped.as_deref())).then_some(found)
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
    use std::io::{Read, Write};

    const PRODUCT: Product = Product { repo: "open-bass-pedalboard", name: "OpenBassPedalboard", version: "0.6.0" };
    const HOME: &str = "https://github.com/hamelatoire-plugins/open-bass-pedalboard/releases/tag/v";
    const HERE: &str = "https://github.com/hamelatoire-plugins/open-plugins/releases/tag/open-bass-pedalboard/v";

    /// A `latest.json` as `scripts/update_files.py` writes it, with one file.
    fn latest(version: &str, url: &str) -> String {
        format!(
            r#"{{"version": "{version}", "tag": "open-bass-pedalboard/v{version}", "url": "{url}", "published": "2027-01-20T10:00:00Z",
                "files": [{{"name": "a.zip", "url": "https://github.com/a.zip", "size": 5, "sha256": "abc"}}]}}"#
        )
    }

    fn notice(tag: &str) -> Notice {
        let version = tag.trim_start_matches('v');
        parse_latest(&latest(version, &format!("{HERE}{version}")), &PRODUCT).expect("valid")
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
    fn a_release_in_the_shared_repository_or_the_release_home_is_accepted() {
        for page in [HERE, HOME] {
            let url = format!("{page}0.6.1");
            let expected = Notice { version: (0, 6, 1), tag: "v0.6.1".into(), url: url.clone() };
            assert_eq!(parse_latest(&latest("0.6.1", &url), &PRODUCT), Some(expected));
        }
    }

    #[test]
    fn any_other_address_is_refused() {
        let version = "0.6.1";
        for url in [
            "https://example.com/evil".to_string(),
            // Starts right, but a browser opens another project's page.
            format!("{HERE}{version}/../../../../../../atom/atom"),
            "https://github.com/hamelatoire-plugins/open-bass-pedalboard/../../atom/atom".to_string(),
            // Another plugin, another version, the list of releases.
            format!("https://github.com/hamelatoire-plugins/open-plugins/releases/tag/open-lofi/v{version}"),
            format!("https://github.com/hamelatoire-plugins/open-lofi/releases/tag/v{version}"),
            format!("{HERE}0.6.2"),
            format!("{HOME}0.6.2"),
            "https://github.com/hamelatoire-plugins/open-plugins/releases".to_string(),
            // Nearly right.
            format!("{HERE}{version}?x=1"),
            format!("{HERE}{version}").replace("https", "http"),
            format!("https://github.com.example.com/hamelatoire-plugins/open-plugins/releases/tag/open-bass-pedalboard/v{version}"),
            String::new(),
        ] {
            assert_eq!(parse_latest(&latest(version, &url), &PRODUCT), None, "{url}");
        }
    }

    #[test]
    fn malformed_files_fail_silently() {
        let page = format!("{HERE}0.6.1");
        let no_url = r#"{"version": "0.6.1"}"#.to_string();
        let no_version = format!(r#"{{"url": "{page}"}}"#);
        let number = format!(r#"{{"version": 6, "url": "{page}"}}"#);
        let cut_off = latest("0.6.1", &page)[..60].to_string();
        for bad in ["".into(), "not json".into(), "[]".into(), "null".into(), no_url, no_version, number, cut_off, latest("newest", &page)]
        {
            assert_eq!(parse_latest(&bad, &PRODUCT), None, "{bad}");
        }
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

    /// Installed copies read this address and this file, so they never change (ADR 0020).
    #[test]
    fn the_address_and_the_saved_file_are_the_plugins_own() {
        assert_eq!(PRODUCT.latest_file(), "https://hamelatoire-plugins.github.io/open-plugins/open-bass-pedalboard/latest.json");
        if let Some(path) = PRODUCT.state_path() {
            assert!(path.ends_with("open-bass-pedalboard/update.json"), "{path:?}");
        }
    }

    /// Copies with the old check share `update.json` with this one, both ways. The fields are theirs.
    #[test]
    fn an_older_copy_and_this_one_read_each_others_file() {
        let scratch = Scratch::new("older-copy");
        fs::create_dir_all(scratch.0.parent().unwrap()).unwrap();
        let old = format!(
            r#"{{"enabled": true, "last_attempt": 5, "skipped": "v0.6.1", "found": {{"version": [0, 6, 1], "tag": "v0.6.1", "url": "{HOME}0.6.1"}}}}"#
        );
        fs::write(&scratch.0, old).unwrap();
        let mut updates = Updates::with_path(PRODUCT, Some(scratch.0.clone()));
        assert!(updates.state.enabled, "the choice is kept");
        assert_eq!(updates.visible(), None, "and so is the skipped version");
        updates.state.skipped = None;
        assert_eq!(updates.visible().map(|n| n.tag), Some("v0.6.1".to_string()));

        update(&scratch.0, |s| s.found = Some(notice("v0.7.0")));
        let value: serde_json::Value = serde_json::from_str(&fs::read_to_string(&scratch.0).unwrap()).unwrap();
        assert_eq!(value["found"], serde_json::json!({"version": [0, 7, 0], "tag": "v0.7.0", "url": format!("{HERE}0.7.0")}));
    }

    #[test]
    fn a_saved_notice_with_another_address_is_not_shown() {
        let scratch = Scratch::new("saved-address");
        for (tag, url) in
            [("v0.6.1", "https://github.com/hamelatoire-plugins/open-bass-pedalboard/../../atom/atom"), ("hello", &format!("{HERE}0.6.1"))]
        {
            update(&scratch.0, |s| {
                s.enabled = true;
                s.found = Some(Notice { version: (0, 6, 1), tag: tag.into(), url: url.into() });
            });
            assert_eq!(Updates::with_path(PRODUCT, Some(scratch.0.clone())).visible(), None, "{tag} {url}");
        }
    }

    /// Answers one request on this machine with `answer`, or never if it's empty. Gives its address
    /// and, once it's asked, the request.
    fn server(answer: String) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        let address = format!("http://{}/open-bass-pedalboard/latest.json", listener.local_addr().unwrap());
        let (asked, request) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("a request");
            let mut buffer = [0; 4096];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let _ = asked.send(String::from_utf8_lossy(&buffer[..read]).into_owned());
            if answer.is_empty() {
                std::thread::sleep(Duration::from_secs(5));
            }
            let _ = stream.write_all(answer.as_bytes());
        });
        (address, request)
    }

    fn response(status: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    /// The fetch as shipped, but for plain HTTP and a shorter timeout.
    fn fetch(address: &str) -> Option<Notice> {
        fetch_notice(&PRODUCT, &agent(&PRODUCT, Duration::from_millis(500), false), address)
    }

    #[test]
    fn the_check_reads_the_file_and_sends_only_the_plugins_name_and_version() {
        let (address, request) = server(response("200 OK", &latest("0.6.1", &format!("{HERE}0.6.1"))));
        assert_eq!(fetch(&address), Some(notice("v0.6.1")));
        let request = request.recv().expect("asked").to_lowercase();
        let headers: Vec<&str> = request.lines().skip(1).filter_map(|l| l.split_once(':')).map(|(name, _)| name).collect();
        assert!(request.contains("user-agent: openbasspedalboard/0.6.0\r\n"), "{request}");
        for name in headers {
            assert!(["host", "user-agent", "accept", "accept-encoding"].contains(&name), "sends {name}");
        }
    }

    #[test]
    fn a_missing_file_a_bad_file_and_a_failing_server_are_quiet() {
        let page = response("200 OK", "<!DOCTYPE html><title>Not a release</title>");
        let huge = response("200 OK", &format!("{}{}", " ".repeat(MAX_BYTES as usize), latest("0.6.1", &format!("{HERE}0.6.1"))));
        for answer in
            [response("404 Not Found", "<!DOCTYPE html>"), response("500 Internal Server Error", ""), page, huge, "nonsense".into()]
        {
            let (address, request) = server(answer.clone());
            assert_eq!(fetch(&address), None, "{}", &answer[..answer.len().min(40)]);
            assert!(request.recv().is_ok(), "the server was asked");
        }
    }

    #[test]
    fn no_network_and_a_server_that_never_answers_are_quiet() {
        let closed = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).unwrap();
        assert_eq!(fetch(&format!("http://{closed}/latest.json")), None);
        let (address, _request) = server(String::new());
        let start = std::time::Instant::now();
        assert_eq!(fetch(&address), None);
        // The timeout is 0.5 s and the server's silence 5 s. The room between is for a busy machine.
        assert!(start.elapsed() < Duration::from_secs(4), "{:?}", start.elapsed());
    }

    #[test]
    fn the_shipped_check_refuses_plain_http() {
        let (address, request) = server(response("200 OK", &latest("0.6.1", &format!("{HERE}0.6.1"))));
        assert_eq!(fetch_notice(&PRODUCT, &agent(&PRODUCT, Duration::from_millis(500), true), &address), None);
        assert!(request.try_recv().is_err(), "nothing was sent");
    }

    #[test]
    fn a_withdrawn_release_stops_being_offered_and_a_missing_file_keeps_the_last_answer() {
        let scratch = Scratch::new("withdrawn");
        update(&scratch.0, |s| s.enabled = true);
        let shown = |now: u64, answer: String| {
            let (address, _request) = server(answer);
            run_check(&scratch.0, now, || fetch(&address));
            Updates::with_path(PRODUCT, Some(scratch.0.clone())).visible().map(|n| n.tag)
        };
        let file = |version: &str| response("200 OK", &latest(version, &format!("{HERE}{version}")));
        assert_eq!(shown(DAY, file("0.7.0")).as_deref(), Some("v0.7.0"));
        assert_eq!(shown(2 * DAY, response("404 Not Found", "")).as_deref(), Some("v0.7.0"));
        assert_eq!(shown(3 * DAY, file("0.6.0")), None);
    }

    #[test]
    fn the_window_never_waits_for_the_check() {
        let scratch = Scratch::new("waiting");
        let mut updates = with_a_newer_release(&scratch);
        let found = updates.found.clone();
        // As if the check's thread were writing its answer.
        let _writing = found.lock().unwrap();
        assert_eq!(words(drawn(|ui| updates.menu(ui))), ["Updates"]);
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
