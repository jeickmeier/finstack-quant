//! Value, correlation delta and rate risk of index tranches against a NumPy pool model.
//!
//! `generate_tranche_risk.py`, beside the data, writes `tranche_risk.json`.

use std::collections::BTreeMap;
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
use finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
    CdsTranche, CdsTrancheParams, CdsTranchePricer,
};
use finstack_quant_valuations::instruments::{Instrument, PayReceive};
use finstack_quant_valuations::metrics::MetricId;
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
    side: PayReceive,
    correlation: f64,
    discount_interpolation: InterpStyle,
    discount_knots: Vec<(f64, f64)>,
    hazard_knots: Vec<(f64, f64)>,
    pv: f64,
    correlation_delta: f64,
    dv01: f64,
    key_rate_dv01: BTreeMap<String, f64>,
}

impl Case {
    fn market(&self) -> MarketContext {
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(self.as_of)
            .day_count(DayCount::Act365F)
            .interp(self.discount_interpolation)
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
            self.side,
        )
        .expect("tranche")
    }
}

#[test]
fn tranche_value_correlation_delta_and_rate_risk_match_a_pool_model() {
    let suite: GoldenSuite<Case> =
        load_suite_from_path(data_path("valuations/tranche_risk.json")).expect("golden suite");
    assert_eq!(suite.meta.suite_id, "tranche_risk");
    assert_eq!(suite.cases.len(), 3);
    let tolerance = |key: &str| {
        suite.meta.extra["tolerance"][key]
            .as_f64()
            .expect("recorded tolerance")
    };
    for case in &suite.cases {
        let (market, tranche) = (case.market(), case.tranche());
        let check = |label: &str, actual: f64, expected: f64, tolerance: f64| {
            assert!(
                (actual - expected).abs() <= tolerance,
                "{} {label}: {actual}, expected {expected}",
                case.id
            );
        };
        let priced = tranche
            .price_with_metrics(
                &market,
                case.as_of,
                &[MetricId::Dv01, MetricId::BucketedDv01],
                Default::default(),
            )
            .expect("tranche value and rate risk");
        check("value", priced.value.amount(), case.pv, tolerance("pv"));
        let measures = priced.get_measures();
        check(
            "DV01",
            measures[&MetricId::Dv01],
            case.dv01,
            tolerance("dv01"),
        );
        let key_rates: Vec<_> = measures
            .keys()
            .filter(|id| id.as_str().starts_with("bucketed_dv01::"))
            .collect();
        assert_eq!(key_rates.len(), case.key_rate_dv01.len());
        for (tenor, expected) in &case.key_rate_dv01 {
            let id = MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", tenor]);
            check(id.as_str(), measures[&id], *expected, tolerance("dv01"));
        }
        let delta = CdsTranchePricer::new()
            .calculate_correlation_delta(&tranche, &market, case.as_of)
            .expect("correlation delta");
        check(
            "correlation delta",
            delta,
            case.correlation_delta,
            tolerance("correlation_delta"),
        );
    }
}
