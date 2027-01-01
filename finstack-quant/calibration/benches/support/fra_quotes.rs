//! Three-month forward curve from a strip of forward rate agreements.
use finstack_quant_calibration::api::schema::{ForwardCurveParams, StepParams};
use finstack_quant_calibration::quotes::{MarketQuote, Pillar, QuoteId, RateQuote};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor, TenorUnit};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::IndexId;

/// `n` consecutive contracts 3x6, 6x9 and so on, from 4.70% up 5 bp a quarter.
pub(super) fn fra_strip(n: u32) -> Vec<MarketQuote> {
    let months =
        |count| Pillar::Tenor(Tenor::new(count, TenorUnit::Months).expect("contract tenor"));
    (1..=n)
        .map(|quarter| {
            fra_quote(
                months(3 * quarter),
                months(3 * quarter + 3),
                0.047 + 0.0005 * f64::from(quarter - 1),
            )
        })
        .collect()
}

pub(super) fn fra_quote(start: Pillar, end: Pillar, rate: f64) -> MarketQuote {
    MarketQuote::Rates(RateQuote::Fra {
        id: QuoteId::new(format!("FRA-{start}-{end}")),
        index: IndexId::new("USD-SOFR-3M"),
        start,
        end,
        rate,
    })
}

pub(super) fn forward_step(base_date: Date, interpolation: InterpStyle) -> StepParams {
    StepParams::Forward(ForwardCurveParams {
        curve_id: "USD-SOFR-3M".into(),
        currency: Currency::USD,
        base_date,
        index_tenor: Some(Tenor::quarterly()),
        discount_curve_id: "USD-OIS".into(),
        interpolation,
        extrapolation: ExtrapolationPolicy::Extend,
        conventions: Default::default(),
    })
}
