//! USD deposits and overnight swaps as of 2 January 2025.
use finstack_quant_calibration::quotes::{MarketQuote, Pillar, QuoteId, RateQuote};
use finstack_quant_core::dates::{Date, Tenor, TenorUnit};
use finstack_quant_core::types::IndexId;
use time::macros::date;

pub(super) const BASE_DATE: Date = date!(2025 - 01 - 02);

/// Build `n` quotes, short end first.
///
/// - 8: 2 deposits and swaps from 1Y to 6Y
/// - 16: 4 deposits and swaps from 1Y to 10Y, 12Y and 15Y
/// - 22: 4 deposits and swaps out to 50Y
pub(super) fn discount_quotes(n: usize) -> Vec<MarketQuote> {
    let deposits = [(30, 0.0450), (90, 0.0455), (180, 0.0460), (270, 0.0462)];
    let swaps = [
        (1, 0.0475),
        (2, 0.0485),
        (3, 0.0490),
        (4, 0.0492),
        (5, 0.0493),
        (6, 0.0494),
        (7, 0.0495),
        (8, 0.0495),
        (9, 0.0496),
        (10, 0.0496),
        (12, 0.0497),
        (15, 0.0498),
        (20, 0.0499),
        (25, 0.0499),
        (30, 0.0500),
        (35, 0.0500),
        (40, 0.0500),
        (50, 0.0500),
    ];
    let deposit_count = if n <= 8 { 2 } else { 4 };
    let deposits = deposits
        .into_iter()
        .take(deposit_count)
        .map(|(days, rate)| RateQuote::Deposit {
            id: QuoteId::new(format!("DEP-{days}D")),
            index: IndexId::new("USD-SOFR"),
            pillar: Pillar::Date(BASE_DATE + time::Duration::days(days)),
            rate,
        });
    let swaps = swaps
        .into_iter()
        .take(n - deposit_count)
        .map(|(years, rate)| RateQuote::Swap {
            id: QuoteId::new(format!("OIS-{years}Y")),
            index: IndexId::new("USD-OIS"),
            pillar: Pillar::Tenor(Tenor::new(years, TenorUnit::Years).expect("swap tenor")),
            rate,
            spread_decimal: None,
        });
    deposits.chain(swaps).map(MarketQuote::Rates).collect()
}
