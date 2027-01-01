//! Peak heap and allocation counts of the large structured-credit cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-valuations-structured-credit
//! ```

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_test_utils::memory;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_structured_credit::structured_credit::DealType;

#[path = "support/cmo.rs"]
mod cmo;
#[path = "support/pool_deal.rs"]
mod pool_deal;

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "structured_credit_cashflows/50assets",
        || {
            (
                pool_deal::create_deal(DealType::Clo, 50),
                pool_deal::create_market(),
            )
        },
        |(deal, market)| {
            let as_of = pool_deal::test_date();
            CashflowProvider::get_settlements(deal, market, as_of, as_of, true)
                .expect("structured-credit waterfall cashflows")
        },
    );
    memory::report(
        "structured_credit_scaling/100assets",
        || {
            (
                pool_deal::create_deal(DealType::Clo, 100),
                pool_deal::create_market(),
            )
        },
        |(deal, market)| {
            deal.value(market, pool_deal::test_date())
                .expect("structured-credit scaled NPV")
        },
    );
    memory::report(
        "structured_credit_wal/Rmbs",
        || {
            (
                pool_deal::create_deal(DealType::Rmbs, 20),
                pool_deal::create_market(),
            )
        },
        |(deal, market)| {
            deal.price_with_metrics(
                market,
                pool_deal::test_date(),
                &[MetricId::WAL],
                PricingOptions::default(),
            )
            .expect("structured-credit WAL")
        },
    );
    memory::report(
        "cmo_waterfall_pv/5t",
        || (cmo::sequential_cmo(), cmo::discount_market()),
        |(cmo, market)| cmo.value(market, cmo::AS_OF).expect("CMO waterfall PV"),
    );
}
