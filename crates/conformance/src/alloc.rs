//! The allocation check. `assert_no_alloc` aborts the process on a violation, so it runs in a
//! child: this test binary again, filtered to the one test, with `CHILD` set.

use std::cell::RefCell;
use std::process::Command;

const CHILD: &str = "CONFORMANCE_CHECK_ALLOCATIONS";
/// Starts the lines the child prints for its parent.
const STARTED: &str = "conformance child started";
const CASE: &str = "conformance case: ";
const FRAME: &str = "conformance frame: ";

pub fn is_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

/// Runs `f`, and in the child aborts if it allocates or frees.
pub fn forbid<T>(f: impl FnOnce() -> T) -> T {
    if is_child() {
        nice_assert_no_alloc::assert_no_alloc(f)
    } else {
        f()
    }
}

thread_local! {
    /// The case this thread is playing, for the logger to name.
    static PLAYING: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Names the case this thread is about to play.
pub fn announce(case: &str) {
    PLAYING.with(|c| c.replace(case.to_owned()));
}

/// Prints the frames of nice-assert-no-alloc's backtrace that are in a plugin or a shared crate.
struct Frames;

impl log::Log for Frames {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        // Called on the thread that allocated, just before nice-assert-no-alloc aborts.
        PLAYING.with(|c| eprintln!("{CASE}{}", c.borrow()));
        let text = record.args().to_string();
        for line in text.lines().filter_map(|l| l.trim().strip_prefix("at ")) {
            let ours = line.contains("plugins/") || line.contains("plugins\\");
            if ours && !line.contains(".cargo") {
                eprintln!("{FRAME}{line}");
            }
        }
    }
    fn flush(&self) {}
}

/// Called first in the child: says that the right test ran, and sets up the logger.
pub fn start_child() {
    eprintln!("{STARTED}");
    if log::set_logger(&Frames).is_ok() {
        log::set_max_level(log::LevelFilter::Error);
    }
}

/// Runs the test called `test` in a child. The error says where it allocated.
pub fn run_child(test: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("can't find the test binary: {e}"))?;
    let output = Command::new(exe)
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .output()
        .map_err(|e| format!("can't run the test binary: {e}"))?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.success() {
        // A wrong name runs no test, which would pass without checking anything.
        assert!(stderr.contains(STARTED), "the child didn't run {test}, so nothing checked its allocations");
        return Ok(());
    }
    let case = stderr.lines().find_map(|l| l.strip_prefix(CASE)).unwrap_or("the child failed");
    let mut why: Vec<_> = stderr.lines().filter_map(|l| l.strip_prefix(FRAME)).take(4).collect();
    if why.is_empty() {
        why = stderr.lines().filter(|l| !l.starts_with(STARTED) && !l.is_empty()).take(4).collect();
    }
    Err(format!("{case}\n        {}", why.join("\n        ")))
}
