//! Shared helpers for scenario integration tests.

use finstack_quant_calibration::api::{
    engine,
    market_datum::MarketDatum,
    prior_market::PriorMarketObject,
    schema::{
        CalibrationEnvelope, CalibrationPlan, CalibrationSchema, CalibrationStep,
        HazardCurveParams, StepParams,
    },
};
use finstack_quant_calibration::quotes::{CdsQuote, MarketQuote, Pillar, QuoteId};
use finstack_quant_calibration::{CalibrationConfig, CalibrationMethod};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve, Seniority};
use finstack_quant_core::types::CurveId;
use finstack_quant_scenarios::{OperationSpec, ScenarioSpec};
use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};

/// Unnamed scenario applying `operations` in order.
pub(crate) fn scenario(operations: Vec<OperationSpec>) -> ScenarioSpec {
    ScenarioSpec {
        id: "test-scenario".into(),
        name: None,
        description: None,
        operations,
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    }
}

/// Calibrate a USD senior hazard curve from par CDS spreads.
///
/// When `tenor_pillars` is `true`, quotes use `Pillar::Tenor` (IMM-rolled
/// maturities); otherwise they use `Pillar::Date` at the unadjusted
/// anniversary of `base_date`.
pub(crate) fn calibrate_hazard_quotes(
    base_date: Date,
    discount: &DiscountCurve,
    curve_id: &str,
    recovery_rate: f64,
    spreads: &[(&str, f64)],
    tenor_pillars: bool,
) -> HazardCurve {
    let mut quotes = Vec::with_capacity(spreads.len());
    let mut quote_ids = Vec::with_capacity(spreads.len());
    for (tenor_str, spread_bp) in spreads {
        let id = QuoteId::new(format!("{curve_id}-{tenor_str}"));
        quote_ids.push(id.clone());
        let tenor = Tenor::parse(tenor_str).expect("valid tenor");
        let pillar = if tenor_pillars {
            Pillar::Tenor(tenor)
        } else {
            Pillar::Date(
                tenor
                    .add_to_date(base_date, None, BusinessDayConvention::Unadjusted)
                    .expect("valid pillar date"),
            )
        };
        quotes.push(MarketDatum::from(MarketQuote::Cds(
            CdsQuote::CdsParSpread {
                id,
                entity: curve_id.to_string(),
                pillar,
                spread_bp: *spread_bp,
                recovery_rate,
                convention: CdsConventionKey {
                    currency: Currency::USD,
                    doc_clause: CdsDocClause::IsdaNa,
                },
            },
        )));
    }
    let mut quote_sets = finstack_quant_core::FxHashMap::default();
    quote_sets.insert("credit".to_string(), quote_ids);
    let envelope = CalibrationEnvelope {
        schema_url: None,
        schema: CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: format!("{curve_id}-cal"),
            description: None,
            quote_sets: quote_sets.into_iter().collect(),
            steps: vec![CalibrationStep {
                id: curve_id.to_string(),
                quote_set: "credit".to_string(),
                params: StepParams::Hazard(HazardCurveParams {
                    curve_id: CurveId::new(curve_id),
                    entity: curve_id.to_string(),
                    seniority: Seniority::Senior,
                    currency: Currency::USD,
                    base_date,
                    discount_curve_id: discount.id().clone(),
                    recovery_rate,
                    notional: 1.0,
                    method: CalibrationMethod::Bootstrap,
                    doc_clause: None,
                    cds_valuation_convention: None,
                }),
            }],
            settings: CalibrationConfig::default(),
        },
        market_data: quotes,
        prior_market: vec![PriorMarketObject::DiscountCurve(discount.clone())],
    };
    let calibrated = engine::calibrate(&envelope).expect("hazard calibration");
    MarketContext::try_from(calibrated.result.final_market)
        .expect("calibrated market")
        .get_hazard(curve_id)
        .expect("calibrated hazard")
        .as_ref()
        .clone()
}

/// Bind an existing numeric detachment ladder to a 125-name pool, explicit
/// Gaussian law and a single contractual maturity. No fitted quotes.
pub(crate) fn bind_cdx(market: &mut MarketContext) {
    use finstack_quant_core::market_data::term_structures::CreditIndexData;
    use std::sync::Arc;
    use time::macros::date;
    let origin = date!(2025 - 01 - 01);
    let hazard = Arc::new(
        HazardCurve::builder("CDX-HAZARD")
            .base_date(origin)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(1.0, 0.01), (5.0, 0.02)])
            .build()
            .unwrap(),
    );
    let index = CreditIndexData::builder()
        .homogeneous(125, 0.4)
        .index_credit_curve(Arc::clone(&hazard))
        .base_correlation_curve(market.get_base_correlation("CDX_IG").unwrap())
        .numeric_tranche(
            42,
            1,
            date!(2029 - 12 - 20),
            origin,
            finstack_quant_models::correlation::CopulaSpec::Gaussian
                .fingerprint()
                .unwrap(),
        )
        .build()
        .unwrap();
    market.insert_mut(hazard).unwrap();
    market.insert_credit_index_mut("CDX-42", index).unwrap();
}
