//! Short USD strip as of 8 May 2026, the discounting prerequisite of other steps.
use finstack_quant_calibration::quotes::{MarketQuote, Pillar, QuoteId, RateQuote};
use finstack_quant_core::dates::{Date, Tenor, TenorUnit};
use finstack_quant_core::types::IndexId;
use time::macros::date;

pub(super) const AS_OF: Date = date!(2026 - 05 - 08);

/// Deposits for one and three months, and swaps for 1, 2, 5 and 10 years.
pub(super) fn rate_quotes() -> Vec<MarketQuote> {
    let index = IndexId::new("USD-SOFR-OIS");
    let deposits = [(1, 0.0525), (3, 0.052)].map(|(months, rate)| RateQuote::Deposit {
        id: QuoteId::new(format!("DEP-{months}M")),
        index: index.clone(),
        pillar: Pillar::Tenor(Tenor::new(months, TenorUnit::Months).expect("deposit tenor")),
        rate,
    });
    let swaps =
        [(1, 0.051), (2, 0.049), (5, 0.045), (10, 0.041)].map(|(years, rate)| RateQuote::Swap {
            id: QuoteId::new(format!("OIS-{years}Y")),
            index: index.clone(),
            pillar: Pillar::Tenor(Tenor::new(years, TenorUnit::Years).expect("swap tenor")),
            rate,
            spread_decimal: None,
        });
    deposits
        .into_iter()
        .chain(swaps)
        .map(MarketQuote::Rates)
        .collect()
}
