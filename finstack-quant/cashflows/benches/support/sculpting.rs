//! Requests to size debt on a cash flow forecast.

use super::common::{INDEX_ID, curve_base, maturity_of, schedule_params, usd};
use super::floating_rates::term_rate;
use finstack_quant_cashflows::builder::{FloatingRateSpec, RateSpec};
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptingConstraints, SculptingRequest, TargetDscrSpec,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount, Tenor};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

pub(crate) fn periodic_cfads(
    base: Date,
    count: usize,
    step_months: i32,
    amounts: [f64; 4],
) -> Vec<(Date, Money)> {
    (1..=count)
        .zip(amounts.into_iter().cycle())
        .map(|(i, amount)| {
            let date = base
                .add_months(i as i32 * step_months)
                .expect("valid CFADS date");
            (date, usd(amount))
        })
        .collect()
}

const QUARTERLY_CFADS: [f64; 4] = [487_500., 512_500., 537_500., 462_500.];

/// 6% 30/360 debt sized to a 1.30 DSCR on `cfads`.
pub(crate) fn fixed_request(
    base: Date,
    years: i32,
    frequency: Tenor,
    cfads: Vec<(Date, Money)>,
) -> SculptingRequest {
    SculptingRequest {
        issue_date: base,
        maturity: maturity_of(base, years),
        currency: Currency::USD,
        cfads,
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Fixed { rate: dec!(0.06) },
        schedule: schedule_params(frequency, DayCount::Thirty360),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints::default(),
        as_of: None,
    }
}

pub(crate) fn quarterly_request(base: Date, years: i32) -> SculptingRequest {
    let cfads = periodic_cfads(base, 4 * years as usize, 3, QUARTERLY_CFADS);
    fixed_request(base, years, Tenor::quarterly(), cfads)
}

/// Quarterly term rate plus 200 bp with a floor at zero, a fee, one year of grace
/// and a balloon.
pub(crate) fn floating_request(base: Date, years: i32) -> SculptingRequest {
    SculptingRequest {
        rate: RateSpec::Floating(FloatingRateSpec {
            index_floor_bp: Some(Decimal::ZERO),
            ..term_rate(INDEX_ID, None, dec!(200))
        }),
        schedule: schedule_params(Tenor::quarterly(), DayCount::Act360),
        periodic_fee_bp: dec!(25),
        constraints: SculptingConstraints {
            grace_end: Some(maturity_of(base, 1)),
            target_balloon: Some(usd(1_500_000.0)),
            ..Default::default()
        },
        as_of: Some(curve_base(base)),
        ..quarterly_request(base, years)
    }
}
