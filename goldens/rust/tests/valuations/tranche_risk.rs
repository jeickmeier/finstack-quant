//! Value and correlation delta of a mezzanine tranche against a NumPy pool model.
//!
//! `generate_tranche_risk.py`, beside the data, writes `tranche_risk.json`.

use std::sync::Arc;

use finstack_quant_cashflows::builder::{ScheduleParams, ScheduleParamsInput};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, GridMode, StubKind, Tenor,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{GoldenSuite, load_suite_from_path};
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
    CdsTranche, CdsTrancheParams, CdsTranchePricer,
};
use serde::Deserialize;

const INDEX: &str = "CDX.NA.IG.42";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    as_of: Date,
    maturity: Date,
    names: u16,
    recovery: f64,
    attach_pct: f64,
    detach_pct: f64,
    coupon_bp: f64,
    notional: f64,
    correlation: f64,
    discount_knots: Vec<(f64, f64)>,
    hazard_knots: Vec<(f64, f64)>,
    pv: f64,
    correlation_delta: f64,
}

impl Case {
    fn market(&self) -> MarketContext {
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(self.as_of)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .knots(self.discount_knots.iter().copied())
            .build()
            .expect("discount curve");
        let hazard = HazardCurve::builder(INDEX)
            .base_date(self.as_of)
            .day_count(DayCount::Act365F)
            .recovery_rate(self.recovery)
            .knots(self.hazard_knots.iter().copied())
            .build()
            .expect("hazard curve");
        let correlation = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
            .knots([3.0, 7.0, 10.0, 15.0, 30.0].map(|k| (k, self.correlation)))
            .build()
            .expect("base correlation curve");
        let index = CreditIndexData::builder()
            .homogeneous(self.names, self.recovery)
            .index_credit_curve(Arc::new(hazard.clone()))
            .base_correlation_curve(Arc::new(correlation))
            .build()
            .expect("credit index");
        MarketContext::new()
            .insert(discount)
            .and_then(|m| m.insert(hazard))
            .and_then(|m| m.insert(Arc::clone(index.base_correlation_curve())))
            .and_then(|m| m.insert_credit_index(INDEX, index))
            .expect("market")
    }

    fn tranche(&self) -> CdsTranche {
        let terms = CdsTrancheParams::gaussian(
            INDEX,
            42,
            self.attach_pct,
            self.detach_pct,
            Money::new(self.notional, Currency::USD).expect("notional"),
            self.maturity,
            self.coupon_bp,
        )
        .expect("tranche terms");
        let schedule = ScheduleParams::new(ScheduleParamsInput {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::ShortFront,
            grid: GridMode::Natural,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
        })
        .expect("schedule terms");
        CdsTranche::new(
            self.id.as_str(),
            &terms,
            &schedule,
            CdsDateRegime::Standard,
            "USD-OIS",
            INDEX,
            PayReceive::Receive,
        )
        .expect("tranche")
    }
}

#[test]
fn mezzanine_tranche_value_and_correlation_delta_match_a_pool_model() {
    let suite: GoldenSuite<Case> =
        load_suite_from_path(data_path("valuations/tranche_risk.json")).expect("golden suite");
    assert_eq!(suite.meta.suite_id, "tranche_risk");
    assert_eq!(suite.cases.len(), 1);
    let tolerance = |key: &str| {
        suite.meta.extra["tolerance"][key]
            .as_f64()
            .expect("recorded tolerance")
    };
    for case in &suite.cases {
        let (market, tranche) = (case.market(), case.tranche());
        let pricer = CdsTranchePricer::new();
        let pv = pricer
            .price_tranche(&tranche, &market, case.as_of)
            .expect("tranche value")
            .amount();
        let delta = pricer
            .calculate_correlation_delta(&tranche, &market, case.as_of)
            .expect("correlation delta");
        assert!(
            (pv - case.pv).abs() <= tolerance("pv"),
            "{}: value {pv}, expected {}",
            case.id,
            case.pv
        );
        assert!(
            (delta - case.correlation_delta).abs() <= tolerance("correlation_delta"),
            "{}: correlation delta {delta}, expected {}",
            case.id,
            case.correlation_delta
        );
    }
}
