use crate::CalibrationReport;
use crate::config::CalibrationConfig;
use crate::solver::global;
use crate::solver::multi_start::MultiStartConfig;
use crate::solver::traits::GlobalSolveTarget;
use finstack_quant_models::rates::hull_white::{HullWhiteCalibrationParams, HullWhiteParams};
use std::collections::BTreeMap;

use super::swaption::hw1f_swaption_price_prepared;
use super::*;
use crate::solver::traits::TimeGridAndGuesses;

// HW1F mean-reversion bounds.
pub(super) const KAPPA_MIN: f64 = 0.001;
pub(super) const KAPPA_MAX: f64 = 1.0;

// Short-rate volatility bounds for the log-space LM solve.
pub(super) const SIGMA_MIN: f64 = 1e-5;
pub(super) const SIGMA_MAX: f64 = 2.0;

// Relative margin for detecting parameters pinned near a box bound.
pub(super) const AT_BOUND_REL_TOL: f64 = 1e-6;

/// Reject calibrated HW1F parameters pinned near their box bounds.
pub(super) fn reject_at_bound_params(
    kappa: f64,
    sigma: f64,
    context: &str,
) -> finstack_quant_core::Result<()> {
    let near_bound = |v: f64, lo: f64, hi: f64| -> Option<&'static str> {
        if v <= lo * (1.0 + AT_BOUND_REL_TOL) {
            Some("lower")
        } else if v >= hi * (1.0 - AT_BOUND_REL_TOL) {
            Some("upper")
        } else {
            None
        }
    };
    if let Some(side) = near_bound(kappa, KAPPA_MIN, KAPPA_MAX) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context}: calibrated κ = {kappa:.6} is pinned at the {side} bound of \
             [{KAPPA_MIN}, {KAPPA_MAX}]. The optimizer wanted to leave the feasible \
             region — the mean-reversion speed is not identified by this quote set. \
             Review the swaption grid (expiry/tenor spread) or supply a bounded \
             `initial_guess`."
        )));
    }
    if let Some(side) = near_bound(sigma, SIGMA_MIN, SIGMA_MAX) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{context}: calibrated σ = {sigma:.6} is pinned at the {side} bound of \
             [{SIGMA_MIN}, {SIGMA_MAX}]. The optimizer wanted to leave the feasible \
             region — review the quoted vols (a zero/extreme vol input is the usual \
             cause) or supply a bounded `initial_guess`."
        )));
    }
    Ok(())
}

/// Vega floor: 1 bp of annuity-year. Protects against division by a
/// near-zero vega at extreme expiries or zero quoted vol.
///
/// The vega used here is evaluated once at the *market* quote and used to
/// scale `(price_model − price_mkt)` into an approximate vol-error
/// residual. That linearisation is a first-order Taylor approximation
/// valid only near the solution; see the residual computation in
/// `HullWhiteSwaptionTarget::calculate_residuals` for the full
/// approximation-regime discussion (W-38).
pub(super) const SWAPTION_VEGA_FLOOR: f64 = 1e-8;

/// Validate a quote-level vega against [`SWAPTION_VEGA_FLOOR`] and reject
/// degenerate quotes.
///
/// Why this exists: when `actual_vega` is below the floor (deep OTM short
/// expiry, stale quote, near-zero quoted vol), the LM residual scaling
/// `(price_error) / vega` explodes — with `floor = 1e-8` the scaling factor
/// is `1e8` — so the quote dominates the Gauss-Newton step while LM reports
/// a clean termination. Silently substituting the floor produced a
/// distorted fit with no error surfaced, so a below-floor vega is now a
/// hard validation error: the caller must drop or repair the offending
/// quote before calibrating.
///
/// Returns the validated vega unchanged, or an error naming the quote when
/// the vega is non-finite or below `floor`.
pub(super) fn require_quote_vega(
    actual_vega: f64,
    floor: f64,
    quote_label: &str,
) -> finstack_quant_core::Result<f64> {
    if !actual_vega.is_finite() || actual_vega < floor {
        return Err(finstack_quant_core::Error::Validation(format!(
            "HW1F calibration: quote {quote_label} has vega {actual_vega:.3e} below the \
             {floor:.3e} floor; its 1/vega residual scaling would dominate the LM \
             objective. Drop the quote (deep OTM short expiry, stale, or near-zero \
             vol) or repair its inputs before calibrating."
        )));
    }
    Ok(actual_vega)
}

/// Number of deterministic multi-start restarts used for HW1F calibration.
pub(super) const HW_NUM_RESTARTS: usize = 5;
/// Halton perturbation scale (50%) applied to each parameter on restart.
pub(super) const HW_PERTURB_SCALE: f64 = 0.5;

/// Run the shared 2-parameter (κ, σ) multi-start Levenberg-Marquardt solve.
pub(super) fn solve_hw1f_two_param<T>(
    target: &T,
    quotes: &[T::Quote],
    fit_tolerance: f64,
) -> finstack_quant_core::Result<(T::Curve, CalibrationReport)>
where
    T: GlobalSolveTarget + Sync,
    T::Quote: Sync,
{
    let mut config = CalibrationConfig {
        compute_diagnostics: true,
        ..CalibrationConfig::default()
    };
    config.solver = config.solver.with_tolerance(1e-12).with_max_iterations(300);

    let multi_start = MultiStartConfig {
        num_restarts: HW_NUM_RESTARTS,
        perturbation_scale: HW_PERTURB_SCALE,
    };

    let (curve, report) = global::optimize_with_multi_start(
        target,
        quotes,
        &config,
        fit_tolerance,
        Some(&multi_start),
        false,
    )?;
    if report
        .diagnostics
        .as_ref()
        .and_then(|d| d.condition_number)
        .is_none()
    {
        return Err(finstack_quant_core::Error::Validation(
            "Hull-White calibration cannot identify both mean reversion and volatility: the quote sensitivity matrix lacks two independent finite directions".into(),
        ));
    }
    Ok((curve, report))
}

/// Format the display label for a cap/floor quote (`"{maturity}Y_{cap|floor}_{strike:.6}"`).
pub(super) fn cap_floor_quote_label(quote: &CapFloorQuote) -> String {
    format!(
        "{}Y_{}_{:.6}",
        quote.maturity,
        if quote.is_cap { "cap" } else { "floor" },
        quote.strike
    )
}

/// Format the indexed residual key for a cap/floor quote (`"{idx}:{label}"`).
pub(super) fn cap_floor_quote_key(idx: usize, quote: &CapFloorQuote) -> String {
    format!("{idx}:{}", cap_floor_quote_label(quote))
}

/// Validate a required quote-space acceptance tolerance.
pub(super) fn validate_fit_tolerance(tolerance: f64) -> finstack_quant_core::Result<()> {
    if !tolerance.is_finite() || tolerance <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "Hull-White fit_tolerance must be finite and positive in quoted volatility units"
                .into(),
        ));
    }
    Ok(())
}

/// Replace optimizer residual diagnostics with final implied quote errors.
pub(super) fn quote_fit_report(
    report: CalibrationReport,
    residuals: BTreeMap<String, f64>,
    tolerance: f64,
) -> CalibrationReport {
    let mut fit = CalibrationReport::for_type_with_tolerance(
        "hull_white_1f",
        residuals,
        report.iterations,
        tolerance,
    );
    fit.metadata.extend(report.metadata);
    if let Some(condition) = report.diagnostics.as_ref().and_then(|d| d.condition_number) {
        fit.metadata.insert(
            "optimizer_normal_matrix_condition".into(),
            condition.to_string(),
        );
    }
    fit.metadata
        .insert("optimizer_termination".into(), report.convergence_reason);
    fit.solver_method = report.solver_method;
    fit = fit.with_residual_units(crate::report::ResidualUnits::QuotedVolatility);
    fit.metadata.insert(
        "optimizer_objective".into(),
        report.objective_value.to_string(),
    );
    fit.solver_config = report.solver_config;
    fit.results_meta = report.results_meta;
    fit.model_version = report.model_version;
    fit.explanation = report.explanation;
    fit = fit.with_validation_result(report.validation_passed, report.validation_error);
    if let Some(count) = fit.metadata.get("final_params_clamped")
        && count != "0"
    {
        fit = fit.with_has_penalty_residuals(true);
    }
    fit
}

/// Payoff representation for one pre-computed swaption quote.
pub(super) enum SwaptionPayoff {
    /// Contractual fixed and floating coupon schedules.
    Contractual(SwaptionSchedule),
    /// Synthetic equal-period fixed cashflows starting at `swap_start_time`.
    Synthetic {
        swap_start_time: f64,
        cashflows: Vec<(f64, f64)>,
    },
}

/// Pre-computed market data for one swaption quote, captured once before
/// LM iteration. Contractual cashflows are prepared once and shared by all
/// independent optimizer restarts.
pub(super) struct PreparedSwaption {
    pub(super) market_price: f64,
    pub(super) annuity: f64,
    pub(super) fwd_swap_rate: f64,
    pub(super) vega: f64,
    pub(super) payoff: SwaptionPayoff,
}

impl PreparedSwaption {
    pub(super) fn model_price(
        &self,
        params: HullWhiteCalibrationParams,
        df: &(dyn Fn(f64) -> f64 + Sync),
        expiry: f64,
    ) -> finstack_quant_core::Result<f64> {
        match &self.payoff {
            SwaptionPayoff::Contractual(schedule) => {
                super::contractual_swaption::price(params, df, expiry, self.fwd_swap_rate, schedule)
            }
            SwaptionPayoff::Synthetic {
                swap_start_time,
                cashflows,
            } => hw1f_swaption_price_prepared(
                params.kappa,
                params.sigma,
                df,
                expiry,
                *swap_start_time,
                cashflows,
            ),
        }
    }
}

/// Shared 2-parameter `(ln κ, ln σ)` grid, parameter decoding, and box bounds
/// used by both swaption and cap/floor HW1F Levenberg-Marquardt targets.
fn hw1f_two_param_grid_and_guesses<Q: Clone>(
    initial_x0: [f64; 2],
    quotes: &[Q],
) -> finstack_quant_core::Result<TimeGridAndGuesses<Q>> {
    // HW1F has 2 scalar parameters (lnκ, lnσ); we use a dummy 2-point
    // time grid to satisfy the framework's knot-oriented API. Values
    // must be strictly positive to clear `validate_global_inputs`,
    // so we use `[1.0, 2.0]`.
    Ok(TimeGridAndGuesses {
        times: vec![1.0, 2.0],
        initials: initial_x0.to_vec(),
        quotes: quotes.to_vec(),
    })
}

fn hw1f_params_from_log(params: &[f64]) -> finstack_quant_core::Result<HullWhiteCalibrationParams> {
    Ok(HullWhiteCalibrationParams {
        kappa: params[0].exp(),
        sigma: params[1].exp(),
    })
}

fn hw1f_log_lower_bounds() -> Option<Vec<f64>> {
    Some(vec![KAPPA_MIN.ln(), SIGMA_MIN.ln()])
}

fn hw1f_log_upper_bounds() -> Option<Vec<f64>> {
    Some(vec![KAPPA_MAX.ln(), SIGMA_MAX.ln()])
}

/// `GlobalSolveTarget` impl carrying everything HW1F swaption calibration
/// needs to evaluate residuals. Cashflow and schedule construction stays
/// outside the hot loop; parameter-dependent coefficients remain local to
/// each evaluation so parallel restarts do not share mutable scratch space.
pub(super) struct HullWhiteSwaptionTarget<'a> {
    pub(super) df: &'a (dyn Fn(f64) -> f64 + Sync),
    pub(super) initial_x0: [f64; 2],
    pub(super) prepared: Vec<PreparedSwaption>,
}

impl<'a> GlobalSolveTarget for HullWhiteSwaptionTarget<'a> {
    type Quote = SwaptionQuote;
    type Curve = HullWhiteCalibrationParams;

    fn build_time_grid_and_guesses(
        &self,
        quotes: &[Self::Quote],
    ) -> finstack_quant_core::Result<TimeGridAndGuesses<Self::Quote>> {
        hw1f_two_param_grid_and_guesses(self.initial_x0, quotes)
    }

    fn build_curve_from_params(
        &self,
        _times: &[f64],
        params: &[f64],
    ) -> finstack_quant_core::Result<Self::Curve> {
        hw1f_params_from_log(params)
    }

    fn residual_units(&self) -> crate::report::ResidualUnits {
        crate::report::ResidualUnits::QuotedVolatility
    }

    fn calculate_residuals(
        &self,
        curve: &Self::Curve,
        quotes: &[Self::Quote],
        residuals: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        for (idx, q) in quotes.iter().enumerate() {
            let pre = &self.prepared[idx];
            let model_price = pre
                .model_price(*curve, self.df, q.expiry)
                .map_err(
                    |cause| finstack_quant_core::Error::MetricCalculationFailed {
                        metric_id: format!("hull_white_swaption::{}Yx{}Y", q.expiry, q.tenor),
                        cause: Box::new(cause),
                    },
                )?;
            if !model_price.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Hull-White swaption model produced a non-finite price \
                     ({model_price:?}) for quote {}Yx{}Y (κ={:.6e}, σ={:.6e}); \
                     residual is infeasible",
                    q.expiry, q.tenor, curve.kappa, curve.sigma
                )));
            }
            // Vega-weighted price residual: `(price_model − price_mkt)/vega`
            // is, by a first-order Taylor expansion of price in vol, the
            // approximation `σ_model − σ_market`, so all quotes enter the
            // objective on a common implied-vol scale (Gilli–Maringer–
            // Schumann §13.4).
            residuals[idx] = (model_price - pre.market_price) / pre.vega;
        }
        Ok(())
    }

    fn residual_key(&self, quote: &Self::Quote, idx: usize) -> String {
        format!("{idx}:{}Yx{}Y", quote.expiry, quote.tenor)
    }

    fn lower_bounds(&self) -> Option<Vec<f64>> {
        hw1f_log_lower_bounds()
    }

    fn upper_bounds(&self) -> Option<Vec<f64>> {
        hw1f_log_upper_bounds()
    }
}

/// Pre-computed market data for one cap/floor quote.
pub(super) struct PreparedCapFloor {
    pub(super) market_price: f64,
    pub(super) vega: f64,
    pub(super) schedule: CapFloorSchedule,
}

/// `GlobalSolveTarget` impl for HW1F cap/floor calibration. Used only on
/// the two-parameter path (κ, σ). The fixed-κ path stays on the existing
/// 1D Brent solver because a single scalar root-find does not benefit
/// from the LM machinery.
pub(super) struct HullWhiteCapFloorTarget<'a> {
    pub(super) discount_df: &'a (dyn Fn(f64) -> f64 + Sync),
    pub(super) forward_df: &'a (dyn Fn(f64) -> f64 + Sync),
    pub(super) initial_x0: [f64; 2],
    pub(super) prepared: Vec<PreparedCapFloor>,
}

impl<'a> GlobalSolveTarget for HullWhiteCapFloorTarget<'a> {
    type Quote = CapFloorQuote;
    type Curve = HullWhiteCalibrationParams;

    fn build_time_grid_and_guesses(
        &self,
        quotes: &[Self::Quote],
    ) -> finstack_quant_core::Result<TimeGridAndGuesses<Self::Quote>> {
        hw1f_two_param_grid_and_guesses(self.initial_x0, quotes)
    }

    fn build_curve_from_params(
        &self,
        _times: &[f64],
        params: &[f64],
    ) -> finstack_quant_core::Result<Self::Curve> {
        hw1f_params_from_log(params)
    }

    fn residual_units(&self) -> crate::report::ResidualUnits {
        crate::report::ResidualUnits::QuotedVolatility
    }

    fn calculate_residuals(
        &self,
        curve: &Self::Curve,
        quotes: &[Self::Quote],
        residuals: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        let model = HullWhiteParams::constant(curve.kappa, curve.sigma)?;
        for (idx, quote) in quotes.iter().enumerate() {
            let pre = &self.prepared[idx];
            let model_price = super::pricing::scheduled_cap_floor_price(
                &model,
                self.discount_df,
                self.forward_df,
                &pre.schedule,
                quote.strike,
                quote.is_cap,
            )?;
            if !model_price.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Hull-White {} model produced a non-finite price \
                     ({model_price:?}) for quote {}Y strike {:.6} \
                     (κ={:.6e}, σ={:.6e}); residual is infeasible",
                    if quote.is_cap { "cap" } else { "floor" },
                    quote.maturity,
                    quote.strike,
                    curve.kappa,
                    curve.sigma
                )));
            }
            residuals[idx] = (model_price - pre.market_price) / pre.vega;
        }
        Ok(())
    }

    fn residual_key(&self, quote: &Self::Quote, idx: usize) -> String {
        cap_floor_quote_key(idx, quote)
    }

    fn lower_bounds(&self) -> Option<Vec<f64>> {
        hw1f_log_lower_bounds()
    }

    fn upper_bounds(&self) -> Option<Vec<f64>> {
        hw1f_log_upper_bounds()
    }
}
