//! Collection types for `axstd`.
//!
//! Besides the collections provided by `alloc`, this module implements a
//! `no_std` hash map so that kernel applications can use `HashMap` without
//! depending on `std`.

pub use alloc::collections::{BTreeMap, BTreeSet, BinaryHeap, LinkedList, VecDeque};

use alloc::vec::Vec;
use core::hash::{Hash, Hasher};

/// FNV-1a hasher used by [`HashMap`].
struct FnvHasher(u64);

impl Hasher for FnvHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
}

fn hash_of<K: Hash + ?Sized>(key: &K) -> u64 {
    let mut hasher = FnvHasher(0xcbf2_9ce4_8422_2325);
    key.hash(&mut hasher);
    hasher.finish()
}

enum Slot<K, V> {
    Empty,
    Tombstone,
    Occupied(u64, K, V),
}

/// A hash map implemented with open addressing and linear probing.
pub struct HashMap<K, V> {
    slots: Vec<Slot<K, V>>,
    len: usize,
}

impl<K, V> Default for HashMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> HashMap<K, V> {
    /// Creates an empty `HashMap`.
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            len: 0,
        }
    }

    /// Creates an empty `HashMap` with at least the specified capacity.
    pub fn with_capacity(capacity: usize) -> Self {
        let cap = capacity.max(8).next_power_of_two().max(8);
        let mut slots = Vec::with_capacity(cap);
        for _ in 0..cap {
            slots.push(Slot::Empty);
        }
        Self { slots, len: 0 }
    }

    /// Returns the number of elements in the map.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the map contains no elements.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Clears the map, removing all key-value pairs.
    pub fn clear(&mut self) {
        for slot in self.slots.iter_mut() {
            *slot = Slot::Empty;
        }
        self.len = 0;
    }

    /// Returns an iterator over all key-value pairs.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.slots.iter().filter_map(|slot| match slot {
            Slot::Occupied(_, k, v) => Some((k, v)),
            _ => None,
        })
    }

    /// Returns an iterator over all keys.
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.iter().map(|(k, _)| k)
    }

    /// Returns an iterator over all values.
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, v)| v)
    }
}

impl<K: Eq + Hash, V> HashMap<K, V> {
    fn index_of(&self, hash: u64, key: &K) -> Option<usize> {
        if self.slots.is_empty() {
            return None;
        }
        let mask = self.slots.len() - 1;
        let mut idx = (hash as usize) & mask;
        let mut first_tombstone = None;
        for _ in 0..self.slots.len() {
            match &self.slots[idx] {
                Slot::Empty => return first_tombstone,
                Slot::Tombstone => {
                    if first_tombstone.is_none() {
                        first_tombstone = Some(idx);
                    }
                }
                Slot::Occupied(h, k, _) => {
                    if *h == hash && k == key {
                        return Some(idx);
                    }
                }
            }
            idx = (idx + 1) & mask;
        }
        first_tombstone
    }

    /// Inserts a key-value pair, returning the old value if the key was present.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if self.slots.is_empty() || (self.len + 1) * 10 >= self.slots.len() * 7 {
            self.grow();
        }
        let hash = hash_of(&key);
        if let Some(idx) = self.index_of(hash, &key) {
            if let Slot::Occupied(_, _, old) = core::mem::replace(&mut self.slots[idx], Slot::Tombstone) {
                self.slots[idx] = Slot::Occupied(hash, key, value);
                return Some(old);
            }
            self.slots[idx] = Slot::Occupied(hash, key, value);
            self.len += 1;
            return None;
        }
        let mask = self.slots.len() - 1;
        let mut idx = (hash as usize) & mask;
        loop {
            match &self.slots[idx] {
                Slot::Empty | Slot::Tombstone => break,
                _ => idx = (idx + 1) & mask,
            }
        }
        self.slots[idx] = Slot::Occupied(hash, key, value);
        self.len += 1;
        None
    }

    fn grow(&mut self) {
        let new_cap = if self.slots.is_empty() {
            8
        } else {
            self.slots.len() * 2
        };
        let old = core::mem::replace(&mut self.slots, {
            let mut v = Vec::with_capacity(new_cap);
            for _ in 0..new_cap {
                v.push(Slot::Empty);
            }
            v
        });
        let mask = new_cap - 1;
        for slot in old {
            if let Slot::Occupied(hash, key, value) = slot {
                let mut idx = (hash as usize) & mask;
                while !matches!(self.slots[idx], Slot::Empty) {
                    idx = (idx + 1) & mask;
                }
                self.slots[idx] = Slot::Occupied(hash, key, value);
            }
        }
    }

    /// Returns a reference to the value corresponding to the key.
    pub fn get(&self, key: &K) -> Option<&V> {
        let hash = hash_of(key);
        let idx = self.index_of(hash, key)?;
        match &self.slots[idx] {
            Slot::Occupied(_, _, v) => Some(v),
            _ => None,
        }
    }

    /// Returns `true` if the map contains a value for the specified key.
    pub fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }

    /// Removes a key from the map, returning the value if it was present.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let hash = hash_of(key);
        let idx = self.index_of(hash, key)?;
        if let Slot::Occupied(_, _, v) = core::mem::replace(&mut self.slots[idx], Slot::Tombstone) {
            self.len -= 1;
            return Some(v);
        }
        None
    }
}
