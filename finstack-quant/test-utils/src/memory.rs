//! Peak heap and allocation counts of one call, for the `memory` bench targets.
//!
//! A target that uses this module declares [`Alloc`] as its global allocator:
//!
//! ```
//! use finstack_quant_test_utils::memory;
//!
//! #[global_allocator]
//! static ALLOC: memory::Alloc = memory::Alloc;
//!
//! memory::report("sum/1000", || 1_000_u64, |n| (0..*n).collect::<Vec<_>>());
//! ```
//!
//! [`Alloc`] records every allocation and is slow, so a timed bench never uses it.

pub use dhat::{Alloc, HeapStats};
use rayon::ThreadPoolBuilder;
use std::{hint::black_box, sync::Once};

static ONE_THREAD: Once = Once::new();

/// Measure the heap that one call of `run` uses on top of its input.
///
/// The call runs twice, each time on a fresh input. The first run is not measured:
/// it fills the process-wide tables that a first call builds. The second run is
/// measured, up to the point where its result is complete and still held.
///
/// `max_bytes` of the returned statistics is the peak and `total_blocks` the number
/// of allocations. The input is not counted, because it is built before the
/// measurement starts. Rayon work runs on the calling thread, so that the counts of
/// an unchanged call repeat exactly.
///
/// # Arguments
///
/// * `setup` - Builds the input of one run. It is not measured.
/// * `run` - The measured call. It borrows the input, and its result counts toward
///   the peak.
///
/// # Panics
///
/// Panics if another measurement is running in the process, or if the process used
/// rayon's global pool before its first measurement. Without [`Alloc`] as the
/// global allocator, every count is zero.
pub fn measure<I, O>(setup: impl Fn() -> I, run: impl Fn(&I) -> O) -> HeapStats {
    // A pool of one worker would still allocate that worker's locks at a moment
    // that depends on scheduling, so the calling thread is the whole pool.
    ONE_THREAD.call_once(|| {
        let pool = ThreadPoolBuilder::new()
            .num_threads(1)
            .use_current_thread()
            .build_global();
        assert!(pool.is_ok(), "rayon ran before the first measurement");
    });

    drop(black_box(run(black_box(&setup()))));

    let input = setup();
    let _profiler = dhat::Profiler::builder()
        .testing()
        .trim_backtraces(Some(4))
        .build();
    let output = black_box(run(black_box(&input)));
    let stats = HeapStats::get();
    drop(output);
    stats
}

/// [`measure`] one call and print its case name, peak bytes and allocation count.
///
/// Each case prints one line in a fixed layout, so that the output of two runs can
/// be compared with `diff`.
///
/// # Arguments
///
/// * `case` - Name of the case: the id of the Criterion case with the same workload.
/// * `setup` - Builds the input of one run. It is not measured.
/// * `run` - The measured call. It borrows the input, and its result counts toward
///   the peak.
///
/// # Panics
///
/// Panics under the same conditions as [`measure`].
pub fn report<I, O>(case: &str, setup: impl Fn() -> I, run: impl Fn(&I) -> O) {
    let stats = measure(setup, run);
    println!(
        "{case:<64} {:>14} peak bytes {:>12} allocations",
        stats.max_bytes, stats.total_blocks
    );
}
