//! Market and bond fixtures shared by the hazard pricer and registry tests.

use crate::fi::bond::{Bond, CashflowSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId};

pub(super) fn build_test_bond(issue: Date, maturity: Date) -> Bond {
    Bond::builder()
        .id("TEST_BOND_HAZARD".into())
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .credit_curve_id_opt(Some(CurveId::new("USD-CREDIT")))
        .instrument_pricing_overrides(
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        )
        .attributes(Attributes::new())
        .build()
        .expect("Bond builder should succeed in hazard engine test")
}

pub(super) fn build_flat_discount(issue: Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(issue)
        .knots([(0.0, 1.0), (10.0, 0.8)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("DiscountCurve builder should succeed in hazard engine test")
}

pub(super) fn build_flat_hazard(id: &str, issue: Date, lambda: f64, recovery: f64) -> HazardCurve {
    HazardCurve::builder(id)
        .base_date(issue)
        .recovery_rate(recovery)
        .knots([(10.0, lambda)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("HazardCurve builder should succeed in hazard engine test")
}
