#[allow(dead_code, unused_imports)]
mod test_utils {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/support/attribution_test_utils.rs"
    ));
}

use finstack_quant_valuations::instruments::rates::cap_floor::RateOptionType;

use super::shifts::*;
use super::*;
use finstack_quant_core::Result;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::results::ValuationResult;
use indexmap::IndexMap;
use std::sync::{Arc, OnceLock};
use test_utils::TestInstrument;
use time::macros::date;

#[derive(Clone)]
struct SpotVolTestInstrument {
    id: String,
    value: Money,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    SpotVolTestInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl SpotVolTestInstrument {
    fn new(id: &str, value: Money) -> Self {
        Self {
            id: id.to_string(),
            value,
        }
    }
}

impl Instrument for SpotVolTestInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
        finstack_quant_valuations::pricer::InstrumentType::EquityOption
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn attributes(&self) -> &finstack_quant_core::types::Attributes {
        static ATTRS: OnceLock<finstack_quant_core::types::Attributes> = OnceLock::new();
        ATTRS.get_or_init(finstack_quant_core::types::Attributes::default)
    }

    fn attributes_mut(&mut self) -> &mut finstack_quant_core::types::Attributes {
        unreachable!("SpotVolTestInstrument::attributes_mut should not be called")
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations::instruments::MarketDependencies::new();
        deps.add_market_scalar_id("TEST-SPOT");
        deps.add_volatility_dependency(
            finstack_quant_valuations::instruments::VolatilityDependency::new(
                finstack_quant_core::types::CurveId::new("TEST-VOL"),
                Some(finstack_quant_core::types::PriceId::new("TEST-SPOT")),
                None,
            ),
        );
        Ok(deps)
    }

    fn base_value(&self, _market: &MarketContext, _as_of: Date) -> Result<Money> {
        Ok(self.value)
    }

    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        _metrics: &[MetricId],
        _options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        Ok(ValuationResult::stamped(
            self.id(),
            as_of,
            self.value(market, as_of)?,
        ))
    }
}

#[test]
fn test_metrics_based_carry_matches_theta() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new(
        "TEST-THETA",
        Money::from((1_000_i64, Currency::USD)),
    ));

    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::Theta, -5.0);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-THETA",
        as_of_t0,
        Money::from((1_000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-THETA",
        as_of_t1,
        Money::from((995_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &MarketContext::new(),
        &MarketContext::new(),
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    assert!((attribution.carry.amount() + 5.0).abs() < 1e-9);
    assert!((attribution.total_pnl.amount() + 5.0).abs() < 1e-9);
    assert!(attribution.residual_within_tolerance(Some(0.01), Some(0.01)));
}

/// A multi-day window without `ThetaPeriodDays` must fail closed: linear
/// coupon extrapolation is not allowed.
#[test]
fn metrics_based_carry_without_horizon_stamp_rejects_multi_day_window() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 20); // 5-day window
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new(
        "TEST-CARRY-NO-HORIZON",
        Money::from((1000_i64, Currency::USD)),
    ));

    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::CarryTotal, -5.0);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-CARRY-NO-HORIZON",
        as_of_t0,
        Money::from((1000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-CARRY-NO-HORIZON",
        as_of_t1,
        Money::from((975_i64, Currency::USD)),
        meta,
    );

    let err = attribute_pnl_metrics_based(
        &instrument,
        &MarketContext::new(),
        &MarketContext::new(),
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect_err("multi-day carry without theta_period_days must fail");
    assert!(
        err.to_string().contains("theta_period_days"),
        "error must require the horizon stamp, got: {err}"
    );

    // A 1-day window scales by 1 — no distortion, no note.
    let meta2 = finstack_quant_core::config::results_meta(&FinstackConfig::default());
    let mut measures_1d = IndexMap::new();
    measures_1d.insert(MetricId::CarryTotal, -5.0);
    measures_1d.insert(MetricId::FundingCost, 0.0);
    let val_t0_1d = ValuationResult::stamped_with_meta(
        "TEST-CARRY-NO-HORIZON",
        as_of_t0,
        Money::from((1000_i64, Currency::USD)),
        meta2.clone(),
    )
    .with_measures(measures_1d);
    let val_t1_1d = ValuationResult::stamped_with_meta(
        "TEST-CARRY-NO-HORIZON",
        date!(2025 - 01 - 16),
        Money::from((995_i64, Currency::USD)),
        meta2,
    );
    let attribution_1d = attribute_pnl_metrics_based(
        &instrument,
        &MarketContext::new(),
        &MarketContext::new(),
        &val_t0_1d,
        &val_t1_1d,
        as_of_t0,
        date!(2025 - 01 - 16),
    )
    .expect("metrics-based attribution should succeed");
    assert!((attribution_1d.carry.amount() + 5.0).abs() < 1e-9);
    assert!(
        !attribution_1d
            .meta
            .notes
            .iter()
            .any(|n| n.contains("assumed 1-day producer horizon")),
        "a 1-day window has no scaling distortion and must not be noted"
    );
}

#[test]
fn metrics_based_carry_matching_horizon_stamp_uses_metrics_as_is() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 20); // 5-day window
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new(
        "TEST-CARRY-MATCHED-HORIZON",
        Money::from((1000_i64, Currency::USD)),
    ));

    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::CarryTotal, -12.0);
    measures_t0.insert(MetricId::CouponIncome, 8.0);
    measures_t0.insert(MetricId::PullToPar, -15.0);
    measures_t0.insert(MetricId::RollDown, -5.0);
    measures_t0.insert(MetricId::FundingCost, 0.0);
    measures_t0.insert(MetricId::ThetaPeriodDays, 5.0);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-CARRY-MATCHED-HORIZON",
        as_of_t0,
        Money::from((1000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-CARRY-MATCHED-HORIZON",
        as_of_t1,
        Money::from((988_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &MarketContext::new(),
        &MarketContext::new(),
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("matched-horizon carry should succeed");

    assert!((attribution.carry.amount() + 12.0).abs() < 1e-9);
    let detail = attribution.carry_detail.expect("carry detail");
    assert_eq!(detail.coupon_income.expect("coupon").total.amount(), 8.0);
}

#[test]
fn production_carry_adds_back_funding_to_match_gross_total_pnl() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 20); // 5-day window
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new(
        "TEST-CARRY-MATCHED-HORIZON",
        Money::from((1000_i64, Currency::USD)),
    ));

    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::CarryTotal, -15.0);
    measures_t0.insert(MetricId::CouponIncome, 8.0);
    measures_t0.insert(MetricId::PullToPar, -15.0);
    measures_t0.insert(MetricId::RollDown, -5.0);
    measures_t0.insert(MetricId::FundingCost, 3.0);
    measures_t0.insert(MetricId::ThetaPeriodDays, 5.0);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-CARRY-MATCHED-HORIZON",
        as_of_t0,
        Money::from((1000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-CARRY-MATCHED-HORIZON",
        as_of_t1,
        Money::from((988_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &MarketContext::new(),
        &MarketContext::new(),
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("matched-horizon carry should succeed");

    assert!((attribution.carry.amount() + 12.0).abs() < 1e-9);
    assert!(attribution.residual.amount().abs() < 1e-9);
    let detail = attribution.carry_detail.expect("carry detail");
    assert_eq!(detail.funding_cost.unwrap().amount(), 3.);
    assert_eq!(detail.coupon_income.expect("coupon").total.amount(), 8.0);
}

#[test]
fn metrics_based_carry_mismatched_horizon_rejects_even_with_coupon() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 20); // 5-day window, 1-day producer
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new(
        "TEST-CARRY-MISMATCHED-HORIZON",
        Money::from((1000_i64, Currency::USD)),
    ));

    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::CarryTotal, -4.5);
    measures_t0.insert(MetricId::CouponIncome, 13.7);
    measures_t0.insert(MetricId::PullToPar, -8.2);
    measures_t0.insert(MetricId::RollDown, -10.0);
    measures_t0.insert(MetricId::FundingCost, 0.0);
    measures_t0.insert(MetricId::ThetaPeriodDays, 1.0);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-CARRY-MISMATCHED-HORIZON",
        as_of_t0,
        Money::from((1000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-CARRY-MISMATCHED-HORIZON",
        as_of_t1,
        Money::from((975_i64, Currency::USD)),
        meta,
    );

    let error = attribute_pnl_metrics_based(
        &instrument,
        &MarketContext::new(),
        &MarketContext::new(),
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect_err("coupon income does not make mismatched-horizon carry scalable");

    assert!(error.to_string().contains("matching theta_period_days"));
}

#[test]
fn metrics_based_missing_carry_metric_adds_note() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new(
        "TEST-MISSING-CARRY",
        Money::from((1000_i64, Currency::USD)),
    ));
    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-MISSING-CARRY",
        as_of_t0,
        Money::from((1000_i64, Currency::USD)),
        meta.clone(),
    );
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-MISSING-CARRY",
        as_of_t1,
        Money::from((1000_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &MarketContext::new(),
        &MarketContext::new(),
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    assert_eq!(attribution.carry.amount(), 0.0);
    assert!(
        attribution
            .meta
            .notes
            .iter()
            .any(|note| note.contains("neither CarryTotal nor Theta")),
        "missing carry inputs should be visible in notes: {:?}",
        attribution.meta.notes
    );
}

#[test]
fn test_metrics_based_carry_decomposition_populates_detail_fields() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new(
        "TEST-CARRY-DECOMP",
        Money::from((100_000_i64, Currency::USD)),
    ));

    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::Theta, -5.0);
    measures_t0.insert(MetricId::CarryTotal, -4.5);
    measures_t0.insert(MetricId::CouponIncome, 13.7);
    measures_t0.insert(MetricId::PullToPar, -8.2);
    measures_t0.insert(MetricId::RollDown, -10.0);
    measures_t0.insert(MetricId::FundingCost, 0.0);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-CARRY-DECOMP",
        as_of_t0,
        Money::from((100_000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-CARRY-DECOMP",
        as_of_t1,
        Money::new(99_995.5, Currency::USD).expect("valid money fixture"),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &MarketContext::new(),
        &MarketContext::new(),
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    let detail = attribution
        .carry_detail
        .expect("carry_detail should be populated");
    assert_eq!(attribution.carry.amount(), -4.5);
    assert_eq!(
        detail
            .coupon_income
            .as_ref()
            .expect("coupon income")
            .total
            .amount(),
        13.7
    );
    assert_eq!(detail.pull_to_par.expect("pull to par").amount(), -8.2);
    assert_eq!(
        detail.roll_down.as_ref().expect("roll down").total.amount(),
        -10.0
    );
    assert_eq!(detail.funding_cost.expect("funding cost").amount(), 0.0);

    // Partition check: populated sub-lines should sum to total.
    let comp = detail
        .coupon_income
        .as_ref()
        .map(|l| l.total.amount())
        .unwrap_or(0.0)
        + detail.pull_to_par.map(|m| m.amount()).unwrap_or(0.0)
        + detail
            .roll_down
            .as_ref()
            .map(|l| l.total.amount())
            .unwrap_or(0.0)
        - detail.funding_cost.map(|m| m.amount()).unwrap_or(0.0);
    assert!(
        (comp - detail.total.amount()).abs() < 1e-6,
        "carry lines should partition total: {comp} vs {}",
        detail.total.amount()
    );
}

#[test]
fn test_metrics_based_rates_bucketed_dv01() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new("TEST-RATES", Money::from((100_000_i64, Currency::USD)))
            .with_discount_curves(&["USD-OIS"]),
    );

    let market_t0 = MarketContext::new()
        .insert(make_flat_curve("USD-OIS", as_of_t0, 0.02))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(make_flat_curve("USD-OIS", as_of_t1, 0.0201))
        .expect("insert market curve");

    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::custom("bucketed_dv01::USD-OIS::5y"), -400.0);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-RATES",
        as_of_t0,
        Money::from((100_000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-RATES",
        as_of_t1,
        Money::from((99_600_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    assert!((attribution.rates_curves_pnl.amount() + 400.0).abs() < 1e-6);
    assert!(attribution.residual_within_tolerance(Some(0.1), Some(1.0)));
}

#[test]
fn inflation_attribution_uses_only_declared_market_dependencies() {
    use finstack_quant_core::market_data::term_structures::InflationCurve;

    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new("TEST-INFLATION", Money::from((100000_i64, Currency::USD)))
            .with_inflation_curves(&["US-CPI"]),
    );
    let curve = |id: &str, end_cpi: f64| {
        InflationCurve::builder(id)
            .base_date(as_of_t0)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .knots([(0.0, 100.0), (10.0, end_cpi)])
            .build()
            .expect("inflation curve")
    };
    let market_t0 = MarketContext::new()
        .insert(curve("US-CPI", 120.0))
        .expect("insert market curve")
        .insert(curve("EU-HICP", 120.0))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(curve("US-CPI", 120.12))
        .expect("insert market curve")
        .insert(curve("EU-HICP", 180.0))
        .expect("insert market curve");

    let mut measures = IndexMap::new();
    measures.insert(MetricId::Inflation01, 100.0);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());
    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-INFLATION",
        as_of_t0,
        Money::from((100000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-INFLATION",
        as_of_t1,
        Money::from((100100_i64, Currency::USD)),
        meta,
    );

    let expected_shift = measure_inflation_curve_shift_bp("US-CPI", &market_t0, &market_t1)
        .expect("US inflation shift");
    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("inflation attribution");

    assert!((attribution.inflation_curves_pnl.amount() - 100.0 * expected_shift).abs() < 1e-9);
}

#[test]
fn inflation_attribution_rejects_index_only_substitute_for_inflation01() {
    use finstack_quant_core::market_data::scalars::InflationIndex;

    let as_of_t0 = date!(2025 - 12 - 15);
    let as_of_t1 = date!(2026 - 01 - 15);
    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new(
            "TEST-INFLATION-INDEX",
            Money::from((100000_i64, Currency::USD)),
        )
        .with_inflation_curves(&["US-CPI"]),
    );
    let index = |include_new_print: bool| {
        let mut observations = vec![
            (date!(2025 - 01 - 01), 100.0),
            (date!(2025 - 12 - 01), 110.0),
        ];
        if include_new_print {
            observations.push((date!(2026 - 01 - 01), 112.0));
        }
        let knowledge_date = if include_new_print {
            as_of_t1
        } else {
            as_of_t0
        };
        InflationIndex::new(
            "US-CPI",
            observations
                .into_iter()
                .map(|(reference_month, value)| {
                    finstack_quant_core::market_data::scalars::InflationObservation {
                        reference_month,
                        value,
                        available_on: knowledge_date,
                    }
                })
                .collect(),
            Currency::USD,
            knowledge_date,
        )
        .expect("inflation index")
    };
    let market_t0 = MarketContext::new().insert_inflation_index(index(false));
    let market_t1 = MarketContext::new().insert_inflation_index(index(true));

    let mut measures = IndexMap::new();
    measures.insert(MetricId::Inflation01, 100.0);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());
    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-INFLATION-INDEX",
        as_of_t0,
        Money::from((100000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-INFLATION-INDEX",
        as_of_t1,
        Money::from((100100_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("index-only inflation attribution should record invalid diagnostic");

    assert!(attribution.result_invalid);
    assert_eq!(attribution.inflation_curves_pnl.amount(), 0.0);
    assert!(
        attribution
            .meta
            .notes
            .iter()
            .any(|note| note.contains("US-CPI")
                && note.contains("could not measure declared source")),
        "expected diagnostic note explaining unmeasurable inflation curve: {:?}",
        attribution.meta.notes
    );
}

#[test]
fn test_metric_id_new_variants() {
    // Test that new MetricId variants exist and serialize correctly
    assert_eq!(MetricId::IrConvexity.as_str(), "ir_convexity");
    assert_eq!(MetricId::SpreadGamma.as_str(), "spread_gamma");
    assert_eq!(MetricId::InflationConvexity.as_str(), "inflation_convexity");

    // Test that they're distinct from existing metrics
    assert_ne!(MetricId::IrConvexity.as_str(), MetricId::Convexity.as_str());
    assert_ne!(MetricId::SpreadGamma.as_str(), MetricId::Gamma.as_str());
}

#[test]
fn keyrates_preserve_nonstandard_and_fractional_coordinates() {
    use finstack_quant_core::types::CurveId;
    let measures = IndexMap::from([
        (MetricId::custom("bucketed_dv01::USD-OIS::1.4y"), -10.0),
        (MetricId::custom("bucketed_dv01::USD-OIS::4y"), -40.0),
        (MetricId::custom("bucketed_dv01::USD-OIS::9y"), -90.0),
    ]);
    let curves = [CurveId::new("USD-OIS")];
    let result = extract_keyrate_per_curve(&measures, &curves, "bucketed_dv01")
        .expect("all supplied coordinates are canonical");
    assert_eq!(
        result[&curves[0]],
        [(1.4, -10.0), (4.0, -40.0), (9.0, -90.0)]
    );
}

#[test]
fn keyrates_reject_partial_declared_curve_coverage() {
    use finstack_quant_core::types::CurveId;
    let measures = IndexMap::from([(MetricId::custom("bucketed_dv01::USD-OIS::5y"), -100.0)]);
    let curves = [CurveId::new("USD-OIS"), CurveId::new("USD-SOFR")];
    let error = extract_keyrate_per_curve(&measures, &curves, "bucketed_dv01")
        .expect_err("one recognized curve cannot make an incomplete family valid");
    assert!(error.to_string().contains("USD-SOFR"));
}

#[test]
fn keyrates_reject_unknown_and_duplicate_coordinates() {
    use finstack_quant_core::types::CurveId;
    let curves = [CurveId::new("USD-OIS")];
    for labels in [["5y", "unrecognized"], ["1y", "12m"]] {
        let measures = labels
            .into_iter()
            .map(|label| {
                (
                    MetricId::custom(format!("bucketed_dv01::USD-OIS::{label}")),
                    -1.0,
                )
            })
            .collect();
        assert!(extract_keyrate_per_curve(&measures, &curves, "bucketed_dv01").is_err());
    }
}

#[test]
fn credit_nonstandard_buckets_all_contribute_to_public_attribution() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    let base = date!(2025 - 01 - 15);
    // The USD CDS recipe uses ACT/360. Set exact tenor coordinates on
    // that clock so this fixture exercises the nonstandard integer buckets.
    let p1 = base + time::Duration::days(360);
    let p4 = base + time::Duration::days(4 * 360);
    let p9 = base + time::Duration::days(9 * 360);
    let instrument: Arc<dyn Instrument> = Arc::new(CreditCurvesTestInstrument::new(
        "NONSTANDARD-CREDIT",
        Money::from((100_000_i64, Currency::USD)),
        &["HZ"],
    ));
    // Moves are the opening contracts' par spreads on each curve, so the
    // closing curve is wider and both markets carry the recipe's discount.
    let discount = DiscountCurve::builder("D")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, (-0.3_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let opening_curve = exact_credit_recipe_curve(
        base,
        &[
            (p1, "CDS-1Y", 100.0),
            (p4, "CDS-4Y", 100.0),
            (p9, "CDS-9Y", 100.0),
        ],
    );
    let opening = MarketContext::new()
        .insert(discount.clone())
        .and_then(|market| market.insert(opening_curve.clone()))
        .expect("insert market curves");
    let closing = MarketContext::new()
        .insert(discount)
        .and_then(|market| {
            market.insert(exact_credit_recipe_curve_for_id(
                "HZ",
                base,
                0.025,
                &[
                    (p1, "CDS-1Y", 110.0),
                    (p4, "CDS-4Y", 110.0),
                    (p9, "CDS-9Y", 110.0),
                ],
            ))
        })
        .expect("insert market curves");
    let par = |market: &MarketContext| {
        finstack_quant_calibration::recalibration::hazard_pillar_par_spreads(
            &opening_curve,
            market,
            base,
        )
        .expect("par spreads")
    };
    let moves: Vec<f64> = par(&closing)
        .into_iter()
        .zip(par(&opening))
        .map(|(closing, opening)| closing.unwrap() - opening.unwrap())
        .collect();
    assert!(moves.iter().all(|movement| *movement > 0.0), "{moves:?}");
    let explained = -moves[0] - 40.0 * moves[1] - 90.0 * moves[2];
    // Verify exact intensity-diff / Hazard01 also works cleanly without fabricated par spreads
    let intensity_only = HazardCurve::builder("HZ-DIRECT")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .recovery_rate(0.4)
        .knots([(1.0, 0.02)])
        .build()
        .expect("hazard");
    let intensity_bumped = intensity_only
        .with_parallel_hazard_rate_bump_bp(10.0)
        .expect("direct intensity bump");
    let opening_direct = MarketContext::new()
        .insert(intensity_only)
        .expect("insert market curve");
    let closing_direct = MarketContext::new()
        .insert(intensity_bumped)
        .expect("insert market curve");
    assert!(
        measure_credit_curve_shift_bp(
            "HZ-DIRECT",
            &CreditMoveBasis {
                opening: &opening_direct,
                rolled: &opening_direct,
                closing: &closing_direct,
                as_of: base,
            },
        )
        .is_err(),
        "uncalibrated HazardCurve must not report fabricated par-spread shifts"
    );

    let measures = IndexMap::from([
        (MetricId::custom("bucketed_cs01::HZ::1y"), -1.0),
        (MetricId::custom("bucketed_cs01::HZ::4y"), -40.0),
        (MetricId::custom("bucketed_cs01::HZ::9y"), -90.0),
        (MetricId::Cs01, -131.0),
    ]);
    let val_t0 = ValuationResult::stamped(
        instrument.id(),
        base,
        Money::from((100_000_i64, Currency::USD)),
    )
    .with_measures(measures);
    let val_t1 = ValuationResult::stamped(
        instrument.id(),
        base,
        Money::new(100_000.0 + explained, Currency::USD).expect("closing value"),
    );
    let result = attribute_pnl_metrics_based(
        &instrument,
        &opening,
        &closing,
        &val_t0,
        &val_t1,
        base,
        base,
    )
    .expect("all three supplied credit coordinates are measurable");
    assert!((result.credit_curves_pnl.amount() - explained).abs() < 1e-8);
    assert!(result.residual.amount().abs() < 1e-6);
    assert!(!result.result_invalid);
}

fn intensity_curve(
    id: &str,
    knots: &[(f64, f64)],
) -> Result<finstack_quant_core::market_data::term_structures::HazardCurve> {
    finstack_quant_core::market_data::term_structures::HazardCurve::builder(id)
        .base_date(date!(2025 - 01 - 01))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .recovery_rate(0.4)
        .knots(knots.iter().copied())
        .build()
}

#[test]
fn conditioned_hazard_buckets_pair_the_original_ending_parameters() -> Result<()> {
    let as_of = date!(2027 - 01 - 01);
    let earlier = intensity_curve("H", &[(1., 0.01), (3., 0.02), (5., 0.03)])?;
    let later = intensity_curve("H", &[(1., 0.01), (3., 0.02), (5., 0.04)])?;
    let opening = MarketContext::new().insert(earlier.condition(as_of)?)?;
    let closing = MarketContext::new().insert(later.condition(as_of)?)?;
    let instrument: Arc<dyn Instrument> = Arc::new(CreditCurvesTestInstrument::new(
        "CONDITIONED",
        Money::from((1_000_i64, Currency::USD)),
        &["H"],
    ));
    let measures = IndexMap::from([
        (MetricId::custom("bucketed_hazard01::H::1y"), -1.0),
        (MetricId::custom("bucketed_hazard01::H::3y"), -2.0),
        (MetricId::Hazard01, -3.0),
    ]);
    let opening_value = ValuationResult::stamped(
        instrument.id(),
        as_of,
        Money::from((1_000_i64, Currency::USD)),
    );
    let closing_value = ValuationResult::stamped(
        instrument.id(),
        as_of,
        Money::from((800_i64, Currency::USD)),
    );
    let attribute = |measures| {
        attribute_pnl_metrics_based(
            &instrument,
            &opening,
            &closing,
            &opening_value.clone().with_measures(measures),
            &closing_value,
            as_of,
            as_of,
        )
    };
    let result = attribute(measures)?;
    assert!((result.credit_curves_pnl.amount() + 200.0).abs() < 1e-10);
    assert!(result.residual.amount().abs() < 1e-10);
    assert!(attribute(IndexMap::from([(MetricId::Hazard01, -3.0)])).is_err());
    Ok(())
}

#[test]
fn conditioned_hazard_endpoint_does_not_round_into_the_next_interval() -> Result<()> {
    use finstack_quant_valuations::metrics::format_key_rate_label;
    let as_of = date!(2025 - 01 - 01) + time::Duration::days(181);
    let end = 364.0 / 365.0;
    let opening_curve = intensity_curve("H", &[(end, 0.01), (2.0, 0.02)])?.condition(as_of)?;
    let closing_curve = intensity_curve("H", &[(end, 0.02), (2.0, 0.02)])?.condition(as_of)?;
    // Reconstructing the first endpoint by adding the offset selects the next segment.
    assert!(opening_curve.knots()[0] + 181.0 / 365.0 > end);
    let measures = opening_curve
        .knots()
        .iter()
        .map(|&tenor| {
            (
                MetricId::custom(format!(
                    "bucketed_hazard01::H::{}",
                    format_key_rate_label(tenor)
                )),
                1.0,
            )
        })
        .collect();
    let curves = [finstack_quant_core::types::CurveId::new("H")];
    let buckets = extract_hazard_intensity_keyrates(
        &measures,
        &curves,
        &MarketContext::new().insert(opening_curve)?,
        &MarketContext::new().insert(closing_curve)?,
    )?;
    assert!((buckets[&curves[0]][0].move_bp - 100.0).abs() < 1e-10);
    assert_eq!(buckets[&curves[0]][1].move_bp, 0.0);
    Ok(())
}

#[test]
fn conditioned_hazard_tail_keeps_the_last_source_parameter() -> Result<()> {
    let as_of = date!(2032 - 01 - 01);
    let opening = MarketContext::new()
        .insert(intensity_curve("H", &[(1., 0.01), (3., 0.02), (5., 0.03)])?.condition(as_of)?)?;
    let closing = MarketContext::new()
        .insert(intensity_curve("H", &[(1., 0.01), (3., 0.02), (5., 0.04)])?.condition(as_of)?)?;
    let curves = [finstack_quant_core::types::CurveId::new("H")];
    let measures = IndexMap::from([(MetricId::custom("bucketed_hazard01::H::1y"), 3.)]);
    let buckets = extract_hazard_intensity_keyrates(&measures, &curves, &opening, &closing)?;
    assert_eq!(buckets[&curves[0]].len(), 1);
    assert!((buckets[&curves[0]][0].move_bp - 100.).abs() < 1e-10);
    let different_tail = MarketContext::new()
        .insert(intensity_curve("H", &[(1., 0.01), (3., 0.02), (6., 0.04)])?.condition(as_of)?)?;
    assert!(
        extract_hazard_intensity_keyrates(&measures, &curves, &opening, &different_tail).is_err()
    );
    Ok(())
}

#[test]
fn hazard_buckets_require_complete_matching_parameter_grids() -> Result<()> {
    let earlier = intensity_curve("H", &[(1., 0.01), (3., 0.02)])?;
    let opening = MarketContext::new().insert(earlier)?;
    let curves = [finstack_quant_core::types::CurveId::new("H")];
    let short = IndexMap::from([(MetricId::custom("bucketed_hazard01::H::1y"), 1.)]);
    assert!(extract_hazard_intensity_keyrates(&short, &curves, &opening, &opening).is_err());
    let measures = IndexMap::from([
        (MetricId::custom("bucketed_hazard01::H::1y"), 1.),
        (MetricId::custom("bucketed_hazard01::H::3y"), 2.),
    ]);
    let different =
        MarketContext::new().insert(intensity_curve("H", &[(1., 0.01), (4., 0.02)])?)?;
    assert!(extract_hazard_intensity_keyrates(&measures, &curves, &opening, &different).is_err());
    assert!(measure_parallel_hazard_shift_bp(&curves, &opening, &different).is_err());
    Ok(())
}

#[test]
fn parallel_hazard_shift_requires_one_amplitude_across_curves() -> Result<()> {
    use finstack_quant_core::types::CurveId;
    let a = intensity_curve("A", &[(1., 0.01), (3., 0.02)])?;
    let b = intensity_curve("B", &[(2., 0.03), (4., 0.04)])?;
    let opening = MarketContext::new().insert(a.clone())?.insert(b.clone())?;
    let a_up = a.with_parallel_hazard_rate_bump_bp(25.)?;
    let curves = [CurveId::new("A"), CurveId::new("B")];
    let both_up = MarketContext::new()
        .insert(a_up.clone())?
        .insert(b.with_parallel_hazard_rate_bump_bp(25.)?)?;
    assert!((measure_parallel_hazard_shift_bp(&curves, &opening, &both_up)? - 25.).abs() < 1e-10);
    let opposed = MarketContext::new()
        .insert(a_up.clone())?
        .insert(b.with_parallel_hazard_rate_bump_bp(-25.)?)?;
    assert!(measure_parallel_hazard_shift_bp(&curves, &opening, &opposed).is_err());
    let missing = MarketContext::new().insert(a_up)?;
    assert!(measure_parallel_hazard_shift_bp(&curves, &opening, &missing).is_err());
    Ok(())
}

#[test]
fn parallel_hazard_shift_distinguishes_moves_that_round_to_the_same_bp() -> Result<()> {
    let curves = [finstack_quant_core::types::CurveId::new("H")];
    let opening = MarketContext::new().insert(intensity_curve("H", &[(1., 1.), (2., 1.)])?)?;
    let closing =
        MarketContext::new().insert(intensity_curve("H", &[(1., 1e-20), (2., 2e-20)])?)?;
    assert!(measure_parallel_hazard_shift_bp(&curves, &opening, &closing).is_err());

    let opening = MarketContext::new().insert(intensity_curve("H", &[(1., 1.)])?)?;
    let closing = MarketContext::new().insert(intensity_curve("H", &[(1., 1e-20)])?)?;
    let shift = measure_parallel_hazard_shift_bp(&curves, &opening, &closing)?;
    assert!((shift + 10_000.0).abs() < 1e-10);
    Ok(())
}

fn exact_credit_recipe_curve(
    base: Date,
    quotes: &[(Date, &str, f64)],
) -> finstack_quant_core::market_data::term_structures::HazardCurve {
    exact_credit_recipe_curve_for_id("HZ", base, 0.02, quotes)
}

fn exact_credit_recipe_curve_for_id(
    curve_id: &str,
    base: Date,
    hazard_rate: f64,
    quotes: &[(Date, &str, f64)],
) -> finstack_quant_core::market_data::term_structures::HazardCurve {
    use finstack_quant_calibration::CalibrationMethod;
    use finstack_quant_calibration::api::schema::HazardCurveParams;
    use finstack_quant_calibration::quotes::{CdsQuote, Pillar, QuoteId};
    use finstack_quant_core::dates::DayCountContext;
    use finstack_quant_core::market_data::term_structures::{
        HazardCalibrationInput, HazardCalibrationRecipe, HazardCurve, Seniority,
    };
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
    let convention = CdsConventionKey {
        currency: Currency::USD,
        doc_clause: CdsDocClause::IsdaNa,
    };
    let day_count =
        finstack_quant_valuations::market::conventions::ConventionRegistry::try_global()
            .expect("convention registry")
            .resolve_cds(&convention)
            .expect("USD ISDA-NA conventions")
            .day_count;
    let inputs: Vec<_> = quotes
        .iter()
        .map(|(date, id, spread)| {
            let quote = CdsQuote::CdsParSpread {
                id: QuoteId::new(*id),
                entity: "ENTITY".into(),
                convention: convention.clone(),
                pillar: Pillar::Date(*date),
                spread_bp: *spread,
                recovery_rate: 0.4,
            };
            HazardCalibrationInput {
                quote: serde_json::to_value(quote).expect("quote serialization"),
                pillar_date: *date,
                pillar_time: day_count
                    .year_fraction(base, *date, DayCountContext::default())
                    .expect("pillar time"),
            }
        })
        .collect();
    let params = HazardCurveParams {
        curve_id: CurveId::new(curve_id),
        entity: "ENTITY".into(),
        seniority: Seniority::Senior,
        currency: Currency::USD,
        base_date: base,
        discount_curve_id: CurveId::new("D"),
        recovery_rate: 0.4,
        notional: 1.0,
        method: CalibrationMethod::Bootstrap,
        doc_clause: Some("isda_na".into()),
        cds_valuation_convention: None,
    };
    let recipe = HazardCalibrationRecipe::new(
        serde_json::to_value(params).expect("parameters"),
        inputs.clone(),
        inputs.clone(),
        serde_json::to_value(finstack_quant_calibration::CalibrationConfig::default())
            .expect("policy"),
    )
    .expect("complete replay contract");
    HazardCurve::builder(curve_id)
        .base_date(base)
        .day_count(day_count)
        .recovery_rate(0.4)
        .knots(inputs.iter().map(|input| (input.pillar_time, hazard_rate)))
        .hazard_calibration(recipe)
        .build()
        .expect("recipe fixture")
}

#[test]
fn credit_duplicate_display_labels_match_exact_quote_id_and_pillar() {
    use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::recalibration::RecalibrationProvider;
    let base = date!(2025 - 01 - 15);
    let first = date!(2026 - 03 - 20);
    let second = date!(2026 - 03 - 23);
    let source =
        exact_credit_recipe_curve(base, &[(first, "FIRST", 100.0), (second, "SECOND", 200.0)]);
    let provider = CachedRecalibrationProvider::default();
    let coordinates = provider
        .hazard_spread_risk_buckets(&source)
        .expect("typed coordinates");
    let labels: Vec<_> = coordinates
        .iter()
        .map(|bucket| bucket.get_metric_label(&coordinates))
        .collect();
    assert!(labels.iter().all(|label| label.starts_with("14m@")));
    let measures = IndexMap::from([
        (
            MetricId::custom(format!("bucketed_cs01::HZ::{}", labels[0])),
            -1.0,
        ),
        (
            MetricId::custom(format!("bucketed_cs01::HZ::{}", labels[1])),
            -40.0,
        ),
    ]);
    let discount = DiscountCurve::builder("D")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, (-0.3_f64).exp())])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let opening = MarketContext::new()
        .insert(discount.clone())
        .and_then(|market| market.insert(source.clone()))
        .expect("insert market curves");
    // The closing curve is wider; its own quotes are irrelevant: moves are
    // the par spreads of the opening contracts on each curve.
    let closing = MarketContext::new()
        .insert(discount)
        .and_then(|market| {
            market.insert(exact_credit_recipe_curve_for_id(
                "HZ",
                base,
                0.025,
                &[(first, "OTHER", 1.0), (second, "IDS", 2.0)],
            ))
        })
        .expect("insert market curves");
    let curves = [CurveId::new("HZ")];
    let basis = CreditMoveBasis {
        opening: &opening,
        rolled: &opening,
        closing: &closing,
        as_of: base,
    };
    let matched = extract_credit_keyrates(&measures, &curves, &opening, &basis, &provider)
        .expect("buckets pair by pillar date");
    let result = &matched[&curves[0]];
    assert_eq!(
        result
            .iter()
            .map(|bucket| bucket.quote_index)
            .collect::<Vec<_>>(),
        [Some(0), Some(1)]
    );
    let par = |market: &MarketContext| {
        finstack_quant_calibration::recalibration::hazard_pillar_par_spreads(&source, market, base)
            .expect("par spreads")
    };
    let expected: Vec<f64> = par(&closing)
        .into_iter()
        .zip(par(&opening))
        .map(|(closing, opening)| closing.unwrap() - opening.unwrap())
        .collect();
    assert_eq!(
        result
            .iter()
            .map(|bucket| bucket.move_bp)
            .collect::<Vec<_>>(),
        expected
    );
    assert!(
        expected.iter().all(|movement| *movement > 0.0),
        "{expected:?}"
    );
    assert_eq!(
        result
            .iter()
            .map(|bucket| bucket.tenor_years)
            .collect::<Vec<_>>(),
        coordinates
            .iter()
            .map(|bucket| bucket.pillar_time)
            .collect::<Vec<_>>()
    );
    let explained: f64 = result
        .iter()
        .map(|bucket| bucket.sensitivity * bucket.move_bp)
        .sum();

    let instrument: Arc<dyn Instrument> = Arc::new(CreditCurvesTestInstrument::new(
        "EXACT-CREDIT",
        Money::from((100_000_i64, Currency::USD)),
        &["HZ"],
    ));
    let valuation_t0 = ValuationResult::stamped(
        instrument.id(),
        base,
        Money::from((100_000_i64, Currency::USD)),
    )
    .with_measures(measures.clone());
    let valuation_t1 = ValuationResult::stamped(
        instrument.id(),
        base,
        Money::new(100_000.0 + explained, Currency::USD).expect("closing value"),
    );
    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &opening,
        &closing,
        &valuation_t0,
        &valuation_t1,
        base,
        base,
    )
    .expect("exact quote-space risks reach public attribution");
    assert!((attribution.credit_curves_pnl.amount() - explained).abs() < 1e-8);
    assert!(attribution.residual.amount().abs() < 1e-6);
    assert!(!attribution.result_invalid);

    let mut incomplete = measures.clone();
    incomplete.shift_remove_index(1);
    assert!(extract_credit_keyrates(&incomplete, &curves, &opening, &basis, &provider).is_err());
    let no_curve = MarketContext::new();
    let missing = CreditMoveBasis {
        closing: &no_curve,
        ..basis
    };
    assert!(extract_credit_keyrates(&measures, &curves, &opening, &missing, &provider).is_err());
}

#[test]
fn direct_hazard_attribution_rejects_mismatched_bus252_calendars() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    let base = date!(2025 - 11 - 26);
    // Both markets have the same complete parameter grid. Only the calendar
    // that maps a year of 252 business days to civil dates differs.
    let snapshot = |calendar: &str| {
        let curve = HazardCurve::builder("HZ")
            .base_date(base)
            .day_count(DayCount::Bus252)
            .calendar_id(calendar)
            .recovery_rate(0.4)
            .knots([(1.0, 0.03)])
            .build()
            .unwrap();
        MarketContext::new().insert(curve).unwrap()
    };
    let open = snapshot("usny");
    let close = snapshot("gblo");
    let value = Money::from((100_000_i64, Currency::USD));
    let inst: Arc<dyn Instrument> =
        Arc::new(CreditCurvesTestInstrument::new("CREDIT", value, &["HZ"]));
    let closing = ValuationResult::stamped(inst.id(), base, value);
    for sensitivity in [
        MetricId::Hazard01,
        MetricId::custom("bucketed_hazard01::HZ::1y"),
    ] {
        let opening = ValuationResult::stamped(inst.id(), base, value)
            .with_measures(IndexMap::from([(sensitivity, 50.0)]));
        let error =
            attribute_pnl_metrics_based(&inst, &open, &close, &opening, &closing, base, base)
                .unwrap_err();
        assert!(error.to_string().contains("incompatible Bus/252 calendars"));
    }
    // No direct intensity risk was requested. Optional movement diagnostics
    // skip this incompatible clock, as they do for different source dates.
    assert!(
        attribute_pnl_metrics_based(&inst, &open, &close, &closing, &closing, base, base).is_ok()
    );
}

/// `Vanna` (∂²V/∂S_abs∂σ, per unit spot per vol point) must NOT be used as
/// a fallback for `CrossGammaSpotVol` in attribution because their unit
/// conventions differ by a factor of S₀ / 100.  When only `Vanna` is present (no
/// `CrossGammaSpotVol`), the Spot×Vol cross P&L must be zero (goes to
/// residual) rather than silently mis-scaled.
#[test]
fn test_vanna_alone_does_not_produce_spot_vol_cross_pnl() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(SpotVolTestInstrument::new(
        "TEST-SPOT-VOL",
        Money::from((100_i64, Currency::USD)),
    ));

    let surface_t0 = VolSurface::builder("TEST-VOL")
        .expiries(&[1.0])
        .secondary_values(&[100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20])
        .build()
        .expect("test vol surface should build");
    let surface_t1 = VolSurface::builder("TEST-VOL")
        .expiries(&[1.0])
        .secondary_values(&[100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.21])
        .build()
        .expect("test vol surface should build");

    let market_t0 = MarketContext::new()
        .insert_price(
            "TEST-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_surface(surface_t0);
    let market_t1 = MarketContext::new()
        .insert_price(
            "TEST-SPOT",
            MarketScalar::unitless(110.0).expect("valid scalar"),
        )
        .insert_surface(surface_t1);

    // Only Vanna is present — NO CrossGammaSpotVol.
    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::Vega, 2.0);
    measures_t0.insert(MetricId::Vanna, 3.0);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-SPOT-VOL",
        as_of_t0,
        Money::from((100_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-SPOT-VOL",
        as_of_t1,
        Money::from((132_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    // Vol P&L: Vega × Δσ_pct_pt = 2.0 × 1.0 = 2.0
    assert!((attribution.vol_pnl.amount() - 2.0).abs() < 1e-9);
    // Spot×Vol cross P&L must be zero: Vanna is not a valid substitute for
    // CrossGammaSpotVol (wrong unit convention).
    assert!(
        attribution.cross_factor_pnl.amount().abs() < 1e-9,
        "cross_factor_pnl should be zero when only Vanna is available (not CrossGammaSpotVol); \
         got {}",
        attribution.cross_factor_pnl.amount()
    );
    // cross_factor_detail should be None (no cross terms found).
    assert!(
        attribution.cross_factor_detail.is_none(),
        "cross_factor_detail should be None when no CrossGamma metrics are present"
    );
}

#[test]
fn hw1f_cap_surface_shock_does_not_affect_explicit_parameter_pricing() {
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::bumps::{
        BumpMode, BumpSpec, BumpType, BumpUnits, MarketBump,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations::instruments::PricingOptions;
    use finstack_quant_valuations::instruments::rates::cap_floor::{CapFloor, CapFloorVolType};
    use finstack_quant_valuations::pricer::ModelKey;

    let as_of_t0 = date!(2024 - 01 - 01);
    let as_of_t1 = date!(2024 - 01 - 02);
    let mut cap = CapFloor::new(
        finstack_quant_valuations::instruments::rates::cap_floor::CapFloorParams {
            id: "HW-SURFACE-CAP".into(),
            rate_option_type: RateOptionType::Cap,
            notional: Money::from((1000000_i64, Currency::USD)),
            strike: 0.05,
            start_date: date!(2024 - 04 - 01),
            maturity: date!(2029 - 04 - 01),
            frequency: Some(Tenor::quarterly()),
            day_count: DayCount::Act365F,
            discount_curve_id: "USD-OIS".into(),
            index_id: None,
            forward_curve_id: "USD-LIBOR-3M".into(),
            vol_surface_id: "USD-CAP-VOL".into(),
        },
    )
    .expect("cap");
    cap.vol_type = CapFloorVolType::Normal;
    cap.instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.03);
    cap.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);

    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of_t0)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, (-0.05_f64 * 10.0).exp())])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount");
    let forward =
        ForwardCurve::flat("USD-LIBOR-3M", as_of_t0, 0.05, DayCount::Act365F).expect("forward");
    let surface = VolSurface::builder("USD-CAP-VOL")
        .expiries(&[0.25, 1.0, 5.0, 10.0])
        .secondary_values(&[0.05])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::Normal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.010])
        .row(&[0.010])
        .row(&[0.010])
        .row(&[0.010])
        .build()
        .expect("surface");
    let market_t0 = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
        .insert_surface(surface);
    let market_t1 = market_t0
        .bump([MarketBump::VolSurface {
            id: CurveId::from("USD-CAP-VOL"),
            spec: BumpSpec {
                mode: BumpMode::Multiplicative,
                units: BumpUnits::Factor,
                value: 1.10,
                bump_type: BumpType::Parallel,
            },
        }])
        .expect("vol shock");
    let options = PricingOptions::default().with_model(ModelKey::HullWhite1F);
    let err = cap
        .price_with_metrics(&market_t0, as_of_t0, &[MetricId::Vega], options.clone())
        .expect_err("HullWhite1F cap pricing must reject surface vega");
    assert!(
        err.to_string().contains("hw_sigma_vega"),
        "expected hw_sigma_vega guidance, got: {err}"
    );

    let metrics: [MetricId; 0] = [];
    let val_t0 = cap
        .price_with_metrics(&market_t0, as_of_t0, &metrics, options.clone())
        .expect("t0 price");
    let val_t0_shocked = cap
        .price_with_metrics(&market_t1, as_of_t0, &metrics, options.clone())
        .expect("t0 shocked price");
    assert!(
        (val_t0_shocked.value.amount() - val_t0.value.amount()).abs() < 1e-12,
        "explicit-parameter HW1F PV must be invariant to surface shocks: {} vs {}",
        val_t0.value.amount(),
        val_t0_shocked.value.amount()
    );
    let val_t1 = cap
        .price_with_metrics(&market_t1, as_of_t1, &metrics, options)
        .expect("t1 price");
    let instrument: Arc<dyn Instrument> = Arc::new(cap);

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("attribution");

    assert!(
        attribution.vol_pnl.amount().abs() < 1e-12,
        "a surface-only move must have zero HW1F vol P&L when parameters are explicit"
    );
}

/// Regression test: `CrossGammaSpotVol` (in pct-spot × vol-point units,
/// produced by `CrossFactorCalculator`) multiplied by `avg_spot_shift_pct`
/// and `avg_vol_shift_abs` must give the correct cross P&L.
///
/// Setup:
///   S₀ = 100, S₁ = 110  → avg_spot_shift_pct = 10.0 (pct-pt)
///   σ₀ = 0.20, σ₁ = 0.21 → avg_vol_shift_abs = 1.0 (vol-pt)
///   CrossGammaSpotVol = 0.005 ($ per pct-pt spot per vol-pt)
///
/// Expected cross P&L = 0.005 × 10.0 × 1.0 = 0.05
#[test]
fn test_cross_gamma_spot_vol_uses_pct_spot_move() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(SpotVolTestInstrument::new(
        "TEST-SPOT-VOL-CGAMMA",
        Money::from((100_i64, Currency::USD)),
    ));

    let surface_t0 = VolSurface::builder("TEST-VOL")
        .expiries(&[1.0])
        .secondary_values(&[100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20])
        .build()
        .expect("test vol surface should build");
    let surface_t1 = VolSurface::builder("TEST-VOL")
        .expiries(&[1.0])
        .secondary_values(&[100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.21])
        .build()
        .expect("test vol surface should build");

    let market_t0 = MarketContext::new()
        .insert_price(
            "TEST-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_surface(surface_t0);
    let market_t1 = MarketContext::new()
        .insert_price(
            "TEST-SPOT",
            MarketScalar::unitless(110.0).expect("valid scalar"),
        )
        .insert_surface(surface_t1);

    // CrossGammaSpotVol is explicitly present (pct-spot × vol-point units).
    // Vanna is also set to a different value to confirm it is NOT used.
    let cross_gamma_spot_vol = 0.005_f64; // $ per pct-pt spot per vol-pt
    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::Vega, 2.0);
    measures_t0.insert(MetricId::Vanna, 999.0); // must be ignored
    measures_t0.insert(MetricId::CrossGammaSpotVol, cross_gamma_spot_vol);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-SPOT-VOL-CGAMMA",
        as_of_t0,
        Money::from((100_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-SPOT-VOL-CGAMMA",
        as_of_t1,
        Money::new(102.07, Currency::USD).expect("valid money fixture"), // arbitrary end value
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    // avg_spot_shift_pct = (110/100 - 1) × 100 = 10.0
    // avg_vol_shift_abs  = (0.21 - 0.20) × 100 = 1.0
    // expected cross P&L = 0.005 × 10.0 × 1.0 = 0.05
    let expected_cross_pnl = cross_gamma_spot_vol * 10.0 * 1.0;
    assert!(
        (attribution.cross_factor_pnl.amount() - expected_cross_pnl).abs() < 1e-9,
        "cross P&L should be {expected_cross_pnl} (pct-spot units); got {}",
        attribution.cross_factor_pnl.amount()
    );
    let detail = attribution
        .cross_factor_detail
        .expect("cross factor detail should be populated");
    let spot_vol_entry = detail
        .by_pair
        .get("Spot×Vol")
        .expect("Spot×Vol entry should be present");
    assert!(
        (spot_vol_entry.amount() - expected_cross_pnl).abs() < 1e-9,
        "Spot×Vol detail should be {expected_cross_pnl}; got {}",
        spot_vol_entry.amount()
    );
}

/// Test instrument exposing a credit-curve dependency and a vol-surface
/// dependency (the convertible shape) so the Credit×Vol cross term can be
/// exercised without a full convertible pricer.
#[derive(Clone)]
struct CreditVolTestInstrument {
    id: String,
    value: Money,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    CreditVolTestInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl CreditVolTestInstrument {
    fn new(id: &str, value: Money) -> Self {
        Self {
            id: id.to_string(),
            value,
        }
    }
}

impl Instrument for CreditVolTestInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
        finstack_quant_valuations::pricer::InstrumentType::Convertible
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn attributes(&self) -> &finstack_quant_core::types::Attributes {
        static ATTRS: OnceLock<finstack_quant_core::types::Attributes> = OnceLock::new();
        ATTRS.get_or_init(finstack_quant_core::types::Attributes::default)
    }

    fn attributes_mut(&mut self) -> &mut finstack_quant_core::types::Attributes {
        unreachable!("CreditVolTestInstrument::attributes_mut should not be called")
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations::instruments::MarketDependencies::new();
        deps.add_credit_curve(finstack_quant_core::types::CurveId::new("ACME-HAZ"));
        deps.add_volatility_dependency(
            finstack_quant_valuations::instruments::VolatilityDependency::new(
                finstack_quant_core::types::CurveId::new("TEST-VOL"),
                None,
                None,
            ),
        );
        Ok(deps)
    }

    fn base_value(&self, _market: &MarketContext, _as_of: Date) -> Result<Money> {
        Ok(self.value)
    }

    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        _metrics: &[MetricId],
        _options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        Ok(ValuationResult::stamped(
            self.id(),
            as_of,
            self.value(market, as_of)?,
        ))
    }
}

/// Audit fix: `CrossGammaCreditVol` (bp-credit × vol-point units) must be
/// consumed by the cross-factor block — a convertible's credit-vol
/// cross-gamma previously flowed silently into the residual.
///
/// Setup:
///   hazard 0.02 → 0.03 (par-spread move measured by
///   `measure_credit_curve_shift`, same value asserted here)
///   σ 0.20 → 0.21 → avg_vol_shift_abs = 1.0 vol-pt
///   CrossGammaCreditVol = 0.005 ($ per bp-credit per vol-pt)
#[test]
fn test_cross_gamma_credit_vol_pairs_bp_and_vol_points() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(CreditVolTestInstrument::new(
        "TEST-CREDIT-VOL-CGAMMA",
        Money::from((100_i64, Currency::USD)),
    ));

    let pillar_5y = date!(2030 - 01 - 15);
    let hazard = |as_of: Date, h: f64| {
        exact_credit_recipe_curve_for_id(
            "ACME-HAZ",
            as_of,
            h,
            &[(pillar_5y, "ACME-5Y", h * 0.6 * 1e4)],
        )
    };
    let surface = |vol: f64| {
        VolSurface::builder("TEST-VOL")
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[vol])
            .build()
            .expect("test vol surface should build")
    };

    // The recipe's discount curve prices the par spreads credit moves are
    // measured in.
    let discount = |as_of: Date| {
        DiscountCurve::builder("D")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (10.0, (-0.3_f64).exp())])
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount")
    };
    let market_t0 = MarketContext::new()
        .insert(discount(as_of_t0))
        .and_then(|market| market.insert(hazard(as_of_t0, 0.02)))
        .expect("insert market curves")
        .insert_surface(surface(0.20));
    let market_t1 = MarketContext::new()
        .insert(discount(as_of_t1))
        .and_then(|market| market.insert(hazard(as_of_t1, 0.03)))
        .expect("insert market curves")
        .insert_surface(surface(0.21));

    // The same signed par-spread move the attribution preamble measures.
    let rolled = market_t0
        .condition(as_of_t1)
        .expect("rolled opening market");
    let credit_shift_bp = measure_credit_curve_shift_bp(
        "ACME-HAZ",
        &CreditMoveBasis {
            opening: &market_t0,
            rolled: &rolled,
            closing: &market_t1,
            as_of: as_of_t1,
        },
    )
    .expect("credit curve shift should be measurable");
    assert!(
        credit_shift_bp > 0.0,
        "hazard widening must produce a positive par-spread move"
    );

    let cross_gamma_credit_vol = 0.005_f64; // $ per bp-credit per vol-pt
    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::CrossGammaCreditVol, cross_gamma_credit_vol);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-CREDIT-VOL-CGAMMA",
        as_of_t0,
        Money::from((100_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-CREDIT-VOL-CGAMMA",
        as_of_t1,
        Money::from((101_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    // avg_vol_shift_abs = (0.21 − 0.20) × 100 = 1.0 vol-pt
    let expected_cross_pnl = cross_gamma_credit_vol * credit_shift_bp * 1.0;
    let detail = attribution
        .cross_factor_detail
        .expect("cross factor detail should be populated");
    let credit_vol_entry = detail
        .by_pair
        .get("Credit×Vol")
        .expect("Credit×Vol entry should be present");
    assert!(
        (credit_vol_entry.amount() - expected_cross_pnl).abs() < 1e-9,
        "Credit×Vol detail should be {expected_cross_pnl}; got {}",
        credit_vol_entry.amount()
    );
    assert!(
        (attribution.cross_factor_pnl.amount() - expected_cross_pnl).abs() < 1e-9,
        "cross P&L total should equal the Credit×Vol term; got {}",
        attribution.cross_factor_pnl.amount()
    );
}

/// Test instrument declaring a configurable list of credit-curve dependencies.
#[derive(Clone)]
struct CreditCurvesTestInstrument {
    id: String,
    value: Money,
    credit_curves: Vec<String>,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    CreditCurvesTestInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl CreditCurvesTestInstrument {
    fn new(id: &str, value: Money, credit_curves: &[&str]) -> Self {
        Self {
            id: id.to_string(),
            value,
            credit_curves: credit_curves.iter().map(|s| (*s).to_string()).collect(),
        }
    }
}

impl Instrument for CreditCurvesTestInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
        finstack_quant_valuations::pricer::InstrumentType::Bond
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn attributes(&self) -> &finstack_quant_core::types::Attributes {
        static ATTRS: OnceLock<finstack_quant_core::types::Attributes> = OnceLock::new();
        ATTRS.get_or_init(finstack_quant_core::types::Attributes::default)
    }

    fn attributes_mut(&mut self) -> &mut finstack_quant_core::types::Attributes {
        unreachable!("CreditCurvesTestInstrument::attributes_mut should not be called")
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations::instruments::MarketDependencies::new();
        for curve in &self.credit_curves {
            deps.add_credit_curve(finstack_quant_core::types::CurveId::new(curve.clone()));
        }
        Ok(deps)
    }

    fn base_value(&self, _market: &MarketContext, _as_of: Date) -> Result<Money> {
        Ok(self.value)
    }

    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        _metrics: &[MetricId],
        _options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        Ok(ValuationResult::stamped(
            self.id(),
            as_of,
            self.value(market, as_of)?,
        ))
    }
}

/// Audit Major (credit.rs): a non-empty per-tenor `bucketed_cs01` map must NOT
/// unconditionally set `credit_has_data = true` — when every keyrate curve is
/// skipped (shift unmeasurable), the aggregate `Cs01 × avg(Δs)` fallback must
/// still run. Fixture: MISSING-HAZ carries per-tenor CS01 but is absent from
/// Missing supplied bucket endpoints must fail instead of silently taking
/// aggregate CS01 on a different subset of the declared credit curves.
#[test]
fn credit_rejects_unmeasurable_supplied_keyrate_curves() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(CreditCurvesTestInstrument::new(
        "TEST-CREDIT-FALLBACK",
        Money::from((100_000_i64, Currency::USD)),
        &["MISSING-HAZ", "ACME-HAZ"],
    ));

    let pillar_5y = date!(2030 - 01 - 15);
    let hazard = |as_of: Date, h: f64| {
        exact_credit_recipe_curve_for_id(
            "ACME-HAZ",
            as_of,
            h,
            &[(pillar_5y, "ACME-5Y", h * 0.6 * 1e4)],
        )
    };
    // MISSING-HAZ is deliberately absent from both markets: its per-tenor
    // shift is unmeasurable, so the key-rate loop skips it.
    let market_t0 = MarketContext::new()
        .insert(hazard(as_of_t0, 0.02))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(hazard(as_of_t1, 0.03))
        .expect("insert market curve");

    let aggregate_cs01 = -50.0_f64;
    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::custom("bucketed_cs01::MISSING-HAZ::5y"), -30.0);
    measures_t0.insert(MetricId::Cs01, aggregate_cs01);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-CREDIT-FALLBACK",
        as_of_t0,
        Money::from((100_000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-CREDIT-FALLBACK",
        as_of_t1,
        Money::from((95_000_i64, Currency::USD)),
        meta,
    );

    let error = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect_err("missing supplied credit curve cannot be attributed");
    assert!(error.to_string().contains("MISSING-HAZ"));
}

/// Test instrument declaring TWO spot (market-scalar) dependencies, in
/// declaration order FLAT-SPOT then REAL-SPOT.
#[derive(Clone)]
struct MultiSpotTestInstrument {
    id: String,
    value: Money,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    MultiSpotTestInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl MultiSpotTestInstrument {
    fn new(id: &str, value: Money) -> Self {
        Self {
            id: id.to_string(),
            value,
        }
    }
}

impl Instrument for MultiSpotTestInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn id(&self) -> &str {
        &self.id
    }

    fn key(&self) -> finstack_quant_valuations::pricer::InstrumentType {
        finstack_quant_valuations::pricer::InstrumentType::EquityOption
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn attributes(&self) -> &finstack_quant_core::types::Attributes {
        static ATTRS: OnceLock<finstack_quant_core::types::Attributes> = OnceLock::new();
        ATTRS.get_or_init(finstack_quant_core::types::Attributes::default)
    }

    fn attributes_mut(&mut self) -> &mut finstack_quant_core::types::Attributes {
        unreachable!("MultiSpotTestInstrument::attributes_mut should not be called")
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations::instruments::MarketDependencies::new();
        deps.add_market_scalar_id("FLAT-SPOT");
        deps.add_market_scalar_id("REAL-SPOT");
        Ok(deps)
    }

    fn base_value(&self, _market: &MarketContext, _as_of: Date) -> Result<Money> {
        Ok(self.value)
    }

    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        _metrics: &[MetricId],
        _options: finstack_quant_valuations::instruments::PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        Ok(ValuationResult::stamped(
            self.id(),
            as_of,
            self.value(market, as_of)?,
        ))
    }
}

/// Aggregate Delta and cross-Gamma use the first declared scalar, matching the
/// canonical sensitivity producer even when another scalar moves more.
#[test]
fn test_primary_spot_driver_matches_sensitivity_producer() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(MultiSpotTestInstrument::new(
        "TEST-MULTI-SPOT",
        Money::from((100_000_i64, Currency::USD)),
    ));

    // FLAT-SPOT is declared FIRST and is measurable but unmoved (50 → 50);
    // REAL-SPOT is a different dependency (100 → 110).
    let market_t0 = MarketContext::new()
        .insert_price(
            "FLAT-SPOT",
            MarketScalar::unitless(50.0).expect("valid scalar"),
        )
        .insert_price(
            "REAL-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        );
    let market_t1 = MarketContext::new()
        .insert_price(
            "FLAT-SPOT",
            MarketScalar::unitless(50.0).expect("valid scalar"),
        )
        .insert_price(
            "REAL-SPOT",
            MarketScalar::unitless(110.0).expect("valid scalar"),
        );

    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::Delta, 1_000.0);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-MULTI-SPOT",
        as_of_t0,
        Money::from((100_000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-MULTI-SPOT",
        as_of_t1,
        Money::from((110_000_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    // Delta (1000) × primary spot move (0) = 0.
    let spot_pnl = attribution.market_scalars_pnl.amount();
    assert!(
        spot_pnl.abs() < 1e-9,
        "primary spot shift must match the sensitivity producer; got {spot_pnl}"
    );
}

fn make_flat_curve(id: &str, base_date: Date, rate: f64) -> DiscountCurve {
    let mut knots = Vec::new();
    knots.push((0.0, 1.0));
    for tenor in DIAGNOSTIC_RATE_TENORS_YEARS {
        let discount = (-rate * tenor).exp();
        knots.push((tenor, discount));
    }

    DiscountCurve::builder(id)
        .base_date(base_date)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat curve construction should succeed")
}

/// Build a discount curve whose zero rate at each standard tenor is taken
/// from `rates_by_tenor` (parallel to `DIAGNOSTIC_RATE_TENORS_YEARS`).
fn make_curve_from_zero_rates(id: &str, base_date: Date, rates_by_tenor: &[f64]) -> DiscountCurve {
    let mut knots = vec![(0.0, 1.0)];
    for (tenor, &rate) in DIAGNOSTIC_RATE_TENORS_YEARS
        .iter()
        .zip(rates_by_tenor.iter())
    {
        knots.push((*tenor, (-rate * tenor).exp()));
    }
    DiscountCurve::builder(id)
        .base_date(base_date)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("per-tenor curve construction should succeed")
}

/// Audit item #3: when per-tenor (key-rate) `bucketed_dv01` is available the
/// rates attribution must pair each tenor's DV01 with that tenor's realized
/// shift. For a steepener (short tenors down, long tenors up) the signed
/// average shift is ~0; an average-shift × parallel-DV01 product would
/// report ~0 rates P&L, but the key-rate-aware sum is materially non-zero.
#[test]
fn test_metrics_based_rates_keyrate_aware_for_steepener() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new("TEST-KEYRATE", Money::from((100_000_i64, Currency::USD)))
            .with_discount_curves(&["USD-OIS"]),
    );

    // T0 flat at 3%. T1 steepener: short tenors −10bp, long tenors +10bp,
    // arranged so the average over the 9 standard tenors is ~0.
    let t0_rates = [0.03_f64; 9];
    let t1_rates = [
        0.029, 0.029, 0.029, 0.0295, 0.030, 0.0305, 0.031, 0.031, 0.031,
    ];
    let market_t0 = MarketContext::new()
        .insert(make_curve_from_zero_rates("USD-OIS", as_of_t0, &t0_rates))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(make_curve_from_zero_rates("USD-OIS", as_of_t1, &t1_rates))
        .expect("insert market curve");

    // Per-tenor key-rate DV01: concentrated at the LONG end (10y/30y),
    // so the steepener's long-end rise dominates the attributed P&L.
    let mut measures_t0 = IndexMap::new();
    for (label, dv01) in [
        ("3m", -1.0),
        ("6m", -1.0),
        ("1y", -2.0),
        ("2y", -3.0),
        ("3y", -4.0),
        ("5y", -6.0),
        ("7y", -8.0),
        ("10y", -40.0),
        ("30y", -120.0),
    ] {
        measures_t0.insert(
            MetricId::custom(format!("bucketed_dv01::USD-OIS::{label}")),
            dv01,
        );
    }

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-KEYRATE",
        as_of_t0,
        Money::from((100_000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-KEYRATE",
        as_of_t1,
        Money::from((99_000_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    // Long-end DV01 (−40, −120) paired with the long-end +10bp rise gives a
    // large negative rates P&L; the short-end −10bp moves partly offset it.
    // The key-rate-aware total is materially non-zero — NOT the ~0 an
    // average-shift attribution would have produced.
    let rates_pnl = attribution.rates_curves_pnl.amount();
    // Exact pin (hand-verified): Σ dv01 × Δr
    //   = 1·10 + 1·10 + 2·10 + 3·5 + 4·0 − 6·5 − 8·10 − 40·10 − 120·10 = −1655.
    assert!(
        (rates_pnl - (-1655.0)).abs() < 1e-6,
        "key-rate-aware steepener attribution must equal the hand-verified −1655, got {rates_pnl}"
    );
    // A note must record that key-rate (per-tenor) DV01 was used.
    assert!(
        attribution
            .meta
            .notes
            .iter()
            .any(|n| n.contains("key-rate")),
        "a note must record key-rate attribution; notes: {:?}",
        attribution.meta.notes
    );
}

/// Audit B2: a curve listed as BOTH a discount and a forward/projection
/// dependency (standard single-curve OIS/SOFR IRS, FRNs) must contribute to
/// rates P&L exactly ONCE. Before the fix, `rates_curve_ids` was built as
/// discount ⧺ forward with no cross-list dedup, so the same curve was walked
/// twice by the key-rate loop and rates P&L doubled (−3310 instead of −1655
/// for the steepener fixture).
#[test]
fn test_rates_curve_in_both_discount_and_forward_lists_counts_once() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    // Same curve id declared as BOTH discount and forward dependency.
    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new(
            "TEST-SINGLE-CURVE",
            Money::from((100_000_i64, Currency::USD)),
        )
        .with_discount_curves(&["USD-OIS"])
        .with_forward_curves(&["USD-OIS"]),
    );

    // Steepener fixture identical to
    // `test_metrics_based_rates_keyrate_aware_for_steepener`.
    let t0_rates = [0.03_f64; 9];
    let t1_rates = [
        0.029, 0.029, 0.029, 0.0295, 0.030, 0.0305, 0.031, 0.031, 0.031,
    ];
    let market_t0 = MarketContext::new()
        .insert(make_curve_from_zero_rates("USD-OIS", as_of_t0, &t0_rates))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(make_curve_from_zero_rates("USD-OIS", as_of_t1, &t1_rates))
        .expect("insert market curve");

    let mut measures_t0 = IndexMap::new();
    for (label, dv01) in [
        ("3m", -1.0),
        ("6m", -1.0),
        ("1y", -2.0),
        ("2y", -3.0),
        ("3y", -4.0),
        ("5y", -6.0),
        ("7y", -8.0),
        ("10y", -40.0),
        ("30y", -120.0),
    ] {
        measures_t0.insert(
            MetricId::custom(format!("bucketed_dv01::USD-OIS::{label}")),
            dv01,
        );
    }

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-SINGLE-CURVE",
        as_of_t0,
        Money::from((100_000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-SINGLE-CURVE",
        as_of_t1,
        Money::from((98_345_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    // Single-curve value (hand-verified): Σ dv01 × Δr = −1655. A curve that is
    // both discount and projection must NOT count twice (−3310).
    let rates_pnl = attribution.rates_curves_pnl.amount();
    assert!(
        (rates_pnl - (-1655.0)).abs() < 1e-6,
        "curve in both discount and forward lists must contribute once; \
         expected -1655, got {rates_pnl}"
    );
}

/// Audit Moderate (rates.rs): the convexity block's average shift must be the
/// DV01-weighted mean `Σ|DV01_i|·Δr_i / Σ|DV01_i|`, not an unweighted mean over
/// DV01 cells. For the steepener fixture the unweighted signed mean is exactly
/// 0.0 (short −10bp cancels long +10bp), which killed the convexity term even
/// though the position's risk sits at the long end (+10bp).
#[test]
fn test_rates_convexity_uses_dv01_weighted_average_shift() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new(
            "TEST-KEYRATE-CONVEXITY",
            Money::from((100_000_i64, Currency::USD)),
        )
        .with_discount_curves(&["USD-OIS"]),
    );

    // Same steepener fixture as `test_metrics_based_rates_keyrate_aware_for_steepener`.
    let t0_rates = [0.03_f64; 9];
    let t1_rates = [
        0.029, 0.029, 0.029, 0.0295, 0.030, 0.0305, 0.031, 0.031, 0.031,
    ];
    let market_t0 = MarketContext::new()
        .insert(make_curve_from_zero_rates("USD-OIS", as_of_t0, &t0_rates))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(make_curve_from_zero_rates("USD-OIS", as_of_t1, &t1_rates))
        .expect("insert market curve");

    let dv01s = [
        ("3m", -1.0),
        ("6m", -1.0),
        ("1y", -2.0),
        ("2y", -3.0),
        ("3y", -4.0),
        ("5y", -6.0),
        ("7y", -8.0),
        ("10y", -40.0),
        ("30y", -120.0),
    ];
    let convexity = 0.5_f64; // street convexity (per-100)
    let mut measures_t0 = IndexMap::new();
    for (label, dv01) in dv01s {
        measures_t0.insert(
            MetricId::custom(format!("bucketed_dv01::USD-OIS::{label}")),
            dv01,
        );
    }
    measures_t0.insert(MetricId::Convexity, convexity);

    let val_t0 = ValuationResult::stamped_with_meta(
        "TEST-KEYRATE-CONVEXITY",
        as_of_t0,
        Money::from((100_000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "TEST-KEYRATE-CONVEXITY",
        as_of_t1,
        Money::from((98_345_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("metrics-based attribution should succeed");

    // First-order: Σ dv01 × Δr = −1655 (hand-verified).
    // Convexity effective shift: DV01-weighted mean
    //   Σ|DV01_i|·Δr_i / Σ|DV01_i| = 1655 / 185 ≈ +8.9459bp (NOT 0.0).
    let shifts_bp = [-10.0, -10.0, -10.0, -5.0, 0.0, 5.0, 10.0, 10.0, 10.0];
    let weighted: f64 = dv01s
        .iter()
        .zip(shifts_bp.iter())
        .map(|((_, dv01), s)| dv01.abs() * s)
        .sum();
    let total_weight: f64 = dv01s.iter().map(|(_, dv01)| dv01.abs()).sum();
    let weighted_avg_bp = weighted / total_weight;
    assert!((weighted_avg_bp - 8.9459459).abs() < 1e-4);

    let shift_decimal = weighted_avg_bp / 10_000.0;
    let expected_convexity_pnl =
        0.5 * 100_000.0 * convexity * 100.0 * shift_decimal * shift_decimal;
    assert!(
        expected_convexity_pnl > 1.0,
        "fixture must exercise a material convexity term"
    );

    let expected_total = -1655.0 + expected_convexity_pnl;
    let rates_pnl = attribution.rates_curves_pnl.amount();
    assert!(
        (rates_pnl - expected_total).abs() < 1e-6,
        "convexity must use the DV01-weighted effective shift (≈+8.95bp), not the \
         unweighted mean (0.0); expected {expected_total}, got {rates_pnl}"
    );
}

/// W56: a NaN/Inf factor sensitivity must produce `result_invalid = true`
/// instead of panicking inside `Money::new`.
///
/// Injects `f64::NAN` as the aggregate `Dv01` metric (the fallback path
/// that reads `val_t0.measures["dv01"]` and computes `dv01 * avg_shift`)
/// then asserts the attribution returns without panic and sets
/// `result_invalid = true`.
#[test]
fn nan_factor_sensitivity_sets_result_invalid_instead_of_panicking() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    // A TestInstrument with one discount curve so a measurable rate shift
    // exists — that keeps us in the `dv01 * avg_shift` branch where a NaN
    // DV01 will flow into `Money::new`.
    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new("NAN-DV01", Money::from((100000_i64, Currency::USD)))
            .with_discount_curves(&["USD-OIS"]),
    );

    let market_t0 = MarketContext::new()
        .insert(make_flat_curve("USD-OIS", as_of_t0, 0.02))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(make_flat_curve("USD-OIS", as_of_t1, 0.0201))
        .expect("insert market curve");

    // Inject NaN as the Dv01 sensitivity — simulates an overflowed or
    // corrupt Greek value reaching the attribution engine.
    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::Dv01, f64::NAN);

    let val_t0 = ValuationResult::stamped_with_meta(
        "NAN-DV01",
        as_of_t0,
        Money::from((100000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "NAN-DV01",
        as_of_t1,
        Money::from((99600_i64, Currency::USD)),
        meta,
    );

    // Must NOT panic; must return Ok(_) with result_invalid = true.
    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("attribution must not return Err on NaN sensitivity");

    assert!(
        attribution.result_invalid,
        "result_invalid must be true when a NaN factor sensitivity is detected; \
         got result_invalid = false"
    );

    // Residual should be a finite sentinel (zero), not NaN/Inf.
    assert!(
        attribution.residual.amount().is_finite(),
        "residual must be finite (sentinel zero) when result_invalid; got {}",
        attribution.residual.amount()
    );
}

/// W56 (Inf variant): same contract with +Inf sensitivity.
#[test]
fn inf_factor_sensitivity_sets_result_invalid_instead_of_panicking() {
    let as_of_t0 = date!(2025 - 01 - 15);
    let as_of_t1 = date!(2025 - 01 - 16);
    let meta = finstack_quant_core::config::results_meta(&FinstackConfig::default());

    let instrument: Arc<dyn Instrument> = Arc::new(
        TestInstrument::new("INF-DV01", Money::from((100000_i64, Currency::USD)))
            .with_discount_curves(&["USD-OIS"]),
    );
    let market_t0 = MarketContext::new()
        .insert(make_flat_curve("USD-OIS", as_of_t0, 0.02))
        .expect("insert market curve");
    let market_t1 = MarketContext::new()
        .insert(make_flat_curve("USD-OIS", as_of_t1, 0.0201))
        .expect("insert market curve");

    let mut measures_t0 = IndexMap::new();
    measures_t0.insert(MetricId::Dv01, f64::INFINITY);

    let val_t0 = ValuationResult::stamped_with_meta(
        "INF-DV01",
        as_of_t0,
        Money::from((100000_i64, Currency::USD)),
        meta.clone(),
    )
    .with_measures(measures_t0);
    let val_t1 = ValuationResult::stamped_with_meta(
        "INF-DV01",
        as_of_t1,
        Money::from((99600_i64, Currency::USD)),
        meta,
    );

    let attribution = attribute_pnl_metrics_based(
        &instrument,
        &market_t0,
        &market_t1,
        &val_t0,
        &val_t1,
        as_of_t0,
        as_of_t1,
    )
    .expect("attribution must not return Err on Inf sensitivity");

    assert!(
        attribution.result_invalid,
        "result_invalid must be true for Inf factor sensitivity"
    );
    assert!(
        attribution.residual.amount().is_finite(),
        "residual must be finite sentinel when result_invalid"
    );
}

#[test]
fn theta_with_coupon_cannot_be_scaled_to_another_horizon() {
    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new(
        "THETA-HORIZON",
        Money::from((1000_i64, Currency::USD)),
    ));
    let market = MarketContext::new();
    let start = date!(2025 - 01 - 01);
    let end = date!(2025 - 01 - 11);
    let opening = ValuationResult::stamped(
        "THETA-HORIZON",
        start,
        Money::from((1000_i64, Currency::USD)),
    )
    .with_measures(IndexMap::from([
        (MetricId::Theta, 100.0),
        (MetricId::CouponIncome, 100.0),
        (MetricId::ThetaPeriodDays, 1.0),
    ]));
    let closing = ValuationResult::stamped("THETA-HORIZON", end, opening.value);
    let error = attribute_pnl_metrics_based(
        &instrument,
        &market,
        &market,
        &opening,
        &closing,
        start,
        end,
    )
    .unwrap_err();
    assert!(error.to_string().contains("matching theta_period_days"));
}

#[test]
fn invalid_carry_horizon_is_not_treated_as_an_absent_stamp() {
    let start = date!(2025 - 01 - 01);
    let end = date!(2025 - 01 - 02);
    let value = Money::from((1000_i64, Currency::USD));
    let instrument: Arc<dyn Instrument> = Arc::new(TestInstrument::new("HORIZON", value));
    let market = MarketContext::new();
    let closing = ValuationResult::stamped("HORIZON", end, value);
    for horizon in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let opening =
            ValuationResult::stamped("HORIZON", start, value).with_measures(IndexMap::from([
                (MetricId::CarryTotal, 1.0),
                (MetricId::ThetaPeriodDays, horizon),
            ]));
        let error = attribute_pnl_metrics_based(
            &instrument,
            &market,
            &market,
            &opening,
            &closing,
            start,
            end,
        )
        .unwrap_err();
        assert!(error.to_string().contains("matching theta_period_days"));
    }
}

#[test]
fn aggregate_vega_rejects_twist_without_reference_point() {
    let instrument: Arc<dyn Instrument> = Arc::new(SpotVolTestInstrument::new(
        "VOL-TWIST",
        Money::from((1000_i64, Currency::USD)),
    ));
    let surface = |front, back| {
        VolSurface::builder("TEST-VOL")
            .expiries(&[0.5, 5.0])
            .secondary_values(&[90.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[front, front])
            .row(&[back, back])
            .build()
            .unwrap()
    };
    let opening_market = MarketContext::new().insert_surface(surface(0.2, 0.2));
    // The new closing knot moves while all opening grid points stay flat.
    let closing_surface = VolSurface::builder("TEST-VOL")
        .expiries(&[0.5, 2.0, 5.0])
        .secondary_values(&[90.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.2, 0.2])
        .row(&[0.3, 0.3])
        .row(&[0.2, 0.2])
        .build()
        .unwrap();
    let closing_market = MarketContext::new().insert_surface(closing_surface);
    let start = date!(2025 - 01 - 01);
    let opening =
        ValuationResult::stamped("VOL-TWIST", start, Money::from((1000_i64, Currency::USD)))
            .with_measures(IndexMap::from([(MetricId::Vega, 10.0)]));
    let result = attribute_pnl_metrics_based(
        &instrument,
        &opening_market,
        &closing_market,
        &opening,
        &opening,
        start,
        start,
    )
    .unwrap();
    assert!(result.result_invalid, "{:?}", result.meta.notes);
    assert_eq!(result.vol_pnl.amount(), 0.0);
}
