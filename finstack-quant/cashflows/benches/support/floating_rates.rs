//! Overnight and term rates of floating coupons.

use finstack_quant_cashflows::builder::{
    FloatingLegCompounding, FloatingRateSpec, OvernightIndexConstraintApplication,
};
use finstack_quant_core::dates::DayCount;
use rust_decimal::Decimal;

pub(crate) fn sofr_rate(spread_bp: Decimal) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: "USD-SOFR".into(),
        forward_curve_id: Some("USD-SOFR".into()),
        spread_bp,
        gearing: Decimal::ONE,
        gearing_includes_spread: true,
        index_floor_bp: None,
        all_in_floor_bp: None,
        all_in_cap_bp: None,
        index_cap_bp: None,
        overnight_index_constraints: Some(OvernightIndexConstraintApplication::Daily),
        reset_lag_days: 0,
        fixing_calendar_id: Some("sofr".into()),
        compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
        overnight_basis: Some(DayCount::Act360),
        index_day_count: None,
    }
}

/// `rate` turned into a term rate on `index_id`, reset two business days early.
pub(crate) fn term_rate(
    index_id: &str,
    fixing_calendar_id: Option<&str>,
    spread_bp: Decimal,
) -> FloatingRateSpec {
    FloatingRateSpec {
        index_id: index_id.into(),
        forward_curve_id: Some(index_id.into()),
        overnight_index_constraints: None,
        reset_lag_days: 2,
        fixing_calendar_id: fixing_calendar_id.map(Into::into),
        compounding: FloatingLegCompounding::Simple,
        overnight_basis: None,
        ..sofr_rate(spread_bp)
    }
}
