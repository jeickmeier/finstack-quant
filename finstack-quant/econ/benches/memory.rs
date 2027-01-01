//! Peak heap and allocation counts of the large econometric cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-econ
//! ```

#[path = "support/households.rs"]
mod households;
#[path = "support/io_accounts.rs"]
mod io_accounts;
#[path = "support/panels.rs"]
mod panels;

use finstack_quant_econ::{Covariance, fixed_effects, household, leontief, pca, sparse_io};
use finstack_quant_test_utils::memory;

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "balanced_fe",
        || panels::issuer_periods(true, Covariance::Cr1),
        |(x, y, spec)| fixed_effects(x, y, spec).expect("valid panel benchmark"),
    );
    memory::report("wide_pca", panels::wide_factors, |(x, spec)| {
        pca(x, spec).expect("three principal components")
    });
    memory::report(
        "sparse_io/dense_accounts_128",
        io_accounts::accounts,
        |spec| leontief(spec).expect("balanced sector pairs"),
    );
    memory::report(
        "sparse_io/grouped_price_8002",
        || io_accounts::sparse(8002, None, true, true),
        |spec| sparse_io(spec).expect("productive sparse pairs"),
    );
    memory::report(
        "structural/household/news_24_513",
        || households::households(512, 24),
        |spec| household(spec).expect("constant income economy"),
    );
}
