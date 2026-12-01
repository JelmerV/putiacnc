//! Single-entry keyed memoization cache for UI derived state.

/// Holds the last computed value for a key `K`, recomputing only when the key changes.
#[derive(Clone)]
pub struct Memo<K, V> {
    entry: Option<(K, V)>,
}

impl<K, V> Default for Memo<K, V> {
    fn default() -> Self {
        Self { entry: None }
    }
}

impl<K: PartialEq, V> Memo<K, V> {
    /// Returns the cached value when `key` matches, otherwise computes and stores a fresh one.
    pub fn get(&mut self, key: K, build: impl FnOnce() -> V) -> &V {
        if !self.entry.as_ref().is_some_and(|(k, _)| *k == key) {
            self.entry = Some((key, build()));
        }
        // just filled above when it did not match, so the entry is always occupied here
        match &self.entry {
            Some((_, v)) => v,
            None => unreachable!("memo entry populated"),
        }
    }

    /// Like [`Memo::get`], but borrows the key first and clones it only on a cache miss.
    pub fn get_by<Q>(&mut self, key: &Q, to_owned: impl FnOnce(&Q) -> K, build: impl FnOnce() -> V) -> &V
    where
        K: PartialEq<Q>,
    {
        if !self.entry.as_ref().is_some_and(|(k, _)| k == key) {
            let owned = to_owned(key);
            self.entry = Some((owned, build()));
        }
        match &self.entry {
            Some((_, v)) => v,
            None => unreachable!("memo entry populated"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memo_recomputes_only_when_key_changes() {
        let mut m: Memo<u64, usize> = Memo::default();
        let mut builds = 0;
        assert_eq!(*m.get(1, || { builds += 1; 10 }), 10);
        assert_eq!(*m.get(1, || { builds += 1; 20 }), 10);
        assert_eq!(builds, 1);
        assert_eq!(*m.get(2, || { builds += 1; 30 }), 30);
        assert_eq!(builds, 2);
    }
}
