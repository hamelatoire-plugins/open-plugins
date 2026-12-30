//! The loop's memory, in two copies, so the last overdub can be undone (ADR 0002).
//!
//! The loop is divided into pages. The first time an overdub writes to a page, the page is copied, and the
//! overdub goes on in one copy while the other keeps the loop as it was. So starting an overdub copies no audio,
//! and no sample does more than copy a page or two. Nothing here allocates after [`Layers::new`].

use super::Frame;

/// Frames in a page. Small enough to copy within a sample, and large enough that the longest loop at
/// 192 kHz has only 11,250 pages to go through when an overdub starts.
pub const PAGE: usize = 1_024;

#[derive(Debug, Clone, Copy, Default)]
struct Page {
    /// Whether the newest audio is in the second copy.
    second: bool,
    /// Whether the last overdub wrote here, so the other copy is the loop without it.
    dubbed: bool,
}

pub struct Layers {
    copies: [Vec<Frame>; 2],
    pages: Vec<Page>,
}

impl Layers {
    /// Allocates both copies of a loop of up to `frames` frames.
    pub fn new(frames: usize) -> Self {
        // Not zero: the system only hands over zeroed memory page by page, when it's first
        // touched, and that would be in `process`. Nothing is read before it's recorded.
        let copy = || vec![[f32::MIN_POSITIVE; 2]; frames];
        Self { copies: [copy(), copy()], pages: vec![Page::default(); frames.div_ceil(PAGE)] }
    }

    /// The longest loop, in frames.
    pub fn frames(&self) -> usize {
        self.copies[0].len()
    }

    /// Starts an overdub. The loop as it's heard now is what undoing it goes back to: without the last
    /// overdub if that's `undone`, which is then gone for good.
    pub fn start_overdub(&mut self, undone: bool) {
        for page in &mut self.pages {
            page.second ^= undone && page.dubbed;
            page.dubbed = false;
        }
    }

    /// The newest audio at `i`, to record over.
    pub fn newest(&mut self, i: usize) -> &mut Frame {
        &mut self.copies[self.pages[i / PAGE].second as usize][i]
    }

    /// The newest audio at `i`, to overdub. What was there is kept.
    pub fn overdub(&mut self, i: usize) -> &mut Frame {
        let page = &mut self.pages[i / PAGE];
        if !page.dubbed {
            page.dubbed = true;
            let start = i / PAGE * PAGE;
            let end = (start + PAGE).min(self.copies[0].len());
            let [first, second] = &mut self.copies;
            let (from, to) = if page.second { (second, first) } else { (first, second) };
            to[start..end].copy_from_slice(&from[start..end]);
        }
        self.newest(i)
    }

    /// The audio at `i` without the last overdub, which must have written there.
    pub fn without_overdub(&mut self, i: usize) -> &mut Frame {
        let page = self.pages[i / PAGE];
        debug_assert!(page.dubbed);
        &mut self.copies[!page.second as usize][i]
    }

    /// The audio at `i` with the last overdub, and without it.
    pub fn both(&self, i: usize) -> [Frame; 2] {
        let page = self.pages[i / PAGE];
        let newest = self.copies[page.second as usize][i];
        [newest, if page.dubbed { self.copies[!page.second as usize][i] } else { newest }]
    }

    /// The audio at `i`, with the last overdub faded out by `undone`, 0 to 1.
    pub fn heard(&self, i: usize, undone: f32) -> Frame {
        let page = self.pages[i / PAGE];
        let newest = self.copies[page.second as usize][i];
        if undone == 0.0 || !page.dubbed {
            return newest;
        }
        let without = self.copies[!page.second as usize][i];
        if undone == 1.0 {
            return without;
        }
        [0, 1].map(|c| newest[c] * (1.0 - undone) + without[c] * undone)
    }
}
