//! The heap measurement counts one call and nothing else.
//!
//! The allocator and its counts are process-wide, so this file holds one test.

use finstack_quant_test_utils::memory;

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

#[test]
fn a_measurement_counts_the_peak_and_the_allocations_of_one_call() {
    let one_after_another = memory::measure(
        || vec![0_u8; 5_000],
        |input| {
            let first = vec![1_u8; 1_000];
            let size = first.len() + input.len();
            drop(first);
            vec![2_u8; size - 3_000]
        },
    );
    assert_eq!(one_after_another.max_bytes, 3_000);
    assert_eq!(one_after_another.total_blocks, 2);

    let both_held = memory::measure(|| (), |()| (vec![1_u8; 1_000], vec![2_u8; 3_000]));
    assert_eq!(both_held.max_bytes, 4_000);
    assert_eq!(both_held.total_blocks, 2);

    // Rayon has no worker of its own, so its bookkeeping cannot enter a count.
    assert_eq!(rayon::current_num_threads(), 1);
    assert_eq!(rayon::current_thread_index(), Some(0));
}
