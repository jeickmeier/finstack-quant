//! Five-tranche sequential CMO and its market.

#[path = "../../../benches/support/discount.rs"]
mod discount;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_fixed_income::mbs_passthrough::AgencyProgram;
use finstack_quant_valuations_structured_credit::cmo::{AgencyCmo, CmoTranche, CmoWaterfall};
use time::macros::date;

pub(crate) const AS_OF: Date = date!(2025 - 01 - 01);

pub(crate) fn discount_market() -> MarketContext {
    MarketContext::new()
        .insert(discount::discount_curve(
            "USD-OIS",
            AS_OF,
            InterpStyle::LogLinear,
        ))
        .expect("insert market curve")
}

pub(crate) fn sequential_cmo() -> AgencyCmo {
    let tranches: Vec<CmoTranche> = [0.03, 0.031, 0.032, 0.033, 0.034]
        .into_iter()
        .enumerate()
        .map(|(i, coupon)| {
            let balance = 10_000_000.0;
            CmoTranche::sequential(
                format!("T{}", i).as_str(),
                Money::new(balance, Currency::USD).expect("valid money fixture"),
                coupon,
                (i + 1) as u32,
            )
        })
        .collect();

    AgencyCmo::builder()
        .id(InstrumentId::new("CMO-BENCH"))
        .deal_name("BENCH-CMO".into())
        .agency(AgencyProgram::Fnma)
        .issue_date(date!(2024 - 01 - 01))
        .waterfall(CmoWaterfall::new(tranches))
        .reference_tranche_id("T0".to_string())
        .collateral_wac(0.045)
        .collateral_wam_months(360)
        .collateral_issue_loan_age_months(0)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
        .expect("CMO")
}
