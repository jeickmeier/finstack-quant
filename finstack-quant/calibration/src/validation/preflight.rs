//! Pre-flight validation for calibration steps.
//!
//! This module performs validation before step execution:
//! - Quote availability and consistency
//! - Parameter validity
//! - Cross-curve dependency checks
//!
//! Pre-flight validation runs before any solver is invoked, catching configuration
//! errors early with descriptive messages.

use crate::api::schema::{CalibrationStep, StepParams};
use crate::config::CalibrationConfig;
use crate::quotes::CdsTrancheQuote;
use crate::quotes::{ExtractQuotes, MarketQuote};
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::validation::{
    validate_f64_finite, validate_f64_non_negative, validate_f64_positive,
};

/// Perform "pre-flight" validation of a calibration step before execution.
///
/// This checks for:
/// - Quote availability (at least one quote of the expected type)
/// - Parameter consistency (positive notionals, valid rates)
/// - Cross-curve dependencies (referenced curves exist in context)
/// - Quote-parameter alignment (entity, currency, recovery rate match)
///
/// # Arguments
/// * `step` - The calibration step to validate
/// * `quotes` - Available market quotes for this step
/// * `context` - Current market context with existing curves
/// * `global_config` - Global calibration configuration used for validation tolerances
///
/// # Errors
/// Returns an error if validation fails, with a descriptive message.
pub(crate) fn preflight_step(
    step: &CalibrationStep,
    quotes: &[MarketQuote],
    context: &MarketContext,
    global_config: &CalibrationConfig,
) -> Result<()> {
    match &step.params {
        StepParams::Discount(_) => require_rate_quotes(quotes),
        StepParams::Forward(p) => validate_forward_step(p, quotes, context),
        StepParams::Hazard(p) => validate_hazard_step(p, quotes, context, global_config),
        StepParams::Inflation(p) => validate_inflation_step(p, quotes, context),
        StepParams::VolSurface(p) => validate_vol_surface_step(p, context),
        StepParams::SwaptionVol(p) => validate_swaption_vol_step(p, context),
        StepParams::BaseCorrelation(p) => validate_base_correlation_step(p, quotes, context),
        StepParams::StudentT(p) => validate_student_t_step(p, quotes, context),
        StepParams::Parametric(p) => crate::targets::parametric::validate_fit_controls(p),
        StepParams::HullWhite(_) | StepParams::CapFloorHullWhite(_) => Ok(()), // These validate at execution time
        StepParams::SviSurface(p) => validate_svi_surface_step(p, context),
        StepParams::XccyBasis(p) => validate_xccy_basis_step(p, context),
    }
}

fn validate_student_t_step(
    p: &crate::api::schema::StudentTParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
) -> Result<()> {
    crate::targets::student_t::StudentTTarget::validate_params(p)?;

    let tranche_quotes: Vec<CdsTrancheQuote> = quotes.extract_quotes();
    let tranche_quote = tranche_quotes
        .iter()
        .find(|quote| quote.id().as_str() == p.tranche_instrument_id)
        .ok_or_else(|| {
            finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
                id: format!("CDS tranche quote '{}'", p.tranche_instrument_id),
            })
        })?;

    let index_id = &tranche_quote.index;

    let _ = context.get_credit_index(index_id)?;
    let _ = context.get_discounting(&p.discount_curve_id)?;

    Ok(())
}

fn validate_svi_surface_step(
    p: &crate::api::schema::SviSurfaceParams,
    context: &MarketContext,
) -> Result<()> {
    validate_f64_non_negative(
        p.slice_vol_tolerance,
        "SVI surface step slice_vol_tolerance",
    )?;
    if p.target_expiries.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "SVI surface step requires non-empty target_expiries".to_string(),
        ));
    }
    if p.target_strikes.len() < 5 {
        return Err(finstack_quant_core::Error::Validation(
            "SVI surface step requires at least five target_strikes".to_string(),
        ));
    }
    for (idx, &expiry) in p.target_expiries.iter().enumerate() {
        validate_f64_positive(expiry, &format!("SVI surface step target_expiries[{idx}]"))?;
    }
    for (idx, &strike) in p.target_strikes.iter().enumerate() {
        validate_f64_positive(strike, &format!("SVI surface step target_strikes[{idx}]"))?;
    }
    if let Some(spot_override) = p.spot_override {
        validate_f64_positive(spot_override, "SVI surface step spot_override")?;
    }
    if let Some(discount_curve_id) = &p.discount_curve_id {
        let _ = context.get_discounting(discount_curve_id)?;
    }
    Ok(())
}

/// Validate cross-currency basis curve calibration step.
fn validate_xccy_basis_step(
    p: &crate::api::schema::XccyBasisParams,
    context: &MarketContext,
) -> Result<()> {
    crate::targets::xccy_basis::validate_xccy_bootstrap_interpolation(p.interpolation)?;
    let _ = context.get_discounting(&p.domestic_discount_id)?;
    validate_f64_positive(p.fx_spot, "XCCY basis step fx_spot")?;
    Ok(())
}

/// Require at least one rate quote for a discount or forward curve step.
fn require_rate_quotes(quotes: &[MarketQuote]) -> Result<()> {
    let rates_quotes: Vec<crate::quotes::RateQuote> = quotes.extract_quotes();
    if rates_quotes.is_empty() {
        return Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::TooFewPoints,
        ));
    }
    Ok(())
}

/// Validate forward curve calibration step.
fn validate_forward_step(
    p: &crate::api::schema::ForwardCurveParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
) -> Result<()> {
    // Ensure referenced discount curve exists (forward curve depends on it for pricing).
    let _ = context.get_discounting(&p.discount_curve_id)?;
    require_rate_quotes(quotes)
}

/// Validate hazard curve calibration step.
fn validate_hazard_step(
    p: &crate::api::schema::HazardCurveParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
    global_config: &CalibrationConfig,
) -> Result<()> {
    let recovery_rate_abs_tolerance = global_config.validation.recovery_rate_abs_tolerance;
    // Ensure referenced discount curve exists.
    let _ = context.get_discounting(&p.discount_curve_id)?;

    validate_f64_positive(p.notional, "hazard calibration notional")?;

    let cds_quotes: Vec<crate::quotes::CdsQuote> = quotes.extract_quotes();
    if cds_quotes.is_empty() {
        return Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::TooFewPoints,
        ));
    }

    crate::targets::hazard::index_settlement(p, &global_config.hazard_curve, &cds_quotes)?;
    for q in &cds_quotes {
        q.validate()?;
        let entity = q.entity();
        let recovery_rate = q.recovery_rate();
        let convention = q.convention();
        if entity != p.entity {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Hazard step entity mismatch: params.entity='{}' but quote.entity='{}'",
                p.entity, entity
            )));
        }
        if convention.currency != p.currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Hazard step currency mismatch: params.currency='{}' but quote.convention.currency='{}'",
                p.currency, convention.currency
            )));
        }
        if (recovery_rate - p.recovery_rate).abs() > recovery_rate_abs_tolerance {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Hazard step recovery mismatch: params.recovery_rate={} but quote.recovery_rate={}",
                p.recovery_rate, recovery_rate
            )));
        }
    }
    Ok(())
}

/// Validate inflation curve calibration step.
fn validate_inflation_step(
    p: &crate::api::schema::InflationCurveParams,
    _quotes: &[MarketQuote],
    context: &MarketContext,
) -> Result<()> {
    let _ = context.get_discounting(&p.discount_curve_id)?;
    validate_f64_positive(p.notional, "inflation calibration notional")?;
    validate_f64_positive(p.base_cpi, "inflation base_cpi")?;
    validate_f64_positive(p.source_base_cpi, "inflation source_base_cpi")?;

    crate::targets::inflation::parse_observation_lag(&p.observation_lag)?;
    {
        let index = context.get_inflation_index(p.curve_id.as_str())?;
        if index.currency() != p.currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Inflation step currency mismatch: params.currency='{}' but InflationIndex.currency='{}'",
                p.currency,
                index.currency()
            )));
        }
    }
    Ok(())
}

/// Validate volatility surface calibration step.
fn validate_vol_surface_step(
    p: &crate::api::schema::VolSurfaceParams,
    context: &MarketContext,
) -> Result<()> {
    let discount_id = p.discount_curve_id.as_deref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "VolSurface step requires discount_curve_id".to_string(),
        )
    })?;
    let _ = context.get_discounting(discount_id)?;
    Ok(())
}

/// Validate swaption volatility surface calibration step.
fn validate_swaption_vol_step(
    p: &crate::api::schema::SwaptionVolParams,
    context: &MarketContext,
) -> Result<()> {
    let _ = context.get_discounting(&p.discount_curve_id)?;
    if let crate::api::schema::SwaptionVolConvention::ShiftedLognormal { shift } = p.vol_convention
    {
        validate_f64_finite(shift, "Shifted lognormal shift")?;
    }
    Ok(())
}

/// Validate base correlation calibration step.
fn validate_base_correlation_step(
    p: &crate::api::schema::BaseCorrelationParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
) -> Result<()> {
    validate_f64_positive(p.notional, "base correlation calibration notional")?;

    context.get_credit_index(&p.index_id)?;

    let tranche_quotes: Vec<crate::quotes::CdsTrancheQuote> = quotes.extract_quotes();
    if tranche_quotes.is_empty() {
        return Err(finstack_quant_core::Error::Input(
            finstack_quant_core::InputError::TooFewPoints,
        ));
    }

    for q in &tranche_quotes {
        q.validate()?;
        if q.index != p.index_id
            || q.series != p.series
            || q.index_version != p.index_version
            || q.maturity != p.maturity
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Base correlation quote {} does not match index {}, series {}, version {}, maturity {}",
                q.id, p.index_id, p.series, p.index_version, p.maturity
            )));
        }

        if q.convention.currency != p.currency {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Base correlation tranche currency mismatch: params.currency='{}' but quote.convention.currency='{}'",
                p.currency, q.convention.currency
            )));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::schema::{DiscountCurveParams, StepParams, StudentTParams, SviSurfaceParams};
    use crate::config::CalibrationMethod;
    use crate::quotes::CdsTrancheQuote;
    use crate::quotes::{Pillar, QuoteId};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, Tenor, TenorUnit};
    use finstack_quant_core::market_data::term_structures::{
        BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
    };
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::types::CurveId;
    use finstack_quant_core::types::IndexId;
    use finstack_quant_valuations_core::market::conventions::ids::{
        CdsConventionKey, CdsDocClause,
    };
    use std::sync::Arc;
    use time::Month;

    fn make_discount_step() -> CalibrationStep {
        CalibrationStep {
            id: "test".to_string(),
            quote_set: "rates".to_string(),
            params: StepParams::Discount(DiscountCurveParams {
                curve_id: CurveId::from("USD-OIS"),
                currency: finstack_quant_core::currency::Currency::USD,
                base_date: finstack_quant_core::dates::Date::from_calendar_date(
                    2025,
                    Month::January,
                    15,
                )
                .expect("valid test date"),
                method: CalibrationMethod::Bootstrap,
                interpolation: InterpStyle::Linear,
                extrapolation: ExtrapolationPolicy::Flat,
                overnight_projection: None,
                pricing_forward_id: None,
                conventions: Default::default(),
            }),
        }
    }

    fn build_flat_discount_curve(
        factors: [f64; 3],
        base_date: Date,
        curve_id: &str,
    ) -> DiscountCurve {
        DiscountCurve::builder(curve_id)
            .base_date(base_date)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, factors[0]),
                (5.0, factors[1]),
                (10.0, factors[2]),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("flat discount curve should build")
    }

    #[test]
    fn preflight_rejects_empty_rates_quotes() {
        let step = make_discount_step();
        let config = CalibrationConfig::default();
        let ctx = MarketContext::new();
        let quotes: Vec<MarketQuote> = vec![];

        let result = preflight_step(&step, &quotes, &ctx, &config);
        assert!(result.is_err());
        let err = result.expect_err("expected error for empty quotes");
        assert!(
            matches!(err, finstack_quant_core::Error::Input(_)),
            "Expected Input error, got: {:?}",
            err
        );
    }

    #[test]
    fn preflight_accepts_valid_discount_quotes() {
        let step = make_discount_step();
        let config = CalibrationConfig::default();
        let ctx = MarketContext::new();

        // Create a valid deposit quote
        let quote = MarketQuote::Rates(crate::quotes::RateQuote::Deposit {
            id: QuoteId::new("DEP-1M"),
            index: IndexId::new("USD-SOFR"),
            pillar: Pillar::Tenor(Tenor::new(1, TenorUnit::Months).expect("valid tenor fixture")),
            rate: 0.05,
        });
        let quotes = vec![quote];

        let result = preflight_step(&step, &quotes, &ctx, &config);
        assert!(result.is_ok(), "Expected Ok, got: {:?}", result);
    }

    #[test]
    fn preflight_accepts_student_t_when_quote_and_market_are_present() {
        let base_date = Date::from_calendar_date(2025, Month::March, 20).expect("valid date");
        let step = CalibrationStep {
            id: "student-t".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::StudentT(StudentTParams {
                base_date,
                notional: 1_000_000.0,
                fit_id: "TRANCHE-1_STUDENT_T_DF".into(),
                tranche_instrument_id: "TRANCHE-1".to_string(),
                discount_curve_id: "USD-OIS".into(),
                initial_df: 5.0,
                df_bounds: (2.1, 50.0),
                correlation: 0.3,
            }),
        };
        let config = CalibrationConfig::default();
        let hazard = HazardCurve::builder("CDX_HAZARD")
            .base_date(base_date)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .recovery_rate(0.40)
            .knots([(1.0, 0.0010), (5.0, 0.0012), (10.0, 0.0015)])
            .build()
            .expect("hazard curve");
        let base_corr = BaseCorrelationCurve::builder("CDX_CORR")
            .knots([(3.0, 0.25), (7.0, 0.35)])
            .build()
            .expect("base correlation");
        let credit_index = CreditIndexData::builder()
            .homogeneous(125, 0.40)
            .index_credit_curve(Arc::new(hazard.clone()))
            .base_correlation_curve(Arc::new(base_corr.clone()))
            .build()
            .expect("credit index");
        let ctx = MarketContext::new()
            .insert(build_flat_discount_curve(
                [0.9704455335485082, 0.8607079764250578, 0.7408182206817179],
                base_date,
                "USD-OIS",
            ))
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve")
            .insert(base_corr)
            .expect("insert market curve")
            .insert_credit_index("CDX.NA.IG", credit_index)
            .expect("credit index dependencies");
        let quotes = vec![MarketQuote::CdsTranche(CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: time::macros::date!(2025 - 03 - 20),
                calendar_id: "nyse".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2025 - 03 - 20),
                settlement:
                    finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(),
            },
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
            settlement_date: time::macros::date!(2025 - 03 - 25),
            credit_events: Vec::new(),
            id: QuoteId::new("TRANCHE-1"),
            index: "CDX.NA.IG".to_string(),
            series: 1,
            index_version: 1,
            attachment: 0.03,
            detachment: 0.07,
            maturity: Date::from_calendar_date(2030, Month::March, 20).expect("valid maturity"),
            upfront_fraction: -0.01,
            coupon_bp: 500.0,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::Cr14,
            },
        })];

        let result = preflight_step(&step, &quotes, &ctx, &config);
        assert!(result.is_ok(), "unexpected error: {result:?}");
    }

    #[test]
    fn preflight_accepts_student_t_with_explicit_discount_curve_in_multi_curve_context() {
        let base_date = Date::from_calendar_date(2025, Month::March, 20).expect("valid date");
        let step = CalibrationStep {
            id: "student-t".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::StudentT(StudentTParams {
                base_date,
                notional: 1_000_000.0,
                fit_id: "TRANCHE-1_STUDENT_T_DF".into(),
                tranche_instrument_id: "TRANCHE-1".to_string(),
                discount_curve_id: "USD-OIS".into(),
                initial_df: 5.0,
                df_bounds: (2.1, 50.0),
                correlation: 0.3,
            }),
        };
        let config = CalibrationConfig::default();
        let hazard = HazardCurve::builder("CDX_HAZARD")
            .base_date(base_date)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .recovery_rate(0.40)
            .knots([(1.0, 0.0010), (5.0, 0.0012), (10.0, 0.0015)])
            .build()
            .expect("hazard curve");
        let base_corr = BaseCorrelationCurve::builder("CDX_CORR")
            .knots([(3.0, 0.25), (7.0, 0.35)])
            .build()
            .expect("base correlation");
        let credit_index = CreditIndexData::builder()
            .homogeneous(125, 0.40)
            .index_credit_curve(Arc::new(hazard.clone()))
            .base_correlation_curve(Arc::new(base_corr.clone()))
            .build()
            .expect("credit index");
        let ctx = MarketContext::new()
            .insert(build_flat_discount_curve(
                [0.9704455335485082, 0.8607079764250578, 0.7408182206817179],
                base_date,
                "USD-OIS",
            ))
            .expect("insert market curve")
            .insert(build_flat_discount_curve(
                [0.9753099120283326, 0.8824969025845955, 0.7788007830714049],
                base_date,
                "USD-ALT",
            ))
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve")
            .insert(base_corr)
            .expect("insert market curve")
            .insert_credit_index("CDX.NA.IG", credit_index)
            .expect("credit index dependencies");
        let quotes = vec![MarketQuote::CdsTranche(CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: time::macros::date!(2025 - 03 - 20),
                calendar_id: "nyse".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2025 - 03 - 20),
                settlement:
                    finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(),
            },
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
            settlement_date: time::macros::date!(2025 - 03 - 25),
            credit_events: Vec::new(),
            id: QuoteId::new("TRANCHE-1"),
            index: "CDX.NA.IG".to_string(),
            series: 1,
            index_version: 1,
            attachment: 0.03,
            detachment: 0.07,
            maturity: Date::from_calendar_date(2030, Month::March, 20).expect("valid maturity"),
            upfront_fraction: -0.01,
            coupon_bp: 500.0,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::Cr14,
            },
        })];

        let result = preflight_step(&step, &quotes, &ctx, &config);
        assert!(result.is_ok(), "unexpected error: {result:?}");
    }

    #[test]
    fn preflight_rejects_svi_surface_without_discount_curve() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let step = CalibrationStep {
            id: "svi".to_string(),
            quote_set: "vols".to_string(),
            params: StepParams::SviSurface(SviSurfaceParams {
                expiry_extrapolation: crate::api::schema::FittedExpiryExtrapolation::Error,
                slice_vol_tolerance: 0.005,
                fit_controls: finstack_quant_models::volatility::svi::SviFitControls {
                    seed: finstack_quant_models::volatility::svi::SviParams::new(
                        0.04, 0.1, 0., 0., 0.1,
                    )
                    .expect("interior seed"),
                    residual_tolerance: 1e-12,
                    step_tolerance: 1e-12,
                    max_iterations: 300,
                    density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
                    density_tolerance: 1e-10,
                },
                vol_surface_id: "SPX-SVI".to_string(),
                base_date,
                underlying_ticker: "SPX".to_string(),
                discount_curve_id: Some("USD-OIS".into()),
                target_expiries: vec![0.5, 1.0],
                target_strikes: vec![80.0, 90.0, 100.0, 110.0, 120.0],
                spot_override: None,
                dividend_yield_override: None,
            }),
        };

        let err = preflight_step(
            &step,
            &[],
            &crate::test_support::spx_market(),
            &CalibrationConfig::default(),
        )
        .expect_err("SVI preflight should require the configured discount curve");
        assert!(
            err.to_string().contains("USD-OIS"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn preflight_rejects_svi_surface_non_positive_spot_override() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let params = SviSurfaceParams {
            expiry_extrapolation: crate::api::schema::FittedExpiryExtrapolation::Error,
            slice_vol_tolerance: 0.005,
            fit_controls: finstack_quant_models::volatility::svi::SviFitControls {
                seed: finstack_quant_models::volatility::svi::SviParams::new(
                    0.04, 0.1, 0., 0., 0.1,
                )
                .expect("interior seed"),
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 300,
                density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
                density_tolerance: 1e-10,
            },
            vol_surface_id: "SPX-SVI".to_string(),
            base_date,
            underlying_ticker: "SPX".to_string(),
            discount_curve_id: None,
            target_expiries: vec![0.5, 1.0],
            target_strikes: vec![80.0, 90.0, 100.0, 110.0, 120.0],
            spot_override: Some(0.0),
            dividend_yield_override: None,
        };

        let err = validate_svi_surface_step(&params, &MarketContext::new())
            .expect_err("non-positive spot override should fail preflight");
        assert!(err.to_string().to_lowercase().contains("spot"));
    }

    #[test]
    fn preflight_rejects_svi_surface_non_positive_target_strike() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let params = SviSurfaceParams {
            expiry_extrapolation: crate::api::schema::FittedExpiryExtrapolation::Error,
            slice_vol_tolerance: 0.005,
            fit_controls: finstack_quant_models::volatility::svi::SviFitControls {
                seed: finstack_quant_models::volatility::svi::SviParams::new(
                    0.04, 0.1, 0., 0., 0.1,
                )
                .expect("interior seed"),
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 300,
                density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
                density_tolerance: 1e-10,
            },
            vol_surface_id: "SPX-SVI".to_string(),
            base_date,
            underlying_ticker: "SPX".to_string(),
            discount_curve_id: None,
            target_expiries: vec![0.5, 1.0],
            target_strikes: vec![0.0, 90.0, 100.0, 110.0, 120.0],
            spot_override: None,
            dividend_yield_override: None,
        };

        let err = validate_svi_surface_step(&params, &crate::test_support::spx_market())
            .expect_err("non-positive target strike should fail preflight");
        assert!(err.to_string().to_lowercase().contains("strike"));
    }
}
