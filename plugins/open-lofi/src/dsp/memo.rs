//! Remembers the last result of a costly calculation. Most settings stand still most of the time, so
//! what depends only on them is worked out again only when they move, and is exactly what working it
//! out every sample would give.

/// The value last worked out, and what it was worked out from.
#[derive(Debug, Clone, Copy)]
pub struct Memo<K, V>(Option<(K, V)>);

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Self(None)
    }
}

impl<K: Copy + PartialEq, V: Copy> Memo<K, V> {
    /// `work(key)`, called only if `key` isn't the last one.
    #[inline]
    pub fn get(&mut self, key: K, work: impl FnOnce(K) -> V) -> V {
        match self.0 {
            Some((last, value)) if last == key => value,
            _ => {
                let value = work(key);
                self.0 = Some((key, value));
                value
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_works_a_value_out_again_only_when_the_key_changes() {
        let mut memo = Memo::default();
        let mut calls = 0;
        let mut get = |key: f32| {
            memo.get(key, |k| {
                calls += 1;
                2.0 * k
            })
        };
        assert_eq!([get(1.0), get(1.0), get(3.0), get(1.0)], [2.0, 2.0, 6.0, 2.0]);
        assert_eq!(calls, 3);
    }
}
