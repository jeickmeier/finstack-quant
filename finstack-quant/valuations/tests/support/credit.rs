use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::market_datum::MarketDatum;
use finstack_quant_calibration::api::prior_market::PriorMarketObject;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationSchema, CalibrationStep, HazardCurveParams,
    StepParams,
};
use finstack_quant_calibration::quotes::CdsQuote;
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_calibration::{CalibrationConfig, CalibrationMethod};
use finstack_quant_core::{
    FxHashMap,
    currency::Currency,
    dates::Date,
    decimal::f64_to_decimal,
    market_data::context::MarketContext,
    market_data::term_structures::{HazardCurve, Seniority},
    math::interp::InterpStyle,
    money::Money,
    types::{CurveId, InstrumentId},
};
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::PricingOptions;
use finstack_quant_valuations::instruments::credit_derivatives::cds::{
    CdsTradeParams, CreditDefaultSwap,
};
use finstack_quant_valuations::instruments::credit_derivatives::constants::isda::STANDARD_RECOVERY_SENIOR;
use finstack_quant_valuations::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use finstack_quant_valuations::market::conventions::{CdsConvention, CdsValuationConvention};
use std::sync::Arc;

/// Load one set of independent cashflow and leg references for CDS and index tests.
///
/// # Arguments
///
/// - `case` - Named scenario in the shared CDS schedule fixture.
pub(crate) fn schedule_reference(case: &str) -> std::collections::BTreeMap<String, f64> {
    let mut cases: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/cds_schedule.json"))
            .expect("CDS schedule references");
    serde_json::from_value(cases[case]["expected"].take()).expect("numeric CDS schedule targets")
}

/// Build request-scoped pricing options with a fresh cached recalibration provider.
pub fn pricing_options() -> PricingOptions {
    PricingOptions::default().with_recalibration_provider(Arc::new(
        finstack_quant_calibration::recalibration::CachedRecalibrationProvider::default(),
    ))
}

/// Inputs for a test-only hazard curve calibrated from CDS par quotes.
pub struct CalibratedHazardSpec<'a> {
    /// Market that already contains the discount curve used as prior.
    pub source_market: &'a MarketContext,
    /// Curve base / valuation date.
    pub base_date: Date,
    /// Identifier stamped on the calibrated hazard curve.
    pub curve_id: &'a str,
    /// CDS reference entity used in the synthetic par quotes.
    pub entity: &'a str,
    /// Discount curve already present on `source_market`.
    pub discount_curve_id: &'a str,
    /// `(pillar_date, par_spread_bp)` pairs consumed by the bootstrap.
    pub pillars: &'a [(Date, f64)],
    /// Recovery rate as a decimal fraction in `[0, 1]`.
    pub recovery_rate: f64,
    /// Optional CDS valuation convention for the bootstrap CDS.
    pub cds_valuation_convention: Option<CdsValuationConvention>,
    /// Documentation clause explicitly identifying the input market quotes.
    pub quote_doc_clause: CdsDocClause,
    /// Optional documentation clause to store on the replay recipe.
    pub doc_clause: Option<CdsDocClause>,
}

/// Calibrate a replayable hazard curve from explicit pillar dates and quotes.
///
/// # Arguments
///
/// * `spec` - Discount-curve market, curve identifiers, CDS par pillars in
///   `(date, spread_bp)` form, recovery as a decimal fraction in `[0, 1]`, and
///   the optional CDS valuation convention used by the bootstrap instruments.
pub fn calibrated_hazard_curve_from_spec(
    spec: CalibratedHazardSpec<'_>,
) -> finstack_quant_core::Result<HazardCurve> {
    let curve_id = CurveId::new(spec.curve_id);
    let discount_curve_id = CurveId::new(spec.discount_curve_id);
    let quotes: Vec<_> = spec
        .pillars
        .iter()
        .map(|(pillar_date, spread_bp)| {
            MarketQuote::Cds(CdsQuote::CdsParSpread {
                id: QuoteId::new(format!("{}-{pillar_date}", spec.entity)),
                entity: spec.entity.to_string(),
                pillar: Pillar::Date(*pillar_date),
                spread_bp: *spread_bp,
                recovery_rate: spec.recovery_rate,
                convention: CdsConventionKey {
                    currency: Currency::USD,
                    doc_clause: spec.quote_doc_clause,
                },
            })
        })
        .collect();
    let params = StepParams::Hazard(HazardCurveParams {
        curve_id: curve_id.clone(),
        entity: spec.entity.to_string(),
        seniority: Seniority::Senior,
        currency: Currency::USD,
        base_date: spec.base_date,
        discount_curve_id: discount_curve_id.clone(),
        recovery_rate: spec.recovery_rate,
        notional: 1.0,
        method: CalibrationMethod::Bootstrap,

        doc_clause: spec.doc_clause.map(|clause| clause.as_str().to_string()),
        cds_valuation_convention: spec.cds_valuation_convention,
    });
    let quote_ids = quotes
        .iter()
        .map(|quote| match quote {
            MarketQuote::Cds(cds) => cds.id().clone(),
            _ => unreachable!("fixture only builds CDS quotes"),
        })
        .collect();
    let mut quote_sets = FxHashMap::default();
    quote_sets.insert("credit".to_string(), quote_ids);
    let discount = spec
        .source_market
        .get_discount(discount_curve_id.as_str())?;
    let envelope = CalibrationEnvelope {
        schema_url: None,
        schema: CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: format!("{}-hazard-fixture", spec.entity),
            description: None,
            quote_sets: quote_sets.into_iter().collect(),
            settings: CalibrationConfig::default(),
            steps: vec![CalibrationStep {
                id: "hazard".to_string(),
                quote_set: "credit".to_string(),
                params,
            }],
        },
        market_data: quotes.into_iter().map(MarketDatum::from).collect(),
        prior_market: vec![PriorMarketObject::DiscountCurve(discount.as_ref().clone())],
    };
    let result = engine::calibrate(&envelope)?;
    if !result.result.report.success {
        return Err(finstack_quant_core::Error::Calibration {
            message: format!("test hazard calibration failed for '{curve_id}'"),
            category: "test_fixture".to_string(),
        });
    }
    let calibrated_market = MarketContext::try_from(result.result.final_market)?;
    calibrated_market
        .get_hazard(curve_id.as_str())
        .map(|curve| curve.as_ref().clone())
}

/// Calibrate a replayable USD senior hazard curve from standard CDS par quotes.
pub fn calibrated_hazard_curve(
    source_market: &MarketContext,
    base_date: Date,
    curve_id: impl Into<CurveId>,
    entity: &str,
    discount_curve_id: impl Into<CurveId>,
) -> finstack_quant_core::Result<HazardCurve> {
    calibrated_hazard_curve_with_pillars(
        source_market,
        base_date,
        curve_id,
        entity,
        discount_curve_id,
        &[
            (365, 100.0),
            (3 * 365, 100.0),
            (5 * 365, 100.0),
            (10 * 365, 100.0),
        ],
    )
}

/// Calibrate a replayable hazard curve from explicit day-offset par pillars.
pub fn calibrated_hazard_curve_with_pillars(
    source_market: &MarketContext,
    base_date: Date,
    curve_id: impl Into<CurveId>,
    entity: &str,
    discount_curve_id: impl Into<CurveId>,
    pillars: &[(i64, f64)],
) -> finstack_quant_core::Result<HazardCurve> {
    let curve_id = curve_id.into();
    let discount_curve_id = discount_curve_id.into();
    let dated: Vec<(Date, f64)> = pillars
        .iter()
        .map(|(day_offset, spread_bp)| (base_date + time::Duration::days(*day_offset), *spread_bp))
        .collect();
    calibrated_hazard_curve_from_spec(CalibratedHazardSpec {
        source_market,
        base_date,
        curve_id: curve_id.as_str(),
        entity,
        discount_curve_id: discount_curve_id.as_str(),
        pillars: &dated,
        recovery_rate: STANDARD_RECOVERY_SENIOR,
        cds_valuation_convention: None,
        quote_doc_clause: CdsDocClause::IsdaNa,
        doc_clause: None,
    })
}

/// Create a CDS buy protection position using the North American convention.
pub fn cds_buy_protection(
    id: impl Into<InstrumentId>,
    notional: Money,
    spread_bp: f64,
    start: Date,
    maturity: Date,
    discount_curve_id: impl Into<CurveId>,
    credit_curve_id: impl Into<CurveId>,
) -> finstack_quant_core::Result<CreditDefaultSwap> {
    CreditDefaultSwap::from_convention(
        CdsConvention::IsdaNa,
        f64_to_decimal(spread_bp)?,
        CdsTradeParams {
            include_valuation_date_cashflows: false,
            id: id.into(),
            notional,
            side: PayReceive::Pay,
            start,
            end: maturity,
            recovery_rate: STANDARD_RECOVERY_SENIOR,
            discount_curve_id: discount_curve_id.into(),
            credit_curve_id: credit_curve_id.into(),
        },
    )
}

/// Create a CDS sell protection position using the North American convention.
pub fn cds_sell_protection(
    id: impl Into<InstrumentId>,
    notional: Money,
    spread_bp: f64,
    start: Date,
    maturity: Date,
    discount_curve_id: impl Into<CurveId>,
    credit_curve_id: impl Into<CurveId>,
) -> finstack_quant_core::Result<CreditDefaultSwap> {
    let mut cds = cds_buy_protection(
        id,
        notional,
        spread_bp,
        start,
        maturity,
        discount_curve_id,
        credit_curve_id,
    )?;
    cds.side = PayReceive::Receive;
    Ok(cds)
}

/// Check that the chosen rate basis partitions across buckets on a replayable
/// credit market. A 1 bp stencil allows two cents of absolute difference or
/// 2% of parallel DV01 for nonlinear rebootstrap and grid effects.
pub(crate) fn assert_rate_bucket_reconciliation(
    instrument: &dyn finstack_quant_valuations::instruments::Instrument,
    market: &MarketContext,
    as_of: Date,
) {
    use finstack_quant_valuations::metrics::MetricId;

    let result = instrument
        .price_with_metrics(
            market,
            as_of,
            &[MetricId::Dv01, MetricId::BucketedDv01],
            pricing_options(),
        )
        .expect("parallel and bucketed rate replay");
    let parallel = result.get_measures()["dv01"];
    let base = "bucketed_dv01::";
    let mut bucket_sum = 0.0;
    let mut bucket_count = 0usize;
    for (_, value) in result
        .get_measures()
        .iter()
        .filter(|(id, _)| id.as_str().starts_with(base))
    {
        assert!(
            value.is_finite(),
            "bucketed DV01 entry must be finite: {value}"
        );
        bucket_sum += *value;
        bucket_count += 1;
    }
    assert!(bucket_count > 0, "rate buckets are required");
    let reported = result.get_measures()["bucketed_dv01"];
    assert!(
        (bucket_sum - reported).abs() <= 1e-8 * bucket_sum.abs().max(1.0),
        "{} per-bucket sum {bucket_sum} vs scalar bucketed_dv01 {reported}",
        instrument.key()
    );
    let tolerance = 0.02_f64.max(0.02 * parallel.abs());
    assert!(
        (bucket_sum - parallel).abs() <= tolerance,
        "{} bucket sum {bucket_sum} vs parallel {parallel}, tolerance {tolerance}",
        instrument.key()
    );
}
