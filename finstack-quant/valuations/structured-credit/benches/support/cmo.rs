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

    let collateral = Box::new(
        finstack_quant_valuations_fixed_income::mbs_passthrough::AgencyMbsPassthrough::builder()
            .id(InstrumentId::new("CMO-BENCH-POOL"))
            .pool_id("BENCH-POOL".into())
            .agency(AgencyProgram::Fnma)
            .pool_type(finstack_quant_valuations_fixed_income::mbs_passthrough::PoolType::Generic)
            .original_face(Money::from((50_000_000_i64, Currency::USD)))
            .current_face(Money::from((50_000_000_i64, Currency::USD)))
            .wac(0.045)
            .coupon(0.04)
            .servicing_fee_bp(25.0)
            .guarantee_fee_bp(25.0)
            .wam_months(360)
            .issue_date(date!(2024 - 01 - 01))
            .issue_loan_age_months(0)
            .maturity(date!(2054 - 01 - 01))
            .prepayment_spec(
                finstack_quant_cashflows::builder::PrepaymentModelSpec::psa(1.0)
                    .expect("valid PSA"),
            )
            .discount_curve_id(CurveId::new("USD-OIS"))
            .day_count(finstack_quant_core::dates::DayCount::Thirty360)
            .build()
            .expect("CMO collateral"),
    );

    AgencyCmo::builder()
        .id(InstrumentId::new("CMO-BENCH"))
        .deal_name("BENCH-CMO".into())
        .agency(AgencyProgram::Fnma)
        .issue_date(date!(2024 - 01 - 01))
        .waterfall(CmoWaterfall::new(tranches))
        .reference_tranche_id("T0".to_string())
        .collateral(collateral)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
        .expect("CMO")
}
