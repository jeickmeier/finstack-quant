//! Value and risk of an index tranche on a hazard curve calibrated from CDS quotes.
//!
//! `generate_tranche_quote_risk.py`, beside the data, writes `tranche_quote_risk.json`.

use std::sync::Arc;

use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::prior_market::PriorMarketObject;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, HazardCurveParams, StepParams,
};
use finstack_quant_calibration::quotes::{CdsQuote, MarketQuote, Pillar, QuoteId};
use finstack_quant_calibration::recalibration::CachedRecalibrationProvider;
use finstack_quant_calibration::{CalibrationConfig, CalibrationMethod};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{HazardCurve, Seniority};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_goldens::data_path;
use finstack_quant_goldens::suite::{GoldenSuite, load_suite_from_path};
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranchePricer;
use finstack_quant_valuations::instruments::{Instrument, PayReceive, PricingOptions};
use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use finstack_quant_valuations::metrics::MetricId;
use serde::Deserialize;

use super::tranche_risk::{Contract, INDEX, Pool, discount_curve};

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
    quotes: Vec<Quote>,
    expected: Expected,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Quote {
    days: i64,
    spread_bp: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    pv: f64,
    cs01: f64,
    correlation_delta: f64,
    jump_to_default: f64,
    par_spread: f64,
}

impl Case {
    /// The curve keeps its quotes, which CS01 moves and fits again.
    fn market(&self) -> MarketContext {
        let discount = discount_curve(self.as_of, InterpStyle::LogLinear, &self.discount_knots);
        let quotes: Vec<_> = self
            .quotes
            .iter()
            .map(|quote| {
                MarketQuote::Cds(CdsQuote::CdsParSpread {
                    id: QuoteId::new(format!("{INDEX}-{}D", quote.days)),
                    entity: INDEX.into(),
                    pillar: Pillar::Date(self.as_of + time::Duration::days(quote.days)),
                    spread_bp: quote.spread_bp,
                    recovery_rate: self.recovery,
                    convention: CdsConventionKey {
                        currency: Currency::USD,
                        doc_clause: CdsDocClause::IsdaNa,
                    },
                })
            })
            .collect();
        let step = CalibrationStep {
            id: "hazard".into(),
            quote_set: "spreads".into(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: INDEX.into(),
                entity: INDEX.into(),
                seniority: Seniority::Senior,
                currency: Currency::USD,
                base_date: self.as_of,
                discount_curve_id: "USD-OIS".into(),
                recovery_rate: self.recovery,
                notional: 1.0,
                method: CalibrationMethod::Bootstrap,
                doc_clause: None,
                cds_valuation_convention: None,
            }),
        };
        let ids = quotes.iter().map(|q| QuoteId::new(q.id())).collect();
        let plan = CalibrationPlan {
            id: "tranche_quote_risk".into(),
            description: None,
            quote_sets: [("spreads".to_string(), ids)].into_iter().collect(),
            steps: vec![step],
            settings: CalibrationConfig::default(),
        };
        let envelope = CalibrationEnvelope::new(
            plan,
            quotes.into_iter().map(Into::into).collect(),
            vec![PriorMarketObject::DiscountCurve(discount.clone())],
        );
        let fitted = engine::calibrate(&envelope).expect("hazard calibration");
        let market = MarketContext::try_from(fitted.result.final_market).expect("fitted market");
        let hazard: Arc<HazardCurve> = market.get_hazard(INDEX).expect("fitted hazard curve");
        let pool = Pool {
            names: self.names,
            recovery: self.recovery,
            correlation: self.correlation,
        };
        pool.market(self.maturity, discount, hazard.as_ref().clone())
    }
}

#[test]
fn tranche_risk_on_a_calibrated_hazard_curve_matches_a_daily_pool_model() {
    let suite: GoldenSuite<Case> =
        load_suite_from_path(data_path("valuations/tranche_quote_risk.json"))
            .expect("golden suite");
    assert_eq!(suite.meta.suite_id, "tranche_quote_risk");
    assert_eq!(suite.cases.len(), 1);
    let case = &suite.cases[0];
    let market = case.market();
    let tranche = Contract {
        id: &case.id,
        attach_pct: case.attach_pct,
        detach_pct: case.detach_pct,
        coupon_bp: case.coupon_bp,
        notional: case.notional,
        maturity: case.maturity,
        side: PayReceive::Receive,
    }
    .tranche();

    let options = PricingOptions::default()
        .with_recalibration_provider(Arc::new(CachedRecalibrationProvider::default()));
    let priced = tranche
        .price_with_metrics(&market, case.as_of, &[MetricId::Cs01], options)
        .expect("tranche value and CS01");
    let pricer = CdsTranchePricer::gaussian();
    let delta = pricer
        .calculate_correlation_delta(&tranche, &market, case.as_of)
        .expect("correlation delta");
    let jump = pricer
        .calculate_jump_to_default(&tranche, &market, case.as_of)
        .expect("jump to default");
    let par = pricer
        .calculate_par_spread(&tranche, &market, case.as_of)
        .expect("par spread");

    let expected = &case.expected;
    for (key, actual, expected) in [
        ("pv", priced.value.amount(), expected.pv),
        (
            "cs01",
            priced.get_measures()[&MetricId::Cs01],
            expected.cs01,
        ),
        ("correlation_delta", delta, expected.correlation_delta),
        ("jump_to_default", jump, expected.jump_to_default),
        ("par_spread", par, expected.par_spread),
    ] {
        let tolerance = suite.meta.extra["tolerance"][key]
            .as_f64()
            .expect("recorded tolerance");
        assert!(
            (actual - expected).abs() < tolerance,
            "{key}: {actual}, expected {expected}"
        );
    }
}
