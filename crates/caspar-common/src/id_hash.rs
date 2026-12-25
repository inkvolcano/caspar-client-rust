//! Hash tables keyed by the client's own row and tab numbers.
//!
//! The standard library's hasher guards against keys an attacker picked to
//! collide. A rundown row's number is counted up by the client itself, and
//! some tables are asked for every row on every frame, or for every row on
//! every OSC message, where that guard is most of the cost.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// A map whose keys are the client's own numbers.
pub type IdMap<K, V> = HashMap<K, V, BuildHasherDefault<IdHasher>>;

/// A set of the client's own numbers.
pub type IdSet<K> = HashSet<K, BuildHasherDefault<IdHasher>>;

/// Spreads a number over the hash with one multiplication. Not for keys
/// that come from outside (names, paths, addresses).
#[derive(Clone, Copy, Debug, Default)]
pub struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }

    fn write_u64(&mut self, value: u64) {
        let mixed = (self.0.rotate_left(5) ^ value).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        // The table takes the bucket from the low bits and a tag from the
        // top ones: both get some of every input bit.
        self.0 = mixed ^ (mixed >> 32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::{BuildHasher, Hash};

    #[test]
    fn rows_counted_up_spread_over_the_buckets_and_the_tags() {
        #[derive(Hash)]
        struct Key(u64, u64);
        let build = BuildHasherDefault::<IdHasher>::default();
        let mut buckets = [0u32; 256];
        let mut tags = [0u32; 128];
        for tab in 0..8 {
            for row in 0..2_048 {
                let hash = build.hash_one(Key(tab, row));
                buckets[(hash & 255) as usize] += 1;
                tags[(hash >> 57) as usize] += 1;
            }
        }
        // 64 a bucket and 128 a tag if it were perfectly even.
        assert!(
            buckets.iter().all(|&n| (16..=160).contains(&n)),
            "{buckets:?}"
        );
        assert!(tags.iter().all(|&n| (32..=320).contains(&n)), "{tags:?}");
    }

    #[test]
    fn a_map_keeps_every_key_apart() {
        let mut map = IdMap::default();
        for n in 0..10_000u64 {
            map.insert((n % 7, n), n);
        }
        assert_eq!(map.len(), 10_000);
        assert!((0..10_000u64).all(|n| map[&(n % 7, n)] == n));
    }
}
