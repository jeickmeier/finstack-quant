//! Student-t degrees of freedom calibration for credit portfolio models.
//!
//! Calibrates the `df` (degrees of freedom) parameter of a Student-t copula
//! by repricing market tranche upfront quotes. Uses Brent root-finding to
//! solve for zero NPV of the tranche including its settlement-dated upfront.
//!
//! # Mathematical Background
//!
//! The Student-t copula introduces tail dependence -- the tendency for joint
//! defaults to cluster during market stress more than Gaussian correlation
//! predicts. The degrees of freedom parameter `df` controls the severity of
//! this clustering: lower `df` means heavier tails and more tail dependence.
//!
//! This calibration target finds the `df` value that, when combined with the
//! specified flat asset correlation, best reproduces the observed tranche
//! upfront quote.
//!
//! # Calibration Algorithm
//!
//! 1. For each candidate `df`, build a Student-t copula
//! 2. Price the reference tranche, including the quoted upfront at cash settlement
//! 3. Normalize its NPV by tranche notional (a discounted upfront fraction)
//! 4. Solve inside the requested `df` bounds and require the returned parameter
//!    to reprice within the quoted discounted upfront tolerance
//!
//! # References
//!
//! - Demarta, S., & McNeil, A. J. (2005). "The t Copula and Related Copulas." `docs/REFERENCES.md#demarta-mcneil-2005-t-copula` `docs/REFERENCES.md#mcneil-frey-embrechts-qrm`
//! - Hull, J., Predescu, M., & White, A. (2005). "The valuation of correlation-
//!   dependent credit derivatives using a structural model."

use crate::CalibrationReport;
use crate::api::schema::StudentTParams;
use crate::build::CreditBuildCtx;
use crate::build::cds_tranche::build_cds_tranche_instrument;
use crate::config::CalibrationConfig;
use crate::quotes::MarketQuote;
use crate::solver::bracketing::{ScanStrategy, bracket_solve_1d};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::{MarketContext, StudentTFit};
use finstack_quant_models::correlation::CopulaSpec;
use finstack_quant_valuations_credit::cds_tranche::{CdsTranche, CdsTranchePricer};
use std::collections::BTreeMap;

/// Calibrator for Student-t copula degrees of freedom from tranche quotes.
///
/// Searches over the `df` parameter space to match observed tranche upfront
/// quotes using Brent root-finding. The calibrated `df` is stored in the
/// market context together with its fixed correlation and dated tranche identity.
pub(crate) struct StudentTTarget {
    /// Parameters defining the calibration structure.
    pub(crate) params: StudentTParams,
    /// Baseline market context used when pricing trial copula configurations.
    pub(crate) base_context: MarketContext,
    /// Global calibration settings (solver controls).
    pub(crate) config: CalibrationConfig,
}

impl StudentTTarget {
    /// Validate the scalar search domain and fixed asset correlation.
    ///
    /// # Arguments
    ///
    /// * `params` - Degrees-of-freedom bounds and initial guess, with a finite
    ///   asset correlation in `[0, 1)`; the initial guess must lie inside the bounds.
    pub(crate) fn validate_params(params: &StudentTParams) -> Result<()> {
        if !params.notional.is_finite() || params.notional <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "Student-t original pool notional must be finite and positive".into(),
            ));
        }
        if params.fit_id.trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "Student-t fit ID is empty".into(),
            ));
        }
        let (lo, hi) = params.df_bounds;
        if !lo.is_finite()
            || !hi.is_finite()
            || CopulaSpec::student_t(hi).is_err()
            || lo <= 2.0
            || lo >= hi
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Student-t df_bounds must satisfy 2.0 < lo < hi <= 1e8; got ({lo}, {hi})"
            )));
        }
        if !params.initial_df.is_finite() || !(lo..=hi).contains(&params.initial_df) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Student-t initial_df must lie inside df_bounds [{lo}, {hi}]; got {}",
                params.initial_df
            )));
        }
        if !params.correlation.is_finite() || !(0.0..1.0).contains(&params.correlation) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Student-t correlation must be finite and in [0, 1); got {}",
                params.correlation
            )));
        }
        Ok(())
    }

    /// Create a calibrator after checking its scalar domain and correlation.
    ///
    /// # Arguments
    ///
    /// * `params` - Search bounds, an in-bounds initial guess and fixed correlation.
    /// * `base_context` - Discount, hazard and index curves used for trial pricing.
    /// * `config` - Numerical solver controls distinct from the observed quote acceptance tolerance.
    pub(crate) fn new(
        params: StudentTParams,
        base_context: MarketContext,
        config: CalibrationConfig,
    ) -> Result<Self> {
        Self::validate_params(&params)?;
        Ok(Self {
            params,
            base_context,
            config,
        })
    }

    /// Execute the full calibration for a Student-t df step.
    ///
    /// This is a scalar calibration: it finds a single `df` value that
    /// minimizes the pricing residual for a reference tranche. The runtime
    /// stores the fitted law and its calibrated tranche identity in the market context.
    ///
    /// # Returns
    ///
    /// The calibrated degrees of freedom and its fit report, ready for the
    /// runtime to publish under the authored fit ID.
    pub(crate) fn solve(
        params: &StudentTParams,
        quotes: &[MarketQuote],
        context: &MarketContext,
        global_config: &CalibrationConfig,
    ) -> Result<(StudentTFit, CalibrationReport)> {
        Self::validate_params(params)?;
        let tranche_quote = quotes
            .iter()
            .find_map(|quote| match quote {
                MarketQuote::CdsTranche(tranche_quote)
                    if tranche_quote.id().as_str() == params.tranche_instrument_id =>
                {
                    Some(tranche_quote.clone())
                }
                _ => None,
            })
            .ok_or_else(|| {
                finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
                    id: format!("CDS tranche quote '{}'", params.tranche_instrument_id),
                })
            })?;

        let index_id = tranche_quote.index.clone();
        let attachment = tranche_quote.attachment;
        let detachment = tranche_quote.detachment;

        let _ = context.get_discounting(&params.discount_curve_id)?;
        let exposure_fingerprint = context
            .get_credit_index(&index_id)?
            .get_exposure_fingerprint(&index_id)?;
        let as_of = params.base_date;

        if attachment == 0.0 && detachment == 1.0 {
            return Err(finstack_quant_core::Error::Validation(
                "whole-index tranche cannot identify Student-t degrees of freedom".into(),
            ));
        }
        let build_context = CreditBuildCtx::new(
            as_of,
            params.notional,
            params.discount_curve_id.clone(),
            index_id,
        );
        let tranche = build_cds_tranche_instrument(&tranche_quote, &build_context)?;

        let calibrator = Self::new(params.clone(), context.clone(), global_config.clone())?;
        let (df, report) = calibrator.calibrate_df(&tranche, as_of, tranche_quote.fit_tolerance)?;
        let fit = StudentTFit {
            id: params.fit_id.clone(),
            quote_id: tranche_quote.id().to_string(),
            index_id: tranche_quote.index,
            exposure_fingerprint,
            series: tranche_quote.series,
            index_version: tranche_quote.index_version,
            maturity: tranche_quote.maturity,
            discount_curve_id: params.discount_curve_id.clone(),
            base_date: as_of,
            attachment: tranche_quote.attachment,
            detachment: tranche_quote.detachment,
            degrees_of_freedom: df,
            correlation: params.correlation,
        };
        Ok((fit, report))
    }

    /// Run the Brent root-finding calibration over the df domain.
    fn calibrate_df(
        &self,
        tranche: &CdsTranche,
        as_of: Date,
        acceptance_tolerance: f64,
    ) -> Result<(f64, CalibrationReport)> {
        let (df_lo, df_hi) = self.params.df_bounds;
        let initial_df = self.params.initial_df;
        let max_iters = self.config.solver.max_iterations();

        // The residual is the complete quote-built contract's NPV divided by
        // tranche notional. The upfront cashflow is discounted at its contractual
        // settlement date by the pricer, just like the premium/protection legs.

        let first_pricing_error = std::cell::RefCell::new(None);
        let price_residual = |df: f64| -> f64 {
            if !df.is_finite() || !(df_lo..=df_hi).contains(&df) {
                return f64::INFINITY;
            }
            let Ok(copula) = CopulaSpec::student_t(df) else {
                return f64::INFINITY;
            };
            let Ok(pricer) =
                CdsTranchePricer::with_fixed_correlation(copula, self.params.correlation)
            else {
                return f64::INFINITY;
            };
            match pricer.price_tranche(tranche, &self.base_context, as_of) {
                Ok(npv) => npv.amount() / tranche.notional.amount(),
                Err(error) => {
                    first_pricing_error.borrow_mut().get_or_insert(error);
                    f64::INFINITY
                }
            }
        };

        let scan = self.build_scan_grid(df_lo, df_hi, initial_df);
        let (root, diagnostics) = bracket_solve_1d(
            &price_residual,
            initial_df,
            &scan,
            self.config.solver.tolerance(),
            max_iters,
            ScanStrategy::NearestFirst,
        )?;
        if diagnostics.best_value.is_none()
            && let Some(error) = first_pricing_error.take()
        {
            return Err(error);
        }
        let calibrated_df = root
            .filter(|df| {
                df.is_finite() && (df_lo..=df_hi).contains(df) && diagnostics.is_sign_change_bracket
            })
            .ok_or_else(|| finstack_quant_core::Error::Calibration {
                message: "Student-t df calibration failed to identify a bracketed root".into(),
                category: "student_t_df".into(),
            })?;
        let residual = price_residual(calibrated_df);
        let h = (calibrated_df.abs() * 1e-3).max(1e-4);
        let left = (calibrated_df - h).max(df_lo);
        let right = (calibrated_df + h).min(df_hi);
        let change = (price_residual(right) - price_residual(left)).abs();
        if right <= left || !change.is_finite() || change <= self.config.solver.tolerance() {
            return Err(finstack_quant_core::Error::Validation(
                "Student-t quote has unresolved local df sensitivity".into(),
            ));
        }
        let eval_count = diagnostics.eval_count + 3;

        if !residual.is_finite() || residual.abs() > acceptance_tolerance {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Student-t df calibration failed: df={calibrated_df:.4} has residual {residual:.2e}, exceeding tolerance {acceptance_tolerance:.2e}"
                ),
                category: "student_t_df".to_string(),
            });
        }
        let reason = format!(
            "Student-t df calibration converged: df={:.4}",
            calibrated_df
        );

        let mut residuals = BTreeMap::new();
        residuals.insert(
            format!("{}_df", self.params.tranche_instrument_id),
            residual,
        );

        let report = CalibrationReport::new(residuals, eval_count, true, &reason)
            .with_success_tolerance(acceptance_tolerance)
            .with_metadata("calibration_type", "student_t_df")
            .with_solver_method(crate::report::SolverMethod::ScalarRootFind)
            .with_residual_units(crate::report::ResidualUnits::DiscountedUpfrontFraction)
            .with_metadata("tranche_instrument_id", &self.params.tranche_instrument_id)
            .with_metadata("calibrated_df", calibrated_df.to_string())
            .with_metadata("fixed_correlation", self.params.correlation.to_string())
            .with_metadata(
                "discount_curve_id",
                self.params.discount_curve_id.to_string(),
            )
            .with_metadata("df_bounds", format!("[{:.2}, {:.2}]", df_lo, df_hi))
            .with_model_version(crate::versions::STUDENT_T_COPULA);
        let mut report = report;
        report.update_solver_config(self.config.solver.clone());

        Ok((calibrated_df, report))
    }

    /// Build a scan grid for the Brent solver over the df domain.
    fn build_scan_grid(&self, lo: f64, hi: f64, initial: f64) -> Vec<f64> {
        let mut pts = Vec::with_capacity(64);
        pts.push(lo);
        pts.push(hi);
        pts.push(initial);

        // Linear grid.
        const N: usize = 8;
        for i in 0..=N {
            let t = i as f64 / N as f64;
            let df = lo + t * (hi - lo);
            pts.push(df);
        }

        // Extra refinement around the initial guess.
        for delta in [0.1, 0.25, 0.5, 1.0, 2.0, 5.0] {
            for sign in [-1.0, 1.0] {
                let df = initial + sign * delta;
                if df > lo && df < hi {
                    pts.push(df);
                }
            }
        }

        pts.retain(|x| x.is_finite() && (lo..=hi).contains(x));
        pts.sort_by(|a, b| a.total_cmp(b));
        pts.dedup();
        pts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::schema::{CalibrationEnvelope, CalibrationPlan, CalibrationStep, StepParams};
    use crate::quotes::CdsTrancheQuote;
    use crate::quotes::QuoteId;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::{
        BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
    };
    use finstack_quant_valuations_core::market::conventions::ids::{
        CdsConventionKey, CdsDocClause,
    };
    use std::sync::Arc;
    use time::Month;

    fn params() -> StudentTParams {
        StudentTParams {
            base_date: time::macros::date!(2025 - 03 - 21),
            notional: 1_000_000.0,
            fit_id: "TRANCHE-1_STUDENT_T_DF".into(),
            tranche_instrument_id: "TRANCHE-1".to_string(),
            discount_curve_id: "USD-OIS".into(),
            initial_df: 32.0,
            df_bounds: (16.0, 48.0),
            correlation: 0.3,
        }
    }

    fn fixture_market(base_date: Date, rate: f64) -> MarketContext {
        let discount = DiscountCurve::flat("USD-OIS", base_date, rate, DayCount::Act365F)
            .expect("discount curve");
        let hazard = HazardCurve::builder("CDX_HAZARD")
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(1.0, 0.5), (5.0, 0.5), (10.0, 0.5)])
            .build()
            .expect("hazard curve");
        let correlation = BaseCorrelationCurve::builder("CDX_CORR")
            .knots([(3.0, 0.3), (7.0, 0.3)])
            .build()
            .expect("correlation curve");
        let index = CreditIndexData::builder()
            .homogeneous(4, 0.4)
            .index_credit_curve(Arc::new(hazard.clone()))
            .base_correlation_curve(Arc::new(correlation.clone()))
            .numeric_tranche(
                42,
                1,
                time::macros::date!(2025 - 06 - 20),
                base_date,
                CopulaSpec::Gaussian.fingerprint().expect("Gaussian law"),
            )
            .build()
            .expect("credit index");
        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve")
            .insert(correlation)
            .expect("insert market curve")
            .insert_credit_index("CDX.NA.IG", index)
            .expect("credit-index dependencies")
    }

    fn fixture_quote(upfront_fraction: f64) -> CdsTrancheQuote {
        CdsTrancheQuote {
            schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
                first_accrual_day: time::macros::date!(2025 - 03 - 20),
                calendar_id: "usny".into(),
            },
            terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
                first_covered_day: time::macros::date!(2025 - 03 - 20),
                settlement:
                    finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(),
            },
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
            settlement_date: time::macros::date!(2025 - 03 - 26),
            credit_events: Vec::new(),
            id: QuoteId::new("TRANCHE-1"),
            index: "CDX.NA.IG".to_string(),
            series: 42,
            index_version: 1,
            attachment: 0.03,
            detachment: 0.07,
            maturity: Date::from_calendar_date(2025, Month::June, 20).expect("maturity"),
            upfront_fraction,
            coupon_bp: 500.0,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }
    }

    fn quoted_tranche(quote: &CdsTrancheQuote, base_date: Date) -> CdsTranche {
        build_cds_tranche_instrument(
            quote,
            &CreditBuildCtx::new(base_date, params().notional, "USD-OIS", "CDX.NA.IG"),
        )
        .expect("quote-built tranche")
    }

    fn pricer(df: f64) -> CdsTranchePricer {
        CdsTranchePricer::with_fixed_correlation(
            CopulaSpec::student_t(df).expect("Student-t copula"),
            0.3,
        )
        .expect("tranche pricer")
    }

    // Four equally weighted names, one default exhausts the 3–7% slice.
    // Independent normal/chi-square quadrature (160 points per dimension)
    // at nu 32, rho 30%, 50% flat hazard gives 0.332579003639547 for
    // at least one default over 91 days. Discount each civil-close increment.
    // The day-91 coupon has 76.55196834406846 expected opening-balance
    // days from March 20 through June 20 inclusive. Cash settles on day 5.
    const THREE_PERCENT_UPFRONT: f64 = 0.3210250060475834;
    const FIFTEEN_PERCENT_UPFRONT: f64 = 0.31737767563447056;

    fn student_t_envelope(
        params: StudentTParams,
        market: &MarketContext,
        quote: CdsTrancheQuote,
    ) -> CalibrationEnvelope {
        let (prior_market, mut market_data) = crate::test_support::split_market_context(market);
        market_data.push(crate::api::market_datum::MarketDatum::CdsTrancheQuote(
            quote,
        ));
        CalibrationEnvelope {
            schema_url: None,
            schema: crate::api::schema::CalibrationSchema::CURRENT,
            plan: CalibrationPlan {
                id: "student-t-bounds".to_string(),
                description: None,
                quote_sets: [("quotes".to_string(), vec![QuoteId::new("TRANCHE-1")])]
                    .into_iter()
                    .collect(),
                settings: CalibrationConfig::default(),
                steps: vec![CalibrationStep {
                    id: "student".to_string(),
                    quote_set: "quotes".to_string(),
                    params: StepParams::StudentT(params),
                }],
            },
            market_data,
            prior_market,
        }
    }

    #[test]
    fn student_t_out_of_bounds_initial_guess_fails_public_preflight() {
        let base_date = Date::from_calendar_date(2025, Month::March, 21).expect("base date");
        let market = fixture_market(base_date, 0.03);
        let quote = fixture_quote(THREE_PERCENT_UPFRONT);
        let mut params = params();
        params.df_bounds = (20.0, 30.0);
        let envelope = student_t_envelope(params, &market, quote);
        let error = crate::api::engine::calibrate(&envelope).expect_err(
            "an exact fit outside the requested domain must not be clamped and accepted",
        );
        assert!(
            error
                .to_string()
                .contains("initial_df must lie inside df_bounds")
        );
    }

    #[test]
    fn student_t_parameter_validation_rejects_invalid_domains_and_correlation() {
        for bounds in [
            (2.0, 12.0),
            (12.0, 12.0),
            (12.0, 2.5),
            (f64::NAN, 12.0),
            (5.0, 1e9),
        ] {
            let mut invalid = params();
            invalid.df_bounds = bounds;
            assert!(StudentTTarget::validate_params(&invalid).is_err());
        }
        for initial in [2.1, 49.0, f64::NAN, f64::INFINITY] {
            let mut invalid = params();
            invalid.initial_df = initial;
            assert!(StudentTTarget::validate_params(&invalid).is_err());
        }
        for correlation in [-0.01, 1.0, f64::NAN, f64::INFINITY] {
            let mut invalid = params();
            invalid.correlation = correlation;
            assert!(StudentTTarget::validate_params(&invalid).is_err());
        }
    }

    #[test]
    fn student_t_scan_grid_stays_inside_requested_bounds() {
        let target =
            StudentTTarget::new(params(), MarketContext::new(), CalibrationConfig::default())
                .expect("valid target");
        for initial in [6.0, 20.0, f64::NAN] {
            let grid = target.build_scan_grid(2.5, 12.0, initial);
            assert!(
                grid.iter()
                    .all(|df| df.is_finite() && (2.5..=12.0).contains(df))
            );
            assert_eq!(grid.first(), Some(&2.5));
            assert_eq!(grid.last(), Some(&12.0));
        }
    }

    #[test]
    fn student_t_narrow_domains_preserve_distinct_scan_endpoints() {
        let target =
            StudentTTarget::new(params(), MarketContext::new(), CalibrationConfig::default())
                .expect("valid target");
        for initial in [5.0, 5.01] {
            let grid = target.build_scan_grid(5.0, 5.01, initial);
            assert!(grid.len() >= 8);
            assert_eq!(grid.first(), Some(&5.0));
            assert_eq!(grid.last(), Some(&5.01));
        }
        let adjacent = f64::from_bits(5.0_f64.to_bits() + 1);
        let grid = target.build_scan_grid(5.0, adjacent, 5.0);
        assert_eq!(grid, vec![5.0, adjacent]);
    }

    #[test]
    fn student_t_narrow_domains_fail_public_calibration_without_panicking() {
        let base_date = Date::from_calendar_date(2025, Month::March, 21).expect("base date");
        let market = fixture_market(base_date, 0.03);
        let quote = fixture_quote(0.25);
        let adjacent = f64::from_bits(20.0_f64.to_bits() + 1);
        for (upper, expected_error) in [
            (20.01, "Student-t df calibration failed"),
            (adjacent, "scan grid has"),
        ] {
            for initial in [20.0, upper] {
                let mut params = params();
                params.df_bounds = (20.0, upper);
                params.initial_df = initial;
                StudentTTarget::validate_params(&params).expect("valid narrow parameter domain");
                let trade = quoted_tranche(&quote, base_date);
                let initial_residual = pricer(initial)
                    .price_tranche(&trade, &market, base_date)
                    .expect("initial full-trade price")
                    .amount();
                assert!(initial_residual.abs() > 40., "the scan must run");
                let envelope = student_t_envelope(params, &market, quote.clone());
                let error = crate::api::engine::calibrate(&envelope)
                    .expect_err("an unreachable quote must return a checked calibration error");
                assert!(
                    error.to_string().contains(expected_error),
                    "unexpected error for [{}, {}]: {error}",
                    20.0,
                    upper
                );
            }
        }
    }

    #[test]
    fn whole_portfolio_quote_cannot_identify_tail_dependence() {
        let settings = params();
        let market = fixture_market(settings.base_date, 0.03);
        let mut quote = fixture_quote(0.0);
        quote.attachment = 0.0;
        quote.detachment = 1.0;
        let error = StudentTTarget::solve(
            &settings,
            &[MarketQuote::CdsTranche(quote)],
            &market,
            &CalibrationConfig::default(),
        )
        .expect_err("no df exposure");
        assert!(error.to_string().contains("cannot identify"));
    }

    #[test]
    fn student_t_reprices_upfront_at_cash_settlement() {
        let base_date = Date::from_calendar_date(2025, Month::March, 21).expect("base date");
        let market = fixture_market(base_date, 0.15);
        let quote = fixture_quote(FIFTEEN_PERCENT_UPFRONT);
        let no_upfront = quoted_tranche(&fixture_quote(0.0), base_date);
        let no_upfront_pv = pricer(32.0)
            .price_tranche(&no_upfront, &market, base_date)
            .expect("no-upfront price")
            .amount();
        // USD 40,000 tranche notional. A missing settlement discount
        // would change today's answer by over USD 26.
        assert!((no_upfront_pv - 12_669.047_971_195_01).abs() < 1e-7);
        let settings = StudentTParams {
            initial_df: 24.,
            ..params()
        };
        let (fit, report) = StudentTTarget::solve(
            &settings,
            &[MarketQuote::CdsTranche(quote.clone())],
            &market,
            &CalibrationConfig::default(),
        )
        .expect("the exact settled quote should calibrate");
        let df = fit.degrees_of_freedom;
        assert!((df - 32.0).abs() < 1e-6);
        assert!(report.success);
        assert!(report.max_residual < 1e-12);
        assert_eq!(report.success_tolerance, Some(1e-3));
        let full_trade_pv = pricer(df)
            .price_tranche(&quoted_tranche(&quote, base_date), &market, base_date)
            .expect("full quote-built trade price")
            .amount();
        assert!(full_trade_pv.abs() < 4e-8);
        // The ordinary instrument price must consume exactly the fitted law and flat basis.
        let mut fitted_market = market.clone();
        fitted_market
            .insert_student_t_fit_mut(fit)
            .expect("publish fitted model");
        use finstack_quant_core::market_data::context::MarketContextState;
        let wire =
            serde_json::to_vec(&MarketContextState::try_from(&fitted_market).expect("snapshot"))
                .expect("serialize fitted basis");
        let state: MarketContextState = serde_json::from_slice(&wire).expect("read fitted basis");
        let fitted_market = MarketContext::try_from(state).expect("restored fit");
        let mut trade = quoted_tranche(&quote, base_date);
        trade.copula =
            finstack_quant_valuations_credit::cds_tranche::TrancheCopula::FittedStudentT {
                fit_id: settings.fit_id,
            };
        let published_pv = finstack_quant_valuations_core::instruments::Instrument::value(
            &trade,
            &fitted_market,
            base_date,
        )
        .expect("ordinary fitted PV");
        assert!(published_pv.amount().abs() < 4e-6);
        let mut different = trade.clone();
        different.detach_pct = trade.detach_pct.next_up();
        let mismatch = finstack_quant_valuations_core::instruments::Instrument::value(
            &different,
            &fitted_market,
            base_date,
        )
        .expect_err("an adjacent strike is a different fitted tranche");
        assert!(mismatch.to_string().contains("bound to a different"));
        assert!(
            finstack_quant_valuations_core::instruments::Instrument::value(
                &trade, &market, base_date
            )
            .is_err()
        );
        use finstack_quant_cashflows::CashflowScheduleSource;
        let published_flows = trade
            .raw_cashflow_schedule(&fitted_market, base_date)
            .expect("fitted cashflows");
        let explicit = pricer(32.);
        let explicit_trade = quoted_tranche(&quote, base_date);
        let explicit_flows = explicit
            .build_projected_schedule(&explicit_trade, &market, base_date)
            .expect("explicit cashflows");
        // Independent SciPy tensor quadrature (96/160/224 normal GH nodes
        // crossed with generalized Laguerre alpha 15). ACT/365 hazard,
        // 93 ACT/360 opening balances. USD 4e-6 is the same absolute
        // solved-trade budget used above, applied separately to every leg.
        let expected: Vec<(Date, f64)> = serde_json::from_str(include_str!(
            "../../tests/fixtures/student_t_daily_settlements.json"
        ))
        .expect("dated Student-t references");
        for schedule in [&published_flows, &explicit_flows] {
            let rows = schedule.get_flows();
            assert_eq!(rows.len(), expected.len());
            for (flow, (date, amount)) in rows.iter().zip(&expected) {
                assert_eq!(flow.get_date(), *date);
                assert_eq!(flow.get_amount().currency(), Currency::USD);
                assert!(
                    (flow.get_amount().amount() - amount).abs() < 4e-6,
                    "{flow:?}"
                );
            }
        }
        let fitted_pricer =
            CdsTranchePricer::for_tranche(&trade, &fitted_market).expect("fitted pricer");
        let fitted_delta = fitted_pricer
            .calculate_correlation_delta(&trade, &fitted_market, base_date)
            .expect("fitted risk");
        let explicit_delta = explicit
            .calculate_correlation_delta(&explicit_trade, &market, base_date)
            .expect("explicit risk");
        // Same quadrature at 29% and 31% gives ex-upfront PVs
        // USD 12746.186032579068 and 12591.646402849843.
        for delta in [fitted_delta, explicit_delta] {
            assert!((delta - (-77.269_814_864_612_27)).abs() < 4e-6, "{delta}");
        }
        assert!(
            CdsTranchePricer::gaussian()
                .price_tranche(&trade, &fitted_market, base_date)
                .is_err()
        );
        let gaussian = CdsTranchePricer::gaussian()
            .price_tranche(&explicit_trade, &market, base_date)
            .expect("Gaussian comparison");
        // Gaussian law at 30% correlation, same cash and accrual terms.
        // Independent 160-node normal GH without the chi-square mixture
        // gives USD 12791.434095436727 before the dated upfront.
        assert!((gaussian.amount() - 122.386_124_241_713_33).abs() < 1e-7);
        trade.index_version += 1;
        assert!(
            finstack_quant_valuations_core::instruments::Instrument::value(
                &trade,
                &fitted_market,
                base_date
            )
            .is_err()
        );
    }

    #[test]
    fn student_t_solve_from_different_guess_checks_the_returned_fit() {
        let base_date = Date::from_calendar_date(2025, Month::March, 21).expect("base date");
        let market = fixture_market(base_date, 0.03);
        let quote = fixture_quote(THREE_PERCENT_UPFRONT);
        let mut params = params();
        params.initial_df = 16.0;
        let (fit, report) = StudentTTarget::solve(
            &params,
            &[MarketQuote::CdsTranche(quote.clone())],
            &market,
            &CalibrationConfig::default(),
        )
        .expect("bounded solver should find the market fit");
        let df = fit.degrees_of_freedom;
        assert!((params.df_bounds.0..=params.df_bounds.1).contains(&df));
        assert!(
            (df - params.initial_df).abs() > 0.1,
            "the root search must run"
        );
        let trade = quoted_tranche(&quote, base_date);
        let residual = pricer(df)
            .price_tranche(&trade, &market, base_date)
            .expect("returned-parameter repricing")
            .amount();
        assert!(report.success);
        assert!((df - 32.).abs() < 1e-6);
        assert!(residual.abs() < 4e-8);
        assert!(report.max_residual < 1e-12);
    }

    #[test]
    fn student_t_loose_solver_tolerance_does_not_relax_fit_acceptance() {
        let base_date = Date::from_calendar_date(2025, Month::March, 21).expect("base date");
        let market = fixture_market(base_date, 0.03);
        let config = CalibrationConfig {
            solver: crate::SolverConfig::default().with_tolerance(1.0),
            ..CalibrationConfig::default()
        };
        StudentTTarget::solve(
            &params(),
            &[MarketQuote::CdsTranche(fixture_quote(0.25))],
            &market,
            &config,
        )
        .expect_err("solver precision cannot turn an unreachable quote into a successful fit");
    }
}
