Robin Hood Hash Table
=====================

![GitHub Actions](https://github.com/lincketheo/robin_hood_ht/actions/workflows/ci.yml/badge.svg)
[![codecov](https://codecov.io/gh/lincketheo/robin_hood_ht/graph/badge.svg?token=AYE580KNYM)](https://codecov.io/gh/lincketheo/robin_hood_ht)

An open addressing hash table that implements the 
robin hood hashing algorithm

Add to your project
-------------------

In `Cargo.toml`:

```toml
[dependencies]
robin_hood_ht = { git = "https://github.com/lincketheo/robin_hood_ht" }
```

Usage
-----

The table is const-sized and generic over key and value types. Implement the `Key` and `Value` traits for your types.

```rust
use robin_hood_ht::{RobinHoodHt, RHFrame, RHData, InsertRes, AccessRes, Key, Value};

impl Key for usize {}
impl Value for i32 {}

let mut ht = RobinHoodHt::<usize, i32, 16> {
    entries: [RHFrame {
        dib: 0,
        data: RHData { key: 0, value: 0 },
        present: false,
    }; 16],
    len: 0,
};

// Insert
match ht.insert(1, 100) {
    InsertRes::Success => println!("inserted"),
    InsertRes::Exists  => println!("key already exists"),
    InsertRes::Full    => println!("table is full"),
}

// Get
match ht.get(1) {
    AccessRes::Success(v) => println!("got {v}"),
    AccessRes::DoesntExist => println!("not found"),
}

// Delete
match ht.delete(1) {
    AccessRes::Success(v) => println!("deleted {v}"),
    AccessRes::DoesntExist => println!("not found"),
}
```

### Panicking helpers

```rust
ht.insert_expect(2, 200);   
let v = ht.get_expect(2);   
let v = ht.delete_expect(2); 
```
