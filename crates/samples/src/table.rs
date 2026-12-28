//! The samples in use, one per slot (a pad or a row), shared by the editor, the host's state calls
//! and the audio thread.
//!
//! The audio thread keeps a copy of its own, [`Slots`], and [`Table::sync`] brings it up to date
//! without waiting. A sample taken out of its slot is kept on a retired list until nothing else
//! holds it, so the audio thread never drops the last reference, which would free memory there.

use crate::Sample;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

/// One sample or none per slot: the audio thread's copy of a [`Table`].
pub type Slots<const N: usize> = [Option<Arc<Sample>>; N];

/// `N` slots, each with a sample or none.
pub struct Table<const N: usize> {
    slots: Mutex<Slots<N>>,
    /// Bumped whenever a sample changes, so the audio thread knows to copy the table.
    generation: AtomicU32,
    /// Samples taken out of their slots, each once, kept until nothing else uses them.
    retired: Mutex<Vec<Arc<Sample>>>,
}

impl<const N: usize> Default for Table<N> {
    fn default() -> Self {
        Self { slots: Mutex::new(std::array::from_fn(|_| None)), generation: AtomicU32::new(1), retired: Mutex::default() }
    }
}

impl<const N: usize> Table<N> {
    /// Locks the table once, from `activate`: on macOS the first lock of a `Mutex` allocates it,
    /// and otherwise that would be [`sync`](Self::sync), on the audio thread.
    pub fn prepare(&self) {
        drop(self.slots.lock());
    }

    /// The sample in `slot`. Waits for the lock, so not for the audio thread.
    pub fn get(&self, slot: usize) -> Option<Arc<Sample>> {
        self.slots.lock().ok()?.get(slot)?.clone()
    }

    /// Every slot, as it is now. Waits for the lock, so not for the audio thread.
    pub fn all(&self) -> Slots<N> {
        self.slots.lock().map(|s| s.clone()).unwrap_or_else(|_| std::array::from_fn(|_| None))
    }

    /// Changes several slots at once: a sample to put there, or `None` to clear it. Slots past the
    /// end are ignored. Not for the audio thread.
    pub fn set(&self, changes: &[(usize, Option<Arc<Sample>>)]) {
        if let Ok(mut slots) = self.slots.lock() {
            let mut retired = self.retired.lock().unwrap_or_else(|e| e.into_inner());
            for (slot, sample) in changes {
                if let Some(slot) = slots.get_mut(*slot) {
                    if let Some(old) = std::mem::replace(slot, sample.clone()) {
                        // Once only: two entries for one sample would keep each other alive.
                        if !retired.iter().any(|r| Arc::ptr_eq(r, &old)) {
                            retired.push(old);
                        }
                    }
                }
            }
            self.generation.fetch_add(1, Ordering::Release);
        }
        self.collect();
    }

    /// Frees the retired samples nothing uses any more. Call from the editor or the host's
    /// thread, never the audio thread.
    pub fn collect(&self) {
        if let Ok(mut retired) = self.retired.lock() {
            retired.retain(|s| Arc::strong_count(s) > 1);
        }
    }

    /// Copies the table into `local` if it changed since `seen`, which starts at 0. Real-time safe:
    /// it never waits for the lock, and the samples it replaces are still on the retired list, so
    /// dropping them here never frees memory. If the lock is busy, `local` stays as it is until
    /// the next call.
    pub fn sync(&self, local: &mut Slots<N>, seen: &mut u32) {
        let generation = self.generation.load(Ordering::Acquire);
        if generation == *seen {
            return;
        }
        if let Ok(slots) = self.slots.try_lock() {
            for (local, shared) in local.iter_mut().zip(slots.iter()) {
                let same = match (&*local, shared) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                };
                if !same {
                    *local = shared.clone();
                }
            }
            *seen = generation;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nice_assert_no_alloc::assert_no_alloc;

    fn tone(name: &str) -> Arc<Sample> {
        Arc::new(Sample::from_frames(name, 44_100.0, vec![0.5; 10], None))
    }

    fn empty() -> Slots<4> {
        std::array::from_fn(|_| None)
    }

    #[test]
    fn the_audio_thread_copy_keeps_replaced_samples_alive_elsewhere() {
        let table = Table::<4>::default();
        let (mut local, mut seen) = (empty(), 0);
        table.set(&[(3, Some(tone("a")))]);
        table.sync(&mut local, &mut seen);
        assert!(local[3].is_some());
        table.set(&[(3, Some(tone("b")))]);
        // The first sample is retired, not freed, while the audio thread's copy holds it.
        let old = local[3].clone().unwrap();
        assert_eq!(Arc::strong_count(&old), 3);
        drop(old);
        table.sync(&mut local, &mut seen);
        assert_eq!(local[3].as_ref().unwrap().name, "b");
        table.collect();
        assert!(table.retired.lock().unwrap().is_empty());
    }

    #[test]
    fn a_sample_taken_out_of_several_slots_is_freed() {
        let table = Table::<4>::default();
        let sample = tone("loop");
        let freed = Arc::downgrade(&sample);
        table.set(&[(0, Some(sample.clone())), (1, Some(sample.clone())), (2, Some(sample))]);
        table.set(&[(0, None)]);
        table.set(&[(1, None), (2, None)]);
        assert_eq!(freed.strong_count(), 0);
    }

    #[test]
    fn a_busy_table_is_copied_on_the_next_call() {
        let table = Table::<4>::default();
        let (mut local, mut seen) = (empty(), 0);
        table.set(&[(0, Some(tone("a")))]);
        let busy = table.slots.lock().unwrap();
        table.sync(&mut local, &mut seen);
        assert!(local[0].is_none());
        drop(busy);
        table.sync(&mut local, &mut seen);
        assert_eq!(local[0].as_ref().unwrap().name, "a");
    }

    #[test]
    fn a_slot_past_the_end_is_ignored() {
        let table = Table::<4>::default();
        table.set(&[(4, Some(tone("a")))]);
        assert!(table.get(4).is_none());
        assert!(table.all().iter().all(Option::is_none));
    }

    #[test]
    fn syncing_never_allocates() {
        let table = Table::<4>::default();
        table.prepare();
        let (mut local, mut seen) = (empty(), 0);
        for samples in [[Some(tone("a")), None], [Some(tone("b")), Some(tone("c"))], [None, None]] {
            let [first, second] = samples;
            table.set(&[(0, first), (1, second)]);
            // The allocator check covers freeing too, so this also holds the retired list to its job.
            assert_no_alloc(|| {
                table.sync(&mut local, &mut seen);
                table.sync(&mut local, &mut seen);
            });
        }
        table.collect();
        assert!(table.retired.lock().unwrap().is_empty());
    }
}
