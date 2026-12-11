//! The counting allocator reads the live heap of the whole process, so this
//! check runs alone in its own test binary: the lib's unit tests allocate on
//! other threads while they run in parallel.

use caspar_leaks::live_heap_bytes;

#[test]
fn the_counting_allocator_sees_a_leak() {
    let before = live_heap_bytes();
    let kept: Vec<Vec<u8>> = (0..100).map(|_| vec![0u8; 1000]).collect();
    let during = live_heap_bytes();
    drop(kept);
    let after = live_heap_bytes();
    assert!(during - before >= 100_000, "{before} {during}");
    assert!(after - before < 1000, "{before} {after}");
}
