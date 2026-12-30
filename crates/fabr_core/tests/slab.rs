use fabr_core::Slab;

#[test]
fn stale_handles_fail_after_slot_reuse() {
    let mut slab = Slab::new();
    let a = slab.insert("a");
    assert_eq!(slab.remove(a), Some("a"));
    let b = slab.insert("b");
    assert_eq!(a.index(), b.index(), "slot is reused");
    assert_ne!(a.generation(), b.generation(), "generation bumps");
    assert_eq!(slab.get(a), None);
    assert_eq!(slab.get(b), Some(&"b"));
    assert_eq!(slab.len(), 1);
}

#[test]
fn handle_index_and_iter_cover_live_entries() {
    let mut slab = Slab::new();
    let a = slab.insert(10);
    let b = slab.insert(20);
    assert_eq!(a.index(), 0);
    assert_eq!(b.index(), 1);
    let seen: Vec<u32> = slab
        .iter()
        .map(|(h, v)| {
            assert_eq!(slab.get(h), Some(v));
            *v
        })
        .collect();
    assert_eq!(seen, [10, 20]);
    slab.remove(a);
    assert_eq!(slab.iter().count(), 1);
    slab.clear();
    assert!(slab.is_empty());
    assert_eq!(slab.get(b), None);
}
