//! Bootstrapper for base correlation curves built from tranche quotes.

use crate::CalibrationReport;
use crate::api::schema::BaseCorrelationParams;
use crate::build::cds_tranche::{CdsTrancheBuildOverrides, build_cds_tranche_instrument};
use crate::build::context::BuildCtx;
use crate::config::CalibrationConfig;
use crate::quotes::CdsTrancheQuote;
use crate::quotes::{ExtractQuotes, MarketQuote};
use crate::solver::bootstrap;
use crate::solver::traits::BootstrapTarget;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
use finstack_quant_core::types::TrancheStrike;
use finstack_quant_valuations_core::market::conventions::ConventionRegistry;
#[cfg(test)]
use finstack_quant_valuations_credit::CdsDateRegime;
use finstack_quant_valuations_credit::cds_tranche::{CdsTranchePricer, PreparedTranche};
use std::sync::Arc;

#[cfg(test)]
#[path = "../../tests/performance/base_correlation.rs"]
mod performance_diagnostics;

/// Prepared CDS tranche quote paired with its normalized detachment percentage.
#[derive(Debug, Clone)]
pub(crate) struct CdsTrancheCalibrationQuote {
    pub(crate) quote: CdsTrancheQuote,
    prepared: Arc<PreparedTranche>,
    notional: f64,
    pub(crate) detachment_pct: f64,
}

/// A full-pool cap is independent of correlation and cannot identify a fitted knot.
fn validate_detachment_points(points: &[f64]) -> Result<()> {
    let mut knots = finstack_quant_core::FxHashSet::default();
    for d in points {
        if !d.is_finite() || *d <= 0.0 || *d >= 1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "fitted detachment point {d} must be a fraction in (0, 1) (e.g. 0.03 for 3%)"
            )));
        }
        let strike = TrancheStrike::from_fraction(*d)?;
        if !knots.insert(strike.as_percent().to_bits()) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "duplicate or colliding detachment at {}%",
                strike.as_percent()
            )));
        }
    }
    Ok(())
}

/// Validate that a quote's index matches the expected index.
fn validate_quote_index(quote_index: &str, expected_index: &str) -> Result<()> {
    if quote_index != expected_index {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Tranche quote index '{quote_index}' does not match params.index_id '{expected_index}'"
        )));
    }
    Ok(())
}

/// Validate that a detachment point is in the expected set (if non-empty).
fn validate_detachment_in_expected(detachment: f64, expected: &[f64]) -> Result<()> {
    if expected.is_empty() {
        return Ok(());
    }
    let found = expected.contains(&detachment);
    if !found {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Tranche detachment fraction {detachment} not in params.detachment_points {expected:?}"
        )));
    }
    Ok(())
}

/// Validate that all expected detachments were seen in the quotes.
fn validate_all_detachments_seen(expected: &[f64], seen: &[f64]) -> Result<()> {
    for exp in expected {
        if !seen.contains(exp) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Missing tranche detachment {exp} from quotes"
            )));
        }
    }
    Ok(())
}

/// Bootstrapper that calibrates a [`BaseCorrelationCurve`] from tranche quotes.
pub(crate) struct BaseCorrelationTarget {
    /// Calibration inputs (curve IDs, schedule conventions, detachment points).
    pub params: BaseCorrelationParams,
    /// Immutable source market used only while preparing quotes.
    context: MarketContext,
    /// Reusable tranche pricer retaining lazy copula and quadrature caches.
    pricer: CdsTranchePricer,
}

impl BaseCorrelationTarget {
    /// Create a new base correlation bootstrapper.
    pub(crate) fn new(params: BaseCorrelationParams, base_context: MarketContext) -> Result<Self> {
        let pricer = CdsTranchePricer::with_copula(params.copula.clone())?;
        Ok(Self {
            params,
            context: base_context,
            pricer,
        })
    }

    fn validate_monotone_and_bounds(knots: &[(f64, f64)]) -> Result<()> {
        if knots.windows(2).any(|w| w[1].0 <= w[0].0) {
            return Err(finstack_quant_core::Error::Validation(
                "base correlation knots must have strictly increasing detachments".to_string(),
            ));
        }

        for (detachment, corr) in knots {
            if !detachment.is_finite() || *detachment <= 0.0 || *detachment >= 100.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "fitted base correlation detachment must be finite and in (0, 100)".to_string(),
                ));
            }
            if !corr.is_finite() || *corr < 0.0 || *corr > 1.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "base correlation must be finite and in [0, 1]".to_string(),
                ));
            }
        }
        Ok(())
    }

    fn build_ctx(&self) -> BuildCtx {
        let mut curve_ids = FxHashMap::default();
        curve_ids.insert(
            "discount".to_string(),
            self.params.discount_curve_id.to_string(),
        );
        curve_ids.insert("credit".to_string(), self.params.index_id.clone());
        BuildCtx::new(self.params.base_date, self.params.notional, curve_ids)
    }

    fn build_overrides(&self) -> CdsTrancheBuildOverrides {
        CdsTrancheBuildOverrides {
            frequency: self.params.frequency,
            day_count: self.params.day_count,
            business_day_convention: self.params.business_day_convention,
            calendar_id: self.params.calendar_id.clone(),
            date_regime: self.params.date_regime,
        }
    }

    /// Build a single calibration quote from a tranche quote.
    fn build_calibration_quote(
        &self,
        quote: &CdsTrancheQuote,
        build_ctx: &BuildCtx,
        overrides: &CdsTrancheBuildOverrides,
    ) -> Result<CdsTrancheCalibrationQuote> {
        // Retain the contractual upfront so pricing discounts it to settlement
        // using the same cashflow rules as the instrument exposed to callers.
        let instrument =
            build_cds_tranche_instrument(quote, build_ctx, overrides).map_err(|e| {
                finstack_quant_core::Error::Validation(format!(
                    "Failed to build tranche instrument: {e}"
                ))
            })?;

        Ok(CdsTrancheCalibrationQuote {
            quote: quote.clone(),
            prepared: Arc::new(self.pricer.prepare(
                &instrument,
                &self.context,
                self.params.base_date,
            )?),
            notional: instrument.notional.amount(),
            detachment_pct: instrument.detach_pct,
        })
    }

    fn prepare_quotes(
        &self,
        quotes: Vec<CdsTrancheQuote>,
    ) -> Result<Vec<CdsTrancheCalibrationQuote>> {
        // Compare source fractions before rounding to percent so two fractions
        // that map to one knot cannot satisfy each other's quote requirements.
        let expected_detachments = &self.params.detachment_points;
        validate_detachment_points(expected_detachments)?;
        let build_ctx = self.build_ctx();
        let overrides = self.build_overrides();

        let mut prepared: Vec<CdsTrancheCalibrationQuote> = Vec::with_capacity(quotes.len());
        let mut seen_detachments = Vec::new();

        for q in quotes {
            if q.convention.currency != self.params.currency {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "tranche quote {} currency {} differs from the fitted pool currency {}",
                    q.id, q.convention.currency, self.params.currency
                )));
            }
            if let Some(first) = prepared.first()
                && (first.quote.credit_events != q.credit_events
                    || first.quote.convention != q.convention)
            {
                return Err(finstack_quant_core::Error::Validation(
                    "base correlation quotes must refer to one pool history and contract convention".into(),
                ));
            }
            validate_quote_index(q.index.as_str(), &self.params.index_id)?;
            if q.series != self.params.series {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Tranche quote series {} does not match params.series {}",
                    q.series, self.params.series
                )));
            }
            ConventionRegistry::try_global()?.resolve_cds(&q.convention)?;

            validate_detachment_in_expected(q.detachment, expected_detachments)?;
            if q.index_version != self.params.index_version || q.maturity != self.params.maturity {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Tranche quote {} has version {} and maturity {}, expected version {} and maturity {}",
                    q.id(),
                    q.index_version,
                    q.maturity,
                    self.params.index_version,
                    self.params.maturity
                )));
            }

            let calib_quote = self.build_calibration_quote(&q, &build_ctx, &overrides)?;
            seen_detachments.push(q.detachment);
            prepared.push(calib_quote);
        }

        prepared.sort_by(|a, b| a.detachment_pct.total_cmp(&b.detachment_pct));
        for (i, row) in prepared.iter().enumerate() {
            let a = row.quote.attachment;
            let d = row.quote.detachment;
            let duplicate = i > 0 && row.detachment_pct <= prepared[i - 1].detachment_pct;
            let fitted_attachment = a == 0.0
                || prepared[..i]
                    .binary_search_by(|previous| previous.quote.detachment.total_cmp(&a))
                    .is_ok();
            if d == 1.0 || duplicate || !fitted_attachment {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "tranche {} does not identify a new base correlation: require a unique detachment below 100% and zero or previously fitted attachment",
                    row.quote.id
                )));
            }
        }

        // Validate all expected detachments were seen
        if !expected_detachments.is_empty() {
            validate_all_detachments_seen(expected_detachments, &seen_detachments)?;
        }

        Ok(prepared)
    }

    /// Prepare quotes and run the sequential bootstrap for base correlation.
    pub(crate) fn solve(
        params: &BaseCorrelationParams,
        quotes: &[MarketQuote],
        context: &MarketContext,
        global_config: &CalibrationConfig,
    ) -> Result<(
        BaseCorrelationCurve,
        finstack_quant_core::market_data::term_structures::CreditIndexData,
        CalibrationReport,
    )> {
        let tranche_quotes: Vec<CdsTrancheQuote> = quotes.extract_quotes();
        if tranche_quotes.is_empty() {
            return Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::TooFewPoints,
            ));
        }

        let index = context.get_credit_index(&params.index_id)?;
        let mut bindings = index.correlation_bindings().to_vec();
        let binding =
            finstack_quant_core::market_data::term_structures::TrancheCorrelationBinding {
                series: params.series,
                index_version: params.index_version,
                maturity: params.maturity,
                curve_id: params.curve_id.clone(),
                copula_fingerprint: finstack_quant_core::canonical::content_hash(&params.copula)?,
            };
        // A refit can replace its own source. A distinct contract requires its own key.
        bindings.retain(|existing| existing != &binding);
        bindings.push(binding);
        // The solver will provide the trial curve to each prepared quote, including the
        // first quote for a maturity that has never had a published correlation source.
        let preparation_market = context.clone().insert_credit_index(
            &params.index_id,
            index
                .to_builder()
                .correlation_bindings(Vec::new())
                .build()?,
        )?;
        let target = BaseCorrelationTarget::new(params.clone(), preparation_market)?;
        let prepared_quotes = target.prepare_quotes(tranche_quotes)?;

        let success_tolerance = prepared_quotes
            .iter()
            .map(|q| q.quote.fit_tolerance)
            .fold(0.0_f64, f64::max);
        let (curve, mut report) = bootstrap::bootstrap(
            &target,
            &prepared_quotes,
            Vec::new(),
            global_config,
            success_tolerance,
        )?;

        let knots: Vec<_> = curve
            .detachment_points()
            .iter()
            .copied()
            .zip(curve.correlations().iter().copied())
            .collect();
        for (i, quote) in prepared_quotes.iter().enumerate() {
            let residual = target.calculate_residual(&curve, quote)?;
            if !residual.is_finite() || residual.abs() > quote.quote.fit_tolerance {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "tranche {} repricing error {residual} exceeds its native quote tolerance {}",
                    quote.quote.id, quote.quote.fit_tolerance
                )));
            }
            let rho = knots[i].1;
            let low = (rho - 0.001).max(0.0);
            let high = (rho + 0.001).min(0.999);
            let trial = |rho| {
                let mut nodes = knots.clone();
                nodes[i].1 = rho;
                target.calculate_residual(&target.build_curve_for_solver(&nodes)?, quote)
            };
            let diff = (trial(high)? - trial(low)?).abs();
            if !diff.is_finite() || diff <= global_config.solver.tolerance() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "tranche {} has unresolved sensitivity to its base correlation",
                    quote.quote.id
                )));
            }
        }
        report.update_solver_config(global_config.solver.clone());

        let index_update = context
            .get_credit_index(params.index_id.as_str())?
            .to_builder()
            .correlation_bindings(bindings)
            .base_correlation_curve(Arc::new(curve.clone()))
            .build()?;
        Ok((curve, index_update, report))
    }
}

impl BootstrapTarget for BaseCorrelationTarget {
    type Quote = CdsTrancheCalibrationQuote;
    type Curve = BaseCorrelationCurve;

    fn quote_value(&self, quote: &Self::Quote) -> Option<f64> {
        Some(quote.quote.upfront_fraction)
    }

    fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
        quote.quote.id.as_str().to_string()
    }

    fn quote_time(&self, quote: &Self::Quote) -> Result<f64> {
        Ok(quote.detachment_pct)
    }

    fn build_curve_for_solver(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
        let mut sorted_knots = knots.to_vec();
        if sorted_knots.iter().any(|(d, _)| !d.is_finite()) {
            return Err(finstack_quant_core::Error::Validation(
                "base correlation knot detachments must be finite".to_string(),
            ));
        }

        sorted_knots.sort_by(|a, b| a.0.total_cmp(&b.0));

        if sorted_knots.is_empty() {
            return Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::TooFewPoints,
            ));
        }

        Self::validate_monotone_and_bounds(&sorted_knots)?;

        BaseCorrelationCurve::builder(self.params.curve_id.clone())
            .knots(sorted_knots)
            .build()
    }

    fn build_curve_final(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
        let curve = self.build_curve_for_solver(knots)?;
        let validation = curve.validate_shape();
        if !validation.is_monotonic {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Base correlation curve violates the calibration monotonicity policy: {:?}",
                validation.violations
            )));
        }
        Ok(curve)
    }

    fn residual_units(&self) -> crate::report::ResidualUnits {
        crate::report::ResidualUnits::DiscountedUpfrontFraction
    }

    fn calculate_residual(&self, curve: &Self::Curve, quote: &Self::Quote) -> Result<f64> {
        // Preserve tranche-notional scaling, including thin tranches. The
        // prepared object owns every non-correlation input for this solve.
        Ok(quote.prepared.price(curve)?.amount() / quote.notional)
    }

    fn initial_guess(&self, _quote: &Self::Quote, previous_knots: &[(f64, f64)]) -> Result<f64> {
        // Return the previous knot's correlation as both the starting point and the
        // lower bound for the monotonicity constraint (β(K₂) ≥ β(K₁) for K₂ > K₁).
        // For the first quote, return 0.0 (no constraint from previous knots).
        let prev = previous_knots.last().map(|(_, v)| *v).unwrap_or(0.0);
        Ok(prev.clamp(0.0, 0.999))
    }

    fn scan_points(&self, _quote: &Self::Quote, initial_guess: f64) -> Result<Vec<f64>> {
        // Base correlation is a bounded parameter in [0, 1) with a monotonicity
        // constraint: β(K₂) ≥ β(K₁) for K₂ > K₁. The `initial_guess` provides the
        // previous knot's correlation, which is the lower bound for valid solutions.
        //
        // Generate a dense bounded scan grid in [low, hi] so the solver only
        // explores the feasible region, avoiding validation errors from
        // non-monotonic trial curves.
        let mut pts = Vec::with_capacity(64);
        let hi = 0.999_f64;

        // Lower bound from monotonicity: new correlation >= previous correlation.
        let low = initial_guess.clamp(0.0, hi);

        pts.push(low);
        pts.push(hi);

        // Linear grid across the feasible region [low, hi].
        const N: usize = 6;
        for i in 0..=N {
            let x = low + (i as f64) / (N as f64) * (hi - low);
            pts.push(x);
        }

        // Extra refinement around a central estimate.
        // Start searching from a point in the interior of the feasible region.
        let center = if low < 0.5 {
            (low + 0.30).min(0.85)
        } else {
            (low + hi) / 2.0
        };
        for dx in [1e-4, 5e-4, 1e-3, 5e-3, 1e-2, 0.05] {
            for s in [-1.0, 1.0] {
                let x = (center + s * dx).clamp(low, hi);
                pts.push(x);
            }
        }

        pts.retain(|x| x.is_finite());
        pts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        pts.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        Ok(pts)
    }

    fn supports_nearest_first_bracketing(&self) -> bool {
        true
    }

    fn validate_knot(&self, _time: f64, value: f64) -> Result<()> {
        if !value.is_finite() || !(0.0..=0.999).contains(&value) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Base correlation must be in [0, 0.999], got {}",
                value
            )));
        }
        Ok(())
    }

    fn knot_bounds(&self, _quote: &Self::Quote, _time: f64) -> (Option<f64>, Option<f64>) {
        (Some(0.0), Some(0.999))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Date};
    use time::Month;

    fn test_params() -> BaseCorrelationParams {
        BaseCorrelationParams {
            copula: finstack_quant_models::correlation::CopulaSpec::Gaussian,
            index_id: "CDX.NA.IG".to_string(),
            series: 42,
            index_version: 1,
            curve_id: "CDX.NA.IG_CORR".into(),
            maturity: time::macros::date!(2030 - 06 - 20),
            base_date: Date::from_calendar_date(2025, Month::January, 2).expect("base date"),
            discount_curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            notional: 1_000_000.0,
            frequency: None,
            day_count: Some(finstack_quant_core::dates::DayCount::Act365F),
            business_day_convention: Some(BusinessDayConvention::Following),
            calendar_id: None,
            detachment_points: vec![0.03, 0.07],
            date_regime: CdsDateRegime::Bespoke,
        }
    }

    fn test_target() -> BaseCorrelationTarget {
        BaseCorrelationTarget::new(test_params(), MarketContext::new()).expect("test target")
    }

    #[test]
    fn solve_returns_refreshed_index_and_requires_the_index() {
        let mut envelope = crate::api::validate::parse_envelope(include_str!(
            "../../examples/market_bootstrap/05_cdx_base_correlation.json"
        ))
        .expect("reference envelope");
        let step = envelope.plan.steps.pop().expect("correlation step");
        let crate::api::schema::StepParams::BaseCorrelation(params) = step.params else {
            panic!("expected base correlation step");
        };
        let quotes: Vec<_> = envelope
            .market_data
            .iter()
            .filter_map(|datum| match datum.as_quote() {
                Some(quote @ MarketQuote::CdsTranche(_)) => Some(quote),
                _ => None,
            })
            .collect();
        let result =
            crate::api::engine::calibrate(&envelope).expect("preceding rate and hazard steps");
        let market = MarketContext::try_from(result.result.final_market).expect("source market");
        let original = market
            .get_credit_index(&params.index_id)
            .expect("original index");
        let (curve, index, report) =
            BaseCorrelationTarget::solve(&params, &quotes, &market, &envelope.plan.settings)
                .expect("base correlation solve");
        assert!(report.success);
        assert_eq!(
            index.base_correlation_curve().correlations(),
            curve.correlations()
        );
        assert_eq!(
            index.base_correlation_curve().detachment_points(),
            curve.detachment_points()
        );
        assert!(!Arc::ptr_eq(
            index.base_correlation_curve(),
            original.base_correlation_curve()
        ));
        assert!(Arc::ptr_eq(
            index.index_credit_curve(),
            original.index_credit_curve()
        ));
        assert_eq!(index.recovery_rate(), original.recovery_rate());
        assert_eq!(index.num_constituents(), original.num_constituents());

        let missing_index = MarketContext::new()
            .insert(
                market
                    .get_discount(&params.discount_curve_id)
                    .expect("discount")
                    .as_ref()
                    .clone(),
            )
            .expect("insert market curve")
            .insert(original.index_credit_curve().as_ref().clone())
            .expect("insert market curve");
        let error =
            BaseCorrelationTarget::solve(&params, &quotes, &missing_index, &envelope.plan.settings)
                .expect_err("missing index must fail");
        assert!(error.to_string().contains(&params.index_id), "{error}");
    }

    #[test]
    fn detachment_validator_covers_boundary_cases() {
        // Detachment points are decimals, like the tranche quotes they match.
        assert!(
            validate_detachment_points(&[0.005, 0.01, 0.03, 0.07, 0.1, 1.0_f64.next_down()])
                .is_ok()
        );
        assert!(validate_detachment_points(&[0.0]).is_err());
        assert!(validate_detachment_points(&[1.0]).is_err());
        assert!(validate_detachment_points(&[1.01]).is_err());
        assert!(validate_detachment_points(&[3.0, 7.0]).is_err());
        assert!(validate_detachment_points(&[0.03, 0.03]).is_err());
        assert!(validate_detachment_points(&[0.03, 0.03_f64.next_up()]).is_err());
        let mut wire = serde_json::to_value(test_params()).expect("params");
        wire["detachment_points"] = serde_json::json!([0.01]);
        assert!(serde_json::from_value::<BaseCorrelationParams>(wire.clone()).is_ok());
        for invalid in [0.0, 1.0] {
            wire["detachment_points"] = serde_json::json!([invalid]);
            assert!(serde_json::from_value::<BaseCorrelationParams>(wire.clone()).is_err());
        }
    }

    #[test]
    fn validate_monotone_and_bounds_rejects_invalid_knots() {
        assert!(
            BaseCorrelationTarget::validate_monotone_and_bounds(&[(3.0, 0.25), (7.0, 0.45)])
                .is_ok()
        );
        assert!(
            BaseCorrelationTarget::validate_monotone_and_bounds(&[(7.0, 0.45), (3.0, 0.25)])
                .is_err()
        );
        assert!(
            BaseCorrelationTarget::validate_monotone_and_bounds(&[(0.0, 0.25), (7.0, 0.45)])
                .is_err()
        );
        assert!(BaseCorrelationTarget::validate_monotone_and_bounds(&[(100.0, 0.45)]).is_err());
        assert!(
            BaseCorrelationTarget::validate_monotone_and_bounds(&[(3.0, 1.2), (7.0, 0.45)])
                .is_err()
        );
    }

    #[test]
    fn build_curve_preserves_fitted_singleton() {
        let target = test_target();

        let single = target
            .build_curve_for_solver(&[(7.0, 0.25)])
            .expect("single fitted knot should be preserved");
        assert_eq!(single.detachment_points(), &[7.0]);
        assert_eq!(single.correlations(), &[0.25]);

        let unsorted = target
            .build_curve_for_solver(&[(10.0, 0.4), (3.0, 0.2), (10.0 + 1e-13, 0.4)])
            .expect("distinct knots survive sorting");
        assert_eq!(unsorted.detachment_points(), &[3.0, 10.0, 10.0 + 1e-13]);
        assert_eq!(unsorted.correlations(), &[0.2, 0.4, 0.4]);
        assert!(
            target
                .build_curve_for_solver(&[(7.0, 0.25), (7.0, 0.45)])
                .is_err()
        );
    }

    #[test]
    fn build_curve_final_rejects_non_arbitrage_free_shape() {
        let err = test_target()
            .build_curve_final(&[(3.0, 0.7), (7.0, 0.4)])
            .expect_err("decreasing base correlation should fail final validation");
        assert!(err.to_string().contains("monotonicity policy"));
    }

    #[test]
    fn helper_accessors_and_validate_knot_respect_bounds() {
        let target = test_target();

        assert!(
            validate_detachment_in_expected(0.03_f64.next_up(), &target.params.detachment_points)
                .is_err()
        );
        let ctx = target.build_ctx();
        assert_eq!(ctx.as_of(), target.params.base_date);
        assert!((ctx.notional() - 1_000_000.0).abs() < 1e-12);

        let overrides = target.build_overrides();
        assert_eq!(overrides.day_count, target.params.day_count);
        assert_eq!(
            overrides.business_day_convention,
            target.params.business_day_convention
        );
        assert_eq!(overrides.date_regime, target.params.date_regime);

        assert!(target.validate_knot(7.0, 0.5).is_ok());
        assert!(target.validate_knot(7.0, 1.1).is_err());
    }
}
