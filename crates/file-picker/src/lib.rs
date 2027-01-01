//! Choosing a file from an editor: a dialog that doesn't freeze the host, and stepping through the
//! files of a folder. Everything here runs on the GUI thread, never on the audio thread.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// What a dialog says, and the files it offers.
#[derive(Clone, Copy, Debug)]
pub struct Dialog {
    /// The dialog's title: `"Load an impulse response"`.
    pub title: &'static str,
    /// The name of the kind of file: `"WAV impulse responses"`.
    pub filter: &'static str,
    /// Without the dot. Both cases, for the systems whose dialogs tell them apart.
    pub extensions: &'static [&'static str],
}

/// What the chosen files are for, and the files.
type Picked<K> = (K, Vec<PathBuf>);

/// One dialog at a time, and the file or files it returned. `K` says what the file is for, in an editor that
/// loads more than one kind.
#[derive(Debug)]
pub struct FilePicker<K = ()> {
    open: Arc<AtomicBool>,
    picked: Arc<Mutex<Option<Picked<K>>>>,
}

impl<K> Default for FilePicker<K> {
    fn default() -> Self {
        Self { open: Arc::default(), picked: Arc::default() }
    }
}

impl<K: Send + 'static> FilePicker<K> {
    /// Whether a dialog is open, so its button can be disabled.
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }

    /// Opens the dialog in the folder of `current`, if that still exists, or does nothing while one
    /// is open. The dialog blocks, so on Windows and Linux it runs on its own thread and the host
    /// stays responsive. macOS only allows dialogs on the main thread, which is where the editor
    /// runs there.
    pub fn open(&self, kind: K, dialog: Dialog, current: &str) {
        self.show(kind, dialog, current, |window| window.pick_file().map(|path| vec![path]));
    }

    /// [`open`](Self::open) for choosing several files at once, which [`take_all`](Self::take_all)
    /// returns.
    pub fn open_many(&self, kind: K, dialog: Dialog, current: &str) {
        self.show(kind, dialog, current, rfd::FileDialog::pick_files);
    }

    fn show(&self, kind: K, dialog: Dialog, current: &str, ask: fn(rfd::FileDialog) -> Option<Vec<PathBuf>>) {
        if self.open.swap(true, Ordering::AcqRel) {
            return;
        }
        let folder = Path::new(current).parent().filter(|p| p.is_dir()).map(Path::to_owned);
        let (open, picked) = (self.open.clone(), self.picked.clone());
        let pick = move || {
            let mut window = rfd::FileDialog::new().set_title(dialog.title).add_filter(dialog.filter, dialog.extensions);
            if let Some(folder) = folder {
                window = window.set_directory(folder);
            }
            if let Some(paths) = ask(window) {
                if let Ok(mut picked) = picked.lock() {
                    *picked = Some((kind, paths));
                }
            }
            open.store(false, Ordering::Release);
        };
        if cfg!(target_os = "macos") {
            pick();
        } else {
            std::thread::spawn(pick);
        }
    }

    /// The file the dialog returned, once. For the editor to ask each frame.
    pub fn take(&self) -> Option<(K, PathBuf)> {
        let (kind, paths) = self.take_all()?;
        Some((kind, paths.into_iter().next()?))
    }

    /// Every file the dialog returned, once.
    pub fn take_all(&self) -> Option<Picked<K>> {
        self.picked.lock().ok()?.take()
    }
}

/// The file `direction` places after `current` among those in its folder with one of `extensions`,
/// by name in any case, wrapping around. The first one if `current` is gone, and none if the folder
/// is or has no such file.
pub fn neighbour(current: &Path, extensions: &[&str], direction: isize) -> Option<PathBuf> {
    let wanted = |p: &PathBuf| p.is_file() && p.extension().is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)));
    let mut files: Vec<PathBuf> =
        std::fs::read_dir(current.parent()?).ok()?.filter_map(|entry| Some(entry.ok()?.path())).filter(wanted).collect();
    files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    let next = match files.iter().position(|p| p == current) {
        Some(i) => (i as isize + direction).rem_euclid(files.len() as isize) as usize,
        None => 0,
    };
    files.into_iter().nth(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_through_a_folder_by_name_and_wraps_around() {
        let folder = std::env::temp_dir().join(format!("file-picker-test-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("folder.wav")).unwrap();
        for name in ["b.WAV", "A.wav", "c.wave", "notes.txt"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        let from = |name: &str, direction| {
            let found = neighbour(&folder.join(name), &["wav", "wave"], direction)?;
            Some(found.file_name()?.to_string_lossy().into_owned())
        };
        let (next, wrapped) = (from("A.wav", 1), from("c.wave", 1));
        let (previous, gone) = (from("A.wav", -1), from("deleted.wav", 1));
        let none = neighbour(&folder.join("A.wav"), &["flac"], 1);
        std::fs::remove_dir_all(&folder).unwrap();

        assert_eq!(next.as_deref(), Some("b.WAV"));
        assert_eq!(wrapped.as_deref(), Some("A.wav"));
        assert_eq!(previous.as_deref(), Some("c.wave"));
        assert_eq!(gone.as_deref(), Some("A.wav"));
        assert_eq!(none, None);
        assert_eq!(neighbour(&folder.join("A.wav"), &["wav"], 1), None, "the folder is gone");
    }
}
