//! US CPI observations shared by rates and inflation-linked bond benchmarks.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::scalars::{InflationIndex, InflationObservation};
use time::macros::date;

/// 64 months of CPI from October 2019, starting at 250 and growing 0.2% a month.
pub(super) fn index(as_of: Date) -> InflationIndex {
    let observations = (0..64)
        .map(|month| InflationObservation {
            reference_month: date!(2019 - 10 - 01)
                .add_months(month)
                .expect("CPI reference month"),
            value: 250.0 * 1.002_f64.powi(month),
            available_on: as_of,
        })
        .collect();
    InflationIndex::new(
        "US-CPI-U",
        observations,
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "US-CPI-U",
            "fixture=100",
            false,
            Currency::USD,
            "first",
        ),
        as_of,
    )
    .expect("inflation index")
    .with_expected_releases(
        finstack_quant_valuations_test_support::inflation::simple_index(
            "US-CPI-U",
            as_of,
            300.0,
            Currency::USD,
        )
        .get_expected_releases()
        .to_vec(),
    )
    .expect("explicit releases")
}
