use std::ops::{Add, Sub, Rem, AddAssign, SubAssign, RemAssign};

/// Trait bound for hash table keys.
///
/// A `Key` is used both as the hash input (via `%` modulo into the bucket array)
/// and as the DIB (distance-from-initial-bucket) counter, so it must support
/// the full set of arithmetic operations as well as conversion to/from [`usize`]
/// for indexing into the backing array.
///
/// # Implementing `Key`
///
/// Any integer type that satisfies the supertraits qualifies. The blanket impl
/// for [`usize`] in the test module shows the minimal boilerplate required:
///
/// ```rust
/// impl Key for usize {}
/// ```
pub trait Key:
    Copy
    + Default
    + Add<Output = Self>
    + Sub<Output = Self>
    + Rem<Output = Self>
    + AddAssign
    + SubAssign
    + RemAssign
    + From<usize>
    + Into<usize>
    + PartialOrd
{}

/// Trait bound for hash table values.
///
/// Values must be [`Copy`] so they can be moved freely during Robin Hood
/// swaps and the backward-shift deletion phase without requiring allocation.
///
/// # Implementing `Value`
///
/// ```rust
/// impl Value for i32 {}
/// ```
pub trait Value:
    Copy
{}

#[derive(Copy, Clone, Debug)]
struct RHData<K: Key, V: Value> {
    key: K,
    value: V,
}

#[derive(Copy, Clone, Debug)]
struct RHFrame<K: Key, V: Value> {
    dib: K,
    data: RHData<K, V>,
    present: bool,
}

/// A fixed-capacity Robin Hood open-addressing hash table.
///
/// # Overview
///
/// Items are stored inline in an array of `N` slots. The initial bucket for a
/// key `k` is `k % N`. On collision, probing advances linearly and applies the
/// **Robin Hood** heuristic: an incoming element that has travelled further from
/// its initial bucket than the element currently occupying a slot will *steal*
/// that slot, displacing the "rich" element onward. This keeps the variance in
/// probe lengths low and enables an early-exit in lookups (see [`get`]).
///
/// # Type parameters
///
/// - `K` — key type; must implement [`Key`].
/// - `V` — value type; must implement [`Value`].
/// - `N` — compile-time capacity. Choose a value larger than the maximum number
///   of elements you intend to store; a load factor around 0.7 is typical.
///
/// # Example
///
/// ```rust
/// impl Key for usize {}
/// impl Value for i32 {}
///
/// let mut ht = RobinHoodHt::<usize, i32, 16> {
///     entries: [RHFrame { dib: 0, data: RHData { key: 0, value: 0 }, present: false }; 16],
/// };
///
/// assert_eq!(ht.insert(1, 42), InsertRes::Success);
/// assert_eq!(ht.insert(1, 99), InsertRes::Exists);  // duplicate
///
/// if let AccessRes::Success(v) = ht.get(1) {
///     assert_eq!(v, 42);
/// }
///
/// ht.delete(1);
/// assert!(matches!(ht.get(1), AccessRes::DoesntExist));
/// ```
///
/// [`get`]: RobinHoodHt::get
pub struct RobinHoodHt<K: Key, V: Value, const N: usize> {
    entries: [RHFrame<K, V>; N],
}

/// Result of an [`insert`](RobinHoodHt::insert) operation.
#[derive(Debug, PartialEq)]
pub enum InsertRes {
    /// The key–value pair was inserted successfully.
    Success,
    /// The key already exists in the table. The stored value is unchanged.
    Exists,
    /// Every slot was probed without finding an empty one. Increase `N`.
    Full,
}

/// Result of a [`get`](RobinHoodHt::get) or [`delete`](RobinHoodHt::delete) operation.
#[derive(Debug)]
pub enum AccessRes<V: Value> {
    /// The key was found. Contains the associated value.
    Success(V),
    /// The key is not present in the table.
    DoesntExist,
}

impl<K: Key, V: Value, const N: usize> RobinHoodHt<K, V, N> {
    /// Inserts `key`/`value` into the table.
    ///
    /// The initial bucket is `key % N`. If that slot is occupied the probe
    /// advances linearly, applying the Robin Hood swap wherever the incoming
    /// element has a higher DIB than the resident:
    ///
    /// ```text
    /// [ _, 0:v, _, _, _, _ ]   insert key=1
    ///      ^
    ///      slot 1 — occupied by key=0 (DIB 1), incoming DIB is 0 → no swap, probe on
    ///
    /// [ _, 0:v, x:v, 1:v, _ ]  insert key=2
    ///               ^
    ///               slot 3 — occupied by key=1 (DIB 2), incoming DIB is 1 → swap
    /// ```
    ///
    /// # Returns
    ///
    /// - [`InsertRes::Success`] — inserted.
    /// - [`InsertRes::Exists`] — `key` is already present; value unchanged.
    /// - [`InsertRes::Full`] — all `N` slots were probed; table is full.
    pub fn insert(&mut self, key: K, value: V) -> InsertRes {
        let mut dibn: K = K::default();
        let mut data = RHData { key, value };

        for _ in 0..N {
            let i: K = (data.key + dibn) % K::from(N);

            if !self.entries[i.into()].present {
                self.entries[i.into()].data = data;
                self.entries[i.into()].dib = dibn;
                self.entries[i.into()].present = true;
                return InsertRes::Success;
            }

            if self.entries[i.into()].dib < dibn {
                let temp_data: RHData<K, V> = self.entries[i.into()].data;
                let temp_dib = self.entries[i.into()].dib;

                self.entries[i.into()].data = data;
                self.entries[i.into()].dib = dibn;

                dibn = temp_dib;
                data = temp_data;
            }

            if self.entries[i.into()].data.key == data.key {
                return InsertRes::Exists;
            }

            dibn += K::from(1);
        }

        InsertRes::Full
    }

    /// Looks up `key` and returns a copy of its associated value.
    ///
    /// Probing starts at `key % N` and advances linearly. Two conditions allow
    /// an early exit without scanning every slot:
    ///
    /// 1. An **empty slot** is encountered — the key cannot be further along
    ///    the probe chain because insertion would have stopped here.
    /// 2. The **DIB invariant is broken** — the resident element's DIB is less
    ///    than the current probe distance, which is impossible if the sought key
    ///    had been inserted at this position (Robin Hood would have swapped it
    ///    closer to its initial bucket).
    ///
    /// # Returns
    ///
    /// - [`AccessRes::Success(v)`](AccessRes::Success) — key found, value returned.
    /// - [`AccessRes::DoesntExist`] — key not in the table.
    pub fn get(&self, key: K) -> AccessRes<V> {
        let mut dibn: K = K::default();

        for i in 0..N {
            let i: K = (key + K::from(i)) % K::from(N);

            if !self.entries[i.into()].present {
                return AccessRes::DoesntExist;
            }

            if self.entries[i.into()].dib < dibn {
                return AccessRes::DoesntExist;
            }

            if self.entries[i.into()].data.key == key {
                return AccessRes::Success(self.entries[i.into()].data.value);
            }

            dibn += K::from(1);
        }

        AccessRes::DoesntExist
    }

    /// Removes `key` from the table and returns its value.
    ///
    /// After locating the key with the same probe logic as [`get`], the slot is
    /// removed and the cluster is repaired with a **backward shift**: each
    /// following element whose DIB is greater than 0 is moved one slot to the
    /// left (with its DIB decremented), preserving the invariants relied on by
    /// [`get`] and [`insert`]. Shifting stops at the first empty slot or the
    /// first element that is already at its initial bucket (DIB == 0).
    ///
    /// ```text
    /// before: [ _, 1:100, 9:200, _, _, _, _, _ ]   delete key=1
    ///                              ← shift
    /// after:  [ _, 9:200, _,     _, _, _, _, _ ]
    /// ```
    ///
    /// # Returns
    ///
    /// - [`AccessRes::Success(v)`](AccessRes::Success) — key found and removed, value returned.
    /// - [`AccessRes::DoesntExist`] — key not in the table; nothing changed.
    ///
    /// [`get`]: RobinHoodHt::get
    /// [`insert`]: RobinHoodHt::insert
    pub fn delete(&mut self, key: K) -> AccessRes<V> {
        let mut dibn: K = K::default();
        let mut i: K = K::default();

        while i < K::from(N) {
            let _i: K = (key + i) % K::from(N);

            if !self.entries[_i.into()].present {
                return AccessRes::DoesntExist;
            }

            if self.entries[_i.into()].dib < dibn {
                return AccessRes::DoesntExist;
            }

            if self.entries[_i.into()].data.key == key {
                let deleted_value = self.entries[_i.into()].data.value;

                while i < K::from(N) {
                    let hole: K = (key + i) % K::from(N);
                    let next: K = (key + i + K::from(1)) % K::from(N);

                    if !self.entries[hole.into()].present
                        || self.entries[next.into()].dib == K::from(0)
                    {
                        self.entries[hole.into()].present = false;
                        return AccessRes::Success(deleted_value);
                    }

                    self.entries[hole.into()].data = self.entries[next.into()].data;
                    assert!(self.entries[next.into()].dib > K::from(0));
                    self.entries[hole.into()].dib =
                        self.entries[next.into()].dib - K::from(1);

                    i += K::from(1);
                }
            }

            dibn += K::from(1);
            i += K::from(1);
        }

        AccessRes::DoesntExist
    }

    /// Inserts `key`/`value`, panicking if the result is not [`InsertRes::Success`].
    ///
    /// Useful in tests and initialisation code where a failed insert indicates
    /// a programming error rather than a recoverable condition.
    pub fn insert_expect(&mut self, key: K, value: V) {
        let res = self.insert(key, value);
        assert!(matches!(res, InsertRes::Success));
    }

    /// Returns the value for `key`, panicking if it is not present.
    ///
    /// Useful in tests and code paths where the key is guaranteed to exist.
    pub fn get_expect(&self, key: K) -> V {
        let res = self.get(key);
        assert!(matches!(res, AccessRes::Success(_)));
        if let AccessRes::Success(x) = res { x } else { unreachable!() }
    }

    /// Removes `key` and returns its value, panicking if it is not present.
    ///
    /// Useful in tests and code paths where the key is guaranteed to exist.
    pub fn delete_expect(&mut self, key: K) -> V {
        let res = self.delete(key);
        assert!(matches!(res, AccessRes::Success(_)));
        if let AccessRes::Success(x) = res { x } else { unreachable!() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Key for usize {}
    impl Value for i32 {}

    fn make_ht<const N: usize>() -> RobinHoodHt<usize, i32, N> {
        RobinHoodHt {
            entries: [RHFrame {
                dib: 0,
                data: RHData { key: 0, value: 0 },
                present: false,
            }; N],
        }
    }

    #[test]
    fn test_insert_and_get() {
        let mut ht = make_ht::<16>();

        ht.insert_expect(3, 42);
        ht.insert_expect(7, 99);

        assert_eq!(ht.get_expect(3), 42);
        assert_eq!(ht.get_expect(7), 99);
        assert!(matches!(ht.get(99), AccessRes::DoesntExist));
    }

    #[test]
    fn test_duplicate_insert() {
        let mut ht = make_ht::<8>();

        assert_eq!(ht.insert(5, 10), InsertRes::Success);
        assert_eq!(ht.insert(5, 20), InsertRes::Exists);
        assert_eq!(ht.get_expect(5), 10);
    }

    #[test]
    fn test_delete() {
        let mut ht = make_ht::<16>();

        ht.insert_expect(1, 100);
        ht.insert_expect(2, 200);
        ht.insert_expect(3, 300);

        assert!(matches!(ht.delete(2), AccessRes::Success(200)));
        assert!(matches!(ht.get(2), AccessRes::DoesntExist));
        assert_eq!(ht.get_expect(1), 100);
        assert_eq!(ht.get_expect(3), 300);
    }

    #[test]
    fn test_delete_returns_correct_value_after_shift() {
        let mut ht = make_ht::<8>();

        ht.insert_expect(1, 1000);
        ht.insert_expect(9, 2000);

        let res = ht.delete(1);
        assert!(matches!(res, AccessRes::Success(1000)), "got {:?}", res);
        assert_eq!(ht.get_expect(9), 2000);
    }

    #[test]
    fn test_collision_not_duplicate() {
        let mut ht = make_ht::<8>();
        ht.insert_expect(8, 1);
        let res = ht.insert(0, 2);
        assert_eq!(res, InsertRes::Success);
        assert_eq!(ht.get_expect(0), 2);
        assert_eq!(ht.get_expect(8), 1);
    }
}
