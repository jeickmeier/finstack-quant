//! Calibration target construction and shared input validation.
//!
use crate::CalibrationReport;
use crate::api::schema::DiscountCurveParams;
use crate::build::prepared::PreparedQuote;
use crate::config::{CalibrationConfig, CalibrationMethod};
use crate::constants::*;
use crate::quotes::ExtractQuotes;
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::solver::bootstrap;
use crate::solver::global;
use crate::solver::traits::TimeGridAndGuesses;
use crate::solver::traits::{BootstrapTarget, GlobalSolveTarget};
use crate::targets::rate_recipe::rate_calibration_recipe;
use crate::targets::setup::{
    ContextScratch, discount_and_forward_curve_ids, prepare_rate_calibration_quotes,
    pv01_residual_weight, sorted_knot_grid, validate_global_knot_grid,
};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, DiscountCurveBuilder};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::CurveId;

/// Parameters for constructing a [`DiscountCurveTarget`].
///
/// This struct consolidates all inputs required to execute a discount curve
/// calibration, including base dates, currency, and multi-curve convention IDs.
#[derive(Clone)]
pub(crate) struct DiscountCurveTargetParams {
    /// Base date for the curve (usually the calibration valuation date).
    pub(crate) base_date: Date,
    /// Currency of the curve and its associated instruments.
    pub(crate) currency: Currency,
    /// Identifier for the curve being built.
    pub(crate) curve_id: CurveId,
    /// Interpolation style for solving.
    pub(crate) solve_interp: InterpStyle,
    /// Extrapolation policy.
    pub(crate) extrapolation: ExtrapolationPolicy,
    /// Calibration configuration.
    pub(crate) config: CalibrationConfig,
    /// Day count convention for mapping dates to year fractions on the curve.
    pub(crate) curve_day_count: DayCount,
    /// Residual normalization notional (used to scale PV residuals to per-unit notional).
    ///
    /// Calibration tolerances are interpreted in **per-notional** residual units, so
    /// a realistic notional can be used for instrument construction without making
    /// solver tolerances unrealistically tight in absolute currency terms.
    pub(crate) residual_notional: f64,
}

/// Target for discount curve calibration (Bootstrap and Global).
///
/// This struct implements the calibration logic for IR discount curves,
/// supporting both sequential bootstrapping and simultaneous global optimization.
/// It acts as a bridge between the numerical solvers and the financial instrument
/// pricing logic.
pub(crate) struct DiscountCurveTarget {
    /// Construction parameters (dates, ids, conventions, config).
    pub(crate) params: DiscountCurveTargetParams,
    /// Reusable scratch context: holds the base market data plus a slot for the
    /// in-progress curve so each residual evaluation does not have to clone the
    /// full `MarketContext`.
    scratch: ContextScratch,
    /// Optional seed curve used to initialize global solves.
    initial_curve: Option<DiscountCurve>,
}

impl DiscountCurveTarget {
    /// Create a new [`DiscountCurveTarget`] from parameters.
    pub(crate) fn new(params: DiscountCurveTargetParams, base_context: MarketContext) -> Self {
        let scratch = ContextScratch::new(base_context);
        Self {
            params,
            scratch,
            initial_curve: None,
        }
    }

    /// Compute DF bounds for time t based on rate bounds.
    fn df_bounds_for_time(&self, time: f64) -> (f64, f64) {
        let bounds = self
            .params
            .config
            .effective_rate_bounds(self.params.currency);
        let df_lo = (-bounds.max_rate * time).exp();
        let df_hi = (-bounds.min_rate * time).exp();
        (df_lo, df_hi)
    }

    /// Helper to convert zero rate to DF.
    fn zero_rate_to_df(z: f64, t: f64) -> f64 {
        (-z * t).exp()
    }

    /// Generate maturity-aware scan grid.
    fn maturity_aware_scan_grid(
        df_lo: f64,
        df_hi: f64,
        initial_df: f64,
        num_points: usize,
    ) -> Vec<f64> {
        let mut grid = Vec::with_capacity(num_points + 20);

        Self::add_boundary_points(&mut grid, df_lo, df_hi);

        let center = initial_df.clamp(df_lo, df_hi);
        let use_log_spacing = df_lo > DF_MIN_HARD && df_hi / df_lo > 10.0;
        Self::add_coarse_grid_points(&mut grid, df_lo, df_hi, num_points, use_log_spacing);

        Self::add_fine_grid_around_center(&mut grid, center, df_lo, df_hi);

        // Sort and deduplicate
        grid.sort_by(|a, b| b.total_cmp(a));
        grid.dedup_by(|a, b| (*a - *b).abs() < (df_hi - df_lo) * TOLERANCE_GRID_DEDUP);
        grid
    }

    /// Add boundary points to the grid if valid.
    fn add_boundary_points(grid: &mut Vec<f64>, df_lo: f64, df_hi: f64) {
        if Self::is_valid_df(df_lo) {
            grid.push(df_lo);
        }
        if Self::is_valid_df(df_hi) && (df_hi - df_lo).abs() > TOLERANCE_DUP_KNOTS {
            grid.push(df_hi);
        }
    }

    /// Add coarse grid points between bounds using linear or log spacing.
    fn add_coarse_grid_points(
        grid: &mut Vec<f64>,
        df_lo: f64,
        df_hi: f64,
        num_points: usize,
        use_log_spacing: bool,
    ) {
        let coarse_points = num_points.saturating_sub(10).max(8);

        for i in 1..coarse_points {
            let t = i as f64 / coarse_points as f64;
            let df = if use_log_spacing {
                Self::interpolate_log(df_lo, df_hi, t)
            } else {
                Self::interpolate_linear(df_lo, df_hi, t)
            };

            if Self::is_valid_df_in_range(df, df_lo, df_hi) {
                grid.push(df);
            }
        }
    }

    /// Add fine grid points around the center for better precision.
    fn add_fine_grid_around_center(grid: &mut Vec<f64>, center: f64, df_lo: f64, df_hi: f64) {
        if !Self::is_valid_df(center) {
            return;
        }

        grid.push(center);

        let log_center = center.ln();
        let log_lo = df_lo.max(DF_MIN_HARD).ln();
        let log_hi = df_hi.max(DF_MIN_HARD).ln();

        const LOG_STEPS: [f64; 8] = [1e-4, 2e-4, 5e-4, 1e-3, 2e-3, 5e-3, 1e-2, 2e-2];

        for step in LOG_STEPS {
            Self::try_add_log_offset(grid, log_center, -step, log_lo, log_hi, df_lo, df_hi);
            Self::try_add_log_offset(grid, log_center, step, log_lo, log_hi, df_lo, df_hi);
        }
    }

    /// Try to add a point at log_center + offset if it's valid.
    fn try_add_log_offset(
        grid: &mut Vec<f64>,
        log_center: f64,
        offset: f64,
        log_lo: f64,
        log_hi: f64,
        df_lo: f64,
        df_hi: f64,
    ) {
        let candidate = log_center + offset;
        if candidate < log_lo || candidate > log_hi {
            return;
        }
        let df = candidate.exp();
        if Self::is_valid_df_in_range(df, df_lo, df_hi) {
            grid.push(df);
        }
    }

    /// Check if a discount factor is valid (finite and positive).
    #[inline]
    fn is_valid_df(df: f64) -> bool {
        df.is_finite() && df > 0.0
    }

    /// Check if a discount factor is valid and within the given range (exclusive bounds).
    #[inline]
    fn is_valid_df_in_range(df: f64, lo: f64, hi: f64) -> bool {
        df.is_finite() && df > 0.0 && df > lo && df < hi
    }

    /// Interpolate linearly between two values.
    #[inline]
    fn interpolate_linear(lo: f64, hi: f64, t: f64) -> f64 {
        lo + t * (hi - lo)
    }

    /// Interpolate logarithmically between two values.
    #[inline]
    fn interpolate_log(lo: f64, hi: f64, t: f64) -> f64 {
        let log_lo = lo.ln();
        let log_hi = hi.ln();
        (log_lo + t * (log_hi - log_lo)).exp()
    }

    /// Curve builder shared by the solver and final builds.
    ///
    /// Stamps the calibration OIS cut-off convention so bootstrap-internal swap
    /// repricing and downstream single-curve OIS pricing take the same
    /// compounded fast-path branch.
    fn curve_builder(&self, id: &CurveId, knots: &[(f64, f64)]) -> DiscountCurveBuilder {
        DiscountCurve::builder(id.clone())
            .base_date(self.params.base_date)
            .day_count(self.params.curve_day_count)
            .knots(knots.iter().copied())
            .interp(self.params.solve_interp)
            .extrapolation(self.params.extrapolation)
    }

    fn knots_from_params(&self, times: &[f64], params: &[f64]) -> Result<Vec<(f64, f64)>> {
        validate_global_knot_grid(times, params, "")?;

        let mut knots = Vec::with_capacity(times.len() + 2);
        knots.push((0.0, 1.0));

        let bounds = self
            .params
            .config
            .effective_rate_bounds(self.params.currency);

        for (&t, &z) in times.iter().zip(params.iter()) {
            let clamped_z = z.clamp(bounds.min_rate, bounds.max_rate);
            let mut df = Self::zero_rate_to_df(clamped_z, t);
            df = df.clamp(
                self.params.config.discount_curve.df_hard_min,
                self.params.config.discount_curve.df_hard_max,
            );
            knots.push((t, df));
        }

        Ok(knots)
    }

    /// Execute the full calibration for a discount curve step.
    pub(crate) fn solve(
        params: &DiscountCurveParams,
        quotes: &[MarketQuote],
        context: &MarketContext,
        global_config: &CalibrationConfig,
    ) -> Result<(DiscountCurve, CalibrationReport)> {
        // Retain the caller's numerical and acceptance policy.
        let config = global_config.clone();

        // Build rate_calibration sidecar before consuming rates_quotes so that the
        // produced curve carries the original benchmark quotes.  Downstream metrics
        // that re-bump and re-bootstrap (e.g. CDS option IR DV01) require this.
        let raw_rates_quotes: Vec<crate::quotes::RateQuote> = quotes.extract_quotes();
        if raw_rates_quotes.is_empty() {
            return Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::TooFewPoints,
            ));
        }
        // Curve time axis day count:
        //
        // In the prior calibration engine (master-era `calibration/adapters/discount.rs`),
        // the curve day count was a *required* input and (for Bloomberg-style OIS)
        // is typically **Act/365F**, even though many of the underlying instruments
        // (OIS, deposits) accrue on Act/360.
        //
        // Defaulting to the quote accrual day-count (often Act/360) materially shifts
        // the curve's time mapping and can produce large zero-rate/DF differences when
        // compared to vendor curves that report Act/365F continuous zeros.
        let curve_day_count = params
            .conventions
            .curve_day_count
            .unwrap_or(finstack_quant_core::dates::DayCount::Act365F);

        if raw_rates_quotes.len() != quotes.len() {
            return Err(finstack_quant_core::Error::Validation(
                "Discount curve calibration requires rate quotes".into(),
            ));
        }
        let discount_id = &params.curve_id;
        let forward_id = params.pricing_forward_id.as_ref().unwrap_or(discount_id);
        if let Some(external) = &params.pricing_forward_id {
            if external == discount_id {
                return Err(finstack_quant_core::Error::Validation(
                    "An independent pricing_forward_id must differ from the fitted discount curve"
                        .into(),
                ));
            }
            context.get_forward(external)?;
        }
        let registry =
            finstack_quant_valuations_core::market::conventions::ConventionRegistry::try_global()?;
        if let Some(link) = &params.overnight_projection {
            if params.pricing_forward_id.is_some() {
                return Err(finstack_quant_core::Error::Validation(
                    "Select either a shared overnight projection or an independent pricing_forward_id".into(),
                ));
            }
            let index = registry.require_rate_index(&link.index_id)?;
            if index.currency != params.currency
                || !matches!(index.kind,
                finstack_quant_valuations_core::market::conventions::RateIndexKind::OvernightRfr)
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Linked projection {} must be an overnight index in {}",
                    link.index_id, params.currency
                )));
            }
        }
        for quote in &raw_rates_quotes {
            super::setup::validate_rate_currency(quote, params.currency)?;
            let live_index = match quote {
                RateQuote::Deposit { .. } => continue,
                RateQuote::Swap { index, .. } | RateQuote::Fra { index, .. } => index,
                RateQuote::Futures { contract, .. } => {
                    &registry.require_ir_future(contract)?.index_id
                }
            };
            if params.overnight_projection.is_none() && params.pricing_forward_id.is_none() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Quote {} requires an explicit linked overnight benchmark or an independent projection",
                    quote.id()
                )));
            }
            if let Some(external) = &params.pricing_forward_id {
                context.validate_projection_index(external, live_index)?;
            }
            if let Some(link) = &params.overnight_projection
                && (live_index != &link.index_id || matches!(quote, RateQuote::Fra { .. }))
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Quote {} does not use linked overnight benchmark {}",
                    quote.id(),
                    link.index_id
                )));
            }
            if matches!(quote, RateQuote::Futures { .. } | RateQuote::Fra { .. })
                && (forward_id != discount_id || params.overnight_projection.is_none())
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Quote {} cannot identify a discount knot without live linked overnight projection",
                    quote.id()
                )));
            }
        }
        // Notional 1_000_000 keeps coupon-money construction off floating-point
        // rounding edges. The OIS-compounding override is threaded through so
        // bootstrap-internal swaps for OvernightRfr indices use the step-level
        // selection instead of the registry default.
        let residual_notional: f64 = 1_000_000.0;
        let prepared = prepare_rate_calibration_quotes(
            quotes,
            params.base_date,
            discount_and_forward_curve_ids(discount_id.as_ref(), forward_id.as_ref()),
            Some(curve_day_count),
            residual_notional,
            params.conventions.ois_compounding,
        )?;
        let prepared_quotes = prepared.quotes;
        if params.pricing_forward_id.is_some() {
            for quote in &prepared_quotes {
                quote.require_discount_cash_dates()?;
            }
        }

        let mut target = DiscountCurveTarget::new(
            DiscountCurveTargetParams {
                base_date: params.base_date,
                currency: params.currency,
                curve_id: params.curve_id.clone(),
                solve_interp: params.interpolation,
                extrapolation: params.extrapolation,
                config: config.clone(),
                curve_day_count,
                residual_notional,
            },
            context.clone(),
        );

        // Target-specific validation tolerance for discount curves.
        let success_tolerance = config.discount_curve.validation_tolerance;

        // Optional bootstrap seeding for the global solve to improve convergence and accuracy.
        let mut seed_report: Option<CalibrationReport> = None;
        let mut seed_error: Option<String> = None;
        if matches!(params.method, CalibrationMethod::GlobalSolve { .. })
            && config.discount_curve.bootstrap_seed_global_solve
        {
            let seed_quotes = Clone::clone(&prepared_quotes);

            match bootstrap::bootstrap(
                &target,
                &seed_quotes,
                vec![(0.0, 1.0)],
                &config,
                success_tolerance,
            ) {
                Ok((curve_seed, report)) => {
                    target.initial_curve = Some(curve_seed);
                    seed_report = Some(report);
                }
                Err(e) => {
                    seed_error = Some(format!("{e}"));
                }
            }
        }

        let (mut curve, mut report) = match params.method {
            CalibrationMethod::Bootstrap => {
                let (seed_curve, seed_report) = bootstrap::bootstrap(
                    &target,
                    &prepared_quotes,
                    vec![(0.0, 1.0)],
                    &config,
                    success_tolerance,
                )?;
                if matches!(
                    params.interpolation,
                    InterpStyle::Linear | InterpStyle::LogLinear
                ) {
                    (seed_curve, seed_report)
                } else {
                    // Non-local interpolation lets later knots move earlier
                    // quote residuals, so a single causal bootstrap sweep is
                    // only a seed. Polish all knots simultaneously to preserve
                    // the caller's requested final interpolation while meeting
                    // the same fit tolerance.
                    target.initial_curve = Some(seed_curve);

                    global::optimize(&target, &prepared_quotes, &config, success_tolerance, true)?
                }
            }
            CalibrationMethod::GlobalSolve { .. } => global::optimize(
                &target,
                &prepared_quotes,
                &config,
                success_tolerance,
                matches!(
                    params.method,
                    CalibrationMethod::GlobalSolve {
                        use_analytical_jacobian: true
                    }
                ),
            )?,
        };

        // Prefer a high-quality bootstrap seed if it outperforms the global solve.
        if let (CalibrationMethod::GlobalSolve { .. }, Some(seed_rep)) =
            (&params.method, seed_report.as_ref())
            && seed_rep.success
            && seed_rep.max_residual <= config.discount_curve.validation_tolerance
            && seed_rep.max_residual <= report.max_residual
            && let Some(seed_curve) = &target.initial_curve
        {
            curve = seed_curve.clone();
            report = seed_rep.clone();
            report
                .metadata
                .insert("adopted_bootstrap_seed".to_string(), "true".to_string());
        }

        if params.pricing_forward_id.is_some() && report.success {
            // Held projection can leave whole discount directions unobservable even
            // when every par swap has several cash dates and its quote residual vanishes.
            let times = &curve.knots()[1..];
            let zeros = times
                .iter()
                .zip(&curve.dfs()[1..])
                .map(|(t, df)| -df.ln() / t)
                .collect::<Vec<_>>();
            let mut derivatives = vec![vec![0.0; times.len()]; prepared_quotes.len()];
            target.jacobian(&zeros, times, &prepared_quotes, &mut derivatives)?;
            // A PV per unit notional has unit cash scale. A central difference
            // below roundoff/h is indistinguishable from cancellation on that scale.
            let derivative_floor = f64::EPSILON / config.discount_curve.jacobian_step_size;
            for derivative in derivatives.iter_mut().flatten() {
                if derivative.abs() <= derivative_floor {
                    *derivative = 0.0;
                }
            }
            let mut weights = vec![0.0; prepared_quotes.len()];
            target.residual_weights(&prepared_quotes, &mut weights)?;
            for weight in &mut weights {
                *weight = weight.sqrt();
            }
            if let Some(row) = derivatives
                .iter()
                .position(|row| row.iter().all(|value| *value == 0.0))
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Quote {} has zero sensitivity to the fitted discount curve {}",
                    prepared_quotes[row].quote.id(),
                    params.curve_id
                )));
            }
            if global::compute_dense_jacobian_conditioning(
                &derivatives,
                times.len(),
                &weights,
                None,
            )
            .condition_number
            .is_none()
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Discount quotes do not identify all fitted knots of {}",
                    params.curve_id
                )));
            }
        }
        let id = curve.id().to_string();
        let rate_calibration = rate_calibration_recipe(
            crate::api::schema::StepParams::Discount(params.clone()),
            curve_day_count,
            &prepared_quotes,
            global_config,
            &report,
        )?;
        let curve = curve
            .to_builder_with_id(id)
            .rate_calibration(rate_calibration)
            .build()?;

        // Track solver configuration used and any seed diagnostics for transparency.
        report.update_solver_config(config.solver);
        if let Some(seed) = seed_report {
            report.metadata.insert(
                "bootstrap_seed_max_residual".to_string(),
                format!("{:.2e}", seed.max_residual),
            );
            report.metadata.insert(
                "bootstrap_seed_iterations".to_string(),
                seed.iterations.to_string(),
            );
        }
        if let Some(err) = seed_error {
            report
                .metadata
                .insert("bootstrap_seed_error".to_string(), err);
        }

        // Stamp model version and calibration metadata for audit trail.
        report.model_version = Some(crate::versions::MULTI_CURVE_OIS_DISCOUNT.to_string());
        report
            .metadata
            .insert("calibration_type".to_string(), "discount_curve".to_string());
        report
            .metadata
            .insert("curve_id".to_string(), params.curve_id.to_string());
        report
            .metadata
            .insert("currency".to_string(), params.currency.to_string());

        Ok((curve, report))
    }
}

impl BootstrapTarget for DiscountCurveTarget {
    type Quote = PreparedQuote<RateQuote>;
    type Curve = DiscountCurve;

    fn quote_value(&self, quote: &Self::Quote) -> Option<f64> {
        Some(quote.quote.value())
    }

    fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
        quote.quote.id().as_str().to_string()
    }

    fn quote_time(&self, quote: &Self::Quote) -> Result<f64> {
        Ok(quote.pillar_time)
    }

    fn build_curve_for_solver(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
        if knots.len() < 2 {
            return Err(finstack_quant_core::Error::Calibration {
                message: "Failed to build temp curve: need at least two knots".into(),
                category: "bootstrapping".to_string(),
            });
        }
        if knots.windows(2).any(|w| w[1].0 <= w[0].0) {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Failed to build temp curve: non-increasing knot times: {:?}",
                    knots
                        .windows(2)
                        .find(|w| w[1].0 <= w[0].0)
                        .map(|w| (w[0].0, w[1].0))
                ),
                category: "bootstrapping".to_string(),
            });
        }

        self.curve_builder(&self.params.curve_id, knots)
            .build()
            .map_err(|e| finstack_quant_core::Error::Calibration {
                message: format!("Failed to build temp curve: {}", e),
                category: "bootstrapping".to_string(),
            })
    }

    fn build_curve_final(&self, knots: &[(f64, f64)]) -> Result<Self::Curve> {
        // MonotoneConvex handles non-monotone (negative-rate) discount factors
        // itself, so no interpolation-style guard is needed here.
        self.curve_builder(&self.params.curve_id, knots)
            .build()
            .map_err(|e| finstack_quant_core::Error::Calibration {
                message: e.to_string(),
                category: "curve_build".to_string(),
            })
    }

    fn residual_units(&self) -> crate::report::ResidualUnits {
        crate::report::ResidualUnits::PvPerUnitNotional
    }

    fn calculate_residual(&self, curve: &Self::Curve, quote: &Self::Quote) -> Result<f64> {
        self.scratch.with_curve(curve, |ctx| {
            let pv = quote.calibration_value_raw(ctx, self.params.base_date)?;
            if !self.params.residual_notional.is_finite() || self.params.residual_notional <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Invalid residual_notional {}: expected finite positive value",
                    self.params.residual_notional
                )));
            }
            Ok(pv / self.params.residual_notional)
        })
    }

    fn initial_guess(&self, quote: &Self::Quote, _previous_knots: &[(f64, f64)]) -> Result<f64> {
        let t = self.quote_time(quote)?;
        let (df_lo, df_hi) = self.df_bounds_for_time(t);
        Ok((1.0 / (1.0 + quote.quote.implied_rate() * t)).clamp(df_lo, df_hi))
    }

    fn scan_points(&self, quote: &Self::Quote, initial_guess: f64) -> Result<Vec<f64>> {
        let time = self.quote_time(quote)?;
        let (df_lo, df_hi) = self.df_bounds_for_time(time);
        let clamped_initial = initial_guess.clamp(df_lo, df_hi);

        let num_points = self.params.config.discount_curve.scan_grid_points;
        let min_points = self.params.config.discount_curve.min_scan_grid_points;
        let mut grid = Self::maturity_aware_scan_grid(df_lo, df_hi, clamped_initial, num_points);

        if grid.len() < min_points {
            let num_additional = min_points - grid.len().min(min_points);
            for i in 0..=num_additional {
                let t = i as f64 / num_additional as f64;
                let df = df_lo + t * (df_hi - df_lo);
                if df.is_finite() && df > 0.0 {
                    grid.push(df);
                }
            }
            grid.sort_by(|a, b| b.total_cmp(a));
            grid.dedup_by(|a, b| (*a - *b).abs() < (df_hi - df_lo) * TOLERANCE_GRID_DEDUP);
        }

        Ok(grid)
    }

    fn supports_nearest_first_bracketing(&self) -> bool {
        true
    }

    fn validate_knot(&self, time: f64, value: f64) -> Result<()> {
        if !value.is_finite() || value <= 0.0 {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Non-finite or non-positive discount factor at t={:.6}",
                    time
                ),
                category: "bootstrapping".to_string(),
            });
        }
        let (lo, hi) = self.df_bounds_for_time(time);
        if value < lo || value > hi {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "DF out of bounds at t={:.4}: got {:.6}, range [{:.6}, {:.6}]",
                    time, value, lo, hi
                ),
                category: "bootstrapping".to_string(),
            });
        }
        Ok(())
    }
}

impl GlobalSolveTarget for DiscountCurveTarget {
    type Quote = PreparedQuote<RateQuote>;
    type Curve = DiscountCurve;

    fn build_time_grid_and_guesses(
        &self,
        quotes: &[Self::Quote],
    ) -> Result<TimeGridAndGuesses<Self::Quote>> {
        let bounds = self
            .params
            .config
            .effective_rate_bounds(self.params.currency);
        let mut entries = Vec::new();
        let seed_curve = self.initial_curve.as_ref();

        for quote in quotes {
            let t = self.quote_time(quote)?;
            if t <= 0.0 {
                continue;
            }

            // Prefer seeded zeros from an initial curve (bootstrap) if available.
            let z = if let Some(curve) = seed_curve {
                let df = if t > 0.0 { curve.df(t)? } else { 1.0 };
                if df.is_finite() && df > 0.0 {
                    let implied_z = -df.ln() / t.max(1e-9);
                    implied_z.clamp(bounds.min_rate, bounds.max_rate)
                } else {
                    0.03_f64.clamp(bounds.min_rate, bounds.max_rate)
                }
            } else {
                0.03_f64.clamp(bounds.min_rate, bounds.max_rate)
            };
            entries.push((t, z, quote.clone()));
        }

        // Sort entries by pillar time so the global solver sees a strictly increasing knot grid.
        sorted_knot_grid(entries, "discount")
    }

    fn build_curve_from_params(&self, times: &[f64], params: &[f64]) -> Result<Self::Curve> {
        let knots = self.knots_from_params(times, params)?;
        self.build_curve_for_solver(&knots)
    }

    fn build_curve_final_from_params(&self, times: &[f64], params: &[f64]) -> Result<Self::Curve> {
        let knots = self.knots_from_params(times, params)?;
        self.build_curve_final(&knots)
    }

    fn residual_units(&self) -> crate::report::ResidualUnits {
        crate::report::ResidualUnits::PvPerUnitNotional
    }

    fn calculate_residuals(
        &self,
        curve: &Self::Curve,
        quotes: &[Self::Quote],
        residuals: &mut [f64],
    ) -> Result<()> {
        self.scratch.with_curve(curve, |ctx| {
            for (i, quote) in quotes.iter().enumerate() {
                if i >= residuals.len() {
                    break;
                }
                let pv = quote.calibration_value_raw(ctx, self.params.base_date)?;
                residuals[i] = pv / self.params.residual_notional;
            }
            Ok(())
        })
    }

    fn quote_value(&self, quote: &Self::Quote) -> Option<f64> {
        Some(quote.quote.value())
    }

    fn residual_key(&self, quote: &Self::Quote, _idx: usize) -> String {
        quote.quote.id().as_str().to_string()
    }

    fn residual_weights(&self, quotes: &[Self::Quote], weights_out: &mut [f64]) -> Result<()> {
        for (i, quote) in quotes.iter().enumerate() {
            let t = self.quote_time(quote)?.max(1e-6);
            weights_out[i] = pv01_residual_weight(
                quote,
                t,
                &self.params.config.discount_curve.weighting_scheme,
            );
        }
        Ok(())
    }

    /// Compute the Jacobian matrix using an optimized finite-difference scheme.
    ///
    /// # Implementation Notes
    ///
    /// While this method is part of the "Analytical Jacobian" interface, the implementation
    /// uses **efficient row-wise finite differences** rather than closed-form derivatives.
    /// This approach is significantly faster and more accurate than the solver's default
    /// "blind" finite-difference approximation because:
    ///
    /// 1. **Sparsity Exploitation**: Bootstrapped curves have a triangular structure—
    ///    instruments at time `t` are insensitive to knots at times `> t`. We exploit
    ///    this by skipping derivatives that are effectively zero.
    ///
    /// 2. **Configurable Step Size**: Uses `jacobian_step_size` from config rather than
    ///    a generic epsilon, allowing tuning for numerical stability.
    ///
    /// 3. **Curve Caching**: Reuses the base context and avoids redundant curve rebuilds.
    ///
    /// A true analytical Jacobian would require closed-form sensitivities of all instrument
    /// pricing formulas with respect to zero rates, which is not tractable for the full
    /// instrument universe (swaps, futures, FRAs with varying conventions).
    fn jacobian(
        &self,
        params: &[f64],
        times: &[f64],
        quotes: &[Self::Quote],
        jacobian: &mut [Vec<f64>],
    ) -> Result<()> {
        // Validation of dimensions
        if jacobian.len() != quotes.len() {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Jacobian rows {} != quotes {}",
                    jacobian.len(),
                    quotes.len()
                ),
                category: "jacobian".to_string(),
            });
        }
        if params.len() != times.len() {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!("Params {} != Times {}", params.len(), times.len()),
                category: "jacobian".to_string(),
            });
        }
        if !jacobian.is_empty() && jacobian[0].len() != params.len() {
            return Err(finstack_quant_core::Error::Calibration {
                message: format!(
                    "Jacobian cols {} != params {}",
                    jacobian[0].len(),
                    params.len()
                ),
                category: "jacobian".to_string(),
            });
        }

        // Central finite differences: O(h^2) accuracy vs O(h) for forward FD.
        let fd_eps = self.params.config.discount_curve.jacobian_step_size;
        let mut params_bumped = params.to_vec();

        // The pillar time of each quote is independent of the bumped parameters,
        // so derive it once rather than recomputing it inside every ±h column
        // loop (previously `2 * n_params * n_quotes` redundant calls).
        let quote_times = quotes
            .iter()
            .map(|q| self.quote_time(q))
            .collect::<Result<Vec<f64>>>()?;

        // Reused across columns: for any quote the +h and -h loops skip exactly
        // the same entries (same `t_cutoff` / `quote_times`), so every entry
        // that is read in the -h loop was freshly written in the +h loop. One
        // buffer therefore suffices instead of allocating per column.
        let mut vals_plus = vec![0.0_f64; quotes.len()];
        let has_local_interpolation = matches!(
            self.params.solve_interp,
            InterpStyle::Linear | InterpStyle::LogLinear
        );

        for j in 0..params.len() {
            let p_orig = params[j];

            let h = (p_orig.abs() * fd_eps).max(fd_eps);
            let t_cutoff = if j > 0 { times[j - 1] } else { 0.0 };

            // +h evaluation. Insert the bumped curve into the scratch context
            // in place (`with_curve` uses `insert_mut`), avoiding the full
            // `MarketContext` clone + consuming rebuild the previous code did.
            params_bumped[j] = p_orig + h;
            let curve_plus = self.build_curve_from_params(times, &params_bumped)?;
            self.scratch.with_curve(&curve_plus, |ctx_plus| {
                for (i, quote) in quotes.iter().enumerate() {
                    if has_local_interpolation && quote_times[i] < t_cutoff - 1e-4 {
                        continue;
                    }
                    let pv = quote.calibration_value_raw(ctx_plus, self.params.base_date)?;
                    vals_plus[i] = pv / self.params.residual_notional;
                }
                Ok(())
            })?;

            // -h evaluation
            params_bumped[j] = p_orig - h;
            let curve_minus = self.build_curve_from_params(times, &params_bumped)?;
            self.scratch.with_curve(&curve_minus, |ctx_minus| {
                for (i, quote) in quotes.iter().enumerate() {
                    if has_local_interpolation && quote_times[i] < t_cutoff - 1e-4 {
                        jacobian[i][j] = 0.0;
                        continue;
                    }
                    let pv = quote.calibration_value_raw(ctx_minus, self.params.base_date)?;
                    let val_minus = pv / self.params.residual_notional;

                    jacobian[i][j] = (vals_plus[i] - val_minus) / (2.0 * h);
                }
                Ok(())
            })?;

            params_bumped[j] = p_orig;
        }

        Ok(())
    }

    /// Returns `true` to indicate an efficient Jacobian is available.
    ///
    /// The discount curve target provides a custom Jacobian implementation that
    /// uses row-wise finite differences and only applies the causal sparsity
    /// shortcut for local interpolation schemes. Global/non-local schemes such
    /// as monotone-convex reprice every quote for every bumped knot.
    ///
    /// See [`jacobian`](Self::jacobian) for implementation details.
    fn supports_efficient_jacobian(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::prepared::PreparedQuote;
    use crate::solver::global;
    use crate::solver::traits::BootstrapTarget;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCountContext};
    use finstack_quant_core::market_data::term_structures::{
        RateCalibrationPillar, RateCalibrationQuote,
    };
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use time::Month;

    #[test]
    fn usd_isda_ois_bootstrap_matches_spot_normalized_annual_cashflows() {
        use crate::quotes::{Pillar, QuoteId};
        use finstack_quant_core::market_data::term_structures::OvernightProjection;
        use finstack_quant_core::types::IndexId;
        use time::macros::date;

        let index = IndexId::new("USD-ISDA-OIS");
        let curve_id = CurveId::new("USD-CREDIT-DISC");
        let params = DiscountCurveParams {
            curve_id: curve_id.clone(),
            currency: Currency::USD,
            base_date: date!(2026 - 12 - 16),
            method: CalibrationMethod::Bootstrap,
            interpolation: InterpStyle::LogLinear,
            extrapolation: ExtrapolationPolicy::Extend,
            overnight_projection: Some(OvernightProjection {
                index_id: index.clone(),
                projection_curve_id: curve_id,
            }),
            pricing_forward_id: None,
            conventions: Default::default(),
        };
        let swap = |tenor: &str, rate| {
            MarketQuote::Rates(RateQuote::Swap {
                id: QuoteId::new(tenor),
                index: index.clone(),
                pillar: Pillar::Tenor(tenor.parse().expect("swap tenor")),
                rate,
                spread_decimal: None,
            })
        };
        let (deposit, one_year, two_year) = (0.04, 0.05, 0.045);
        let quotes = [
            MarketQuote::Rates(RateQuote::Deposit {
                id: QuoteId::new("1M"),
                index: index.clone(),
                pillar: Pillar::Tenor("1M".parse().expect("deposit tenor")),
                rate: deposit,
            }),
            swap("1Y", one_year),
            swap("2Y", two_year),
        ];
        let (curve, report) = DiscountCurveTarget::solve(
            &params,
            &quotes,
            &MarketContext::new(),
            &CalibrationConfig::default(),
        )
        .expect("USD credit discount curve");
        assert!(report.success);

        // Spot is Dec 18. Jan 18 is a US holiday but a weekday. The first
        // anniversary falls on Saturday, rolling to Monday with no extra lag.
        let deposit_df = 1.0_f64 / (1.0 + deposit * 31.0 / 360.0);
        let spot_df = deposit_df.powf(2.0 / 31.0);
        let first_df = spot_df / (1.0 + one_year * 367.0 / 360.0);
        let second_df =
            (spot_df - two_year * first_df * 367.0 / 360.0) / (1.0 + two_year * 364.0 / 360.0);
        for (day, expected) in [
            (date!(2026 - 12 - 18), spot_df),
            (date!(2027 - 01 - 18), spot_df * deposit_df),
            (date!(2027 - 12 - 20), first_df),
            (date!(2028 - 12 - 18), second_df),
        ] {
            let actual = curve.df_on_date(day).expect("discount factor");
            assert!(
                (actual - expected).abs() < 1e-10,
                "{day}: {actual} vs {expected}"
            );
        }
    }

    #[test]
    fn discount_quote_time_uses_swap_payment_date_when_payment_delay_applies() {
        let base_date = Date::from_calendar_date(2024, Month::January, 2).expect("base_date");
        let maturity = base_date + time::Duration::days(365);

        // Native Quote
        // Native Quote
        let quote = crate::quotes::RateQuote::Swap {
            id: crate::quotes::QuoteId::new("SWP-1Y"),
            index: finstack_quant_core::types::IndexId::new("USD-SOFR-OIS"),
            pillar: crate::quotes::Pillar::Date(maturity), // 1Y
            rate: 0.02,
            spread_decimal: None,
        };

        // Assume delay 2 days (standard OIS)
        let delay = 2;
        let cal_id = "usny";
        let pay_date =
            finstack_quant_valuations_rates::add_payment_delay(maturity, delay, Some(cal_id))
                .expect("payment delay with usny calendar");

        let expected_yf = DayCount::Act365F
            .year_fraction(base_date, pay_date, DayCountContext::default())
            .expect("expected year_fraction to succeed");

        let target = DiscountCurveTarget::new(
            DiscountCurveTargetParams {
                base_date,
                currency: Currency::USD,
                curve_id: CurveId::new("USD-OIS"),
                solve_interp: InterpStyle::Linear,
                extrapolation: ExtrapolationPolicy::Flat,
                config: CalibrationConfig::default(),
                curve_day_count: DayCount::Act365F,
                residual_notional: 1.0,
            },
            MarketContext::new(),
        );

        // Mock instrument using Deposit with all required fields
        let instrument = std::sync::Arc::new(finstack_quant_valuations_rates::deposit::Deposit {
            id: InstrumentId::new("DEP-1Y"),
            fixed_rate: Some(rust_decimal::Decimal::try_from(0.02).expect("valid decimal")),
            discount_curve_id: CurveId::new("USD-OIS"),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: None,
            start_date: base_date,
            maturity: pay_date,
            notional: Money::from((1_i64, Currency::USD)),
            day_count: DayCount::Act360,
        });

        let pq = PreparedQuote::new(
            std::sync::Arc::new(quote),
            instrument,
            pay_date,
            expected_yf,
        );

        let actual = BootstrapTarget::quote_time(&target, &pq).expect("quote_time");
        assert!((actual - expected_yf).abs() < 1e-15);
    }

    #[test]
    fn global_solve_discount_curve_sanity_check() {
        // Sanity check that global runs with DiscountCurveTarget.
        let base_date = Date::from_calendar_date(2025, Month::December, 10).expect("base_date");
        let mut config = CalibrationConfig::default();
        config.solver = config.solver.with_tolerance(1e-9);

        let target = DiscountCurveTarget::new(
            DiscountCurveTargetParams {
                base_date,
                currency: Currency::USD,
                curve_id: CurveId::new("USD-OIS"),
                solve_interp: InterpStyle::Linear,
                extrapolation: ExtrapolationPolicy::Flat,
                config: config.clone(),
                curve_day_count: DayCount::Act365F,
                residual_notional: 1.0,
            },
            MarketContext::new(),
        );

        // Manual Simple Quote (Deposit)
        let maturity = base_date + time::Duration::days(365);
        let rate = 0.05;
        let p_time = 1.0;

        // RateQuote::Deposit
        let quote = crate::quotes::RateQuote::Deposit {
            id: crate::quotes::QuoteId::new("DEP-1Y"),
            index: finstack_quant_core::types::IndexId::new("USD-SOFR"),
            pillar: crate::quotes::Pillar::Date(maturity),
            rate,
        };

        // Dummy Instrument for PreparedQuote
        let instrument = std::sync::Arc::new(finstack_quant_valuations_rates::deposit::Deposit {
            id: InstrumentId::new("DEP-1Y"),
            fixed_rate: Some(rust_decimal::Decimal::try_from(rate).expect("valid decimal")),
            discount_curve_id: CurveId::new("USD-OIS"),
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: None,
            start_date: base_date,
            maturity,
            notional: Money::from((1_i64, Currency::USD)),
            day_count: DayCount::Act360,
        });

        let pq = PreparedQuote::new(std::sync::Arc::new(quote), instrument, maturity, p_time);
        let quotes = vec![pq];

        let (_curve, report) = global::optimize(
            &target,
            &quotes,
            &config,
            config.discount_curve.validation_tolerance,
            true,
        )
        .expect("solve");
        println!("Max residual: {}", report.max_residual);
        assert!(report.max_residual < 1e-6);
    }

    #[test]
    fn test_residual_normalization_invariance() {
        // Test that calibration with different notionals produces identical curves
        // This verifies the fix for residual normalization (pv / residual_notional)
        let base_date = Date::from_calendar_date(2025, Month::December, 10).expect("base_date");
        let mut config = CalibrationConfig::default();
        config.solver = config.solver.with_tolerance(1e-9);

        // Helper function to run calibration with a given notional
        let run_calibration = |notional: f64| -> DiscountCurve {
            let target = DiscountCurveTarget::new(
                DiscountCurveTargetParams {
                    base_date,
                    currency: Currency::USD,
                    curve_id: CurveId::new("USD-OIS"),
                    solve_interp: InterpStyle::Linear,
                    extrapolation: ExtrapolationPolicy::Flat,
                    config: config.clone(),
                    curve_day_count: DayCount::Act365F,
                    residual_notional: notional, // Different notionals
                },
                MarketContext::new(),
            );

            // Create a few deposit quotes with different maturities
            let mut quotes = Vec::new();
            for (days, rate) in [(30, 0.04), (90, 0.045), (180, 0.05), (365, 0.055)] {
                let maturity = base_date + time::Duration::days(days);
                let p_time = DayCount::Act365F
                    .year_fraction(base_date, maturity, DayCountContext::default())
                    .expect("year_fraction");

                let quote = crate::quotes::RateQuote::Deposit {
                    id: crate::quotes::QuoteId::new(format!("DEP-{}D", days)),
                    index: finstack_quant_core::types::IndexId::new("USD-SOFR"),
                    pillar: crate::quotes::Pillar::Date(maturity),
                    rate,
                };

                let instrument =
                    std::sync::Arc::new(finstack_quant_valuations_rates::deposit::Deposit {
                        id: InstrumentId::new(format!("DEP-{}D", days)),
                        fixed_rate: Some(
                            rust_decimal::Decimal::try_from(rate).expect("valid decimal"),
                        ),
                        discount_curve_id: CurveId::new("USD-OIS"),
                        instrument_pricing_overrides: Default::default(),
                        metric_pricing_overrides: Default::default(),
                        scenario_pricing_overrides: Default::default(),
                        attributes: Default::default(),
                        business_day_convention: BusinessDayConvention::Following,
                        calendar_id: None,
                        start_date: base_date,
                        maturity,
                        notional: Money::new(notional, Currency::USD).expect("valid money fixture"),
                        day_count: DayCount::Act360,
                    });

                let pq =
                    PreparedQuote::new(std::sync::Arc::new(quote), instrument, maturity, p_time);
                quotes.push(pq);
            }

            let (curve, report) = global::optimize(
                &target,
                &quotes,
                &config,
                config.discount_curve.validation_tolerance,
                true,
            )
            .expect("solve");

            // Ensure calibration succeeded with normalized residuals
            println!(
                "Notional {} - Max residual: {:.2e}",
                notional, report.max_residual
            );
            assert!(
                report.max_residual < 1e-8,
                "Max residual should be < 1e-8 in normalized units"
            );

            curve
        };

        // Run with notional = 1.0
        let curve_notional_1 = run_calibration(1.0);

        // Run with notional = 1,000,000.0
        let curve_notional_1m = run_calibration(1_000_000.0);

        // Compare curves at several points - they should be identical (within numerical tolerance)
        let test_times = vec![0.0, 0.25, 0.5, 0.75, 1.0];
        for t in test_times {
            let df_1 = curve_notional_1.df(t).expect("df");
            let df_1m = curve_notional_1m.df(t).expect("df");

            println!(
                "t={:.2}: df(notional=1.0)={:.12}, df(notional=1M)={:.12}, diff={:.2e}",
                t,
                df_1,
                df_1m,
                (df_1 - df_1m).abs()
            );

            assert!(
                (df_1 - df_1m).abs() < 1e-12,
                "Discount factors should be identical (within 1e-12) for t={:.2}, but got diff={:.2e}",
                t,
                (df_1 - df_1m).abs()
            );
        }
    }

    #[test]
    fn test_futures_initial_guess_applies_convexity_adjustment() {
        // Verify that a non-zero convexity_adjustment changes the initial guess DF
        // relative to using no adjustment.
        let base_date = Date::from_calendar_date(2025, Month::December, 10).expect("base_date");
        let config = CalibrationConfig::default();

        let target = DiscountCurveTarget::new(
            DiscountCurveTargetParams {
                base_date,
                currency: Currency::USD,
                curve_id: CurveId::new("USD-OIS"),
                solve_interp: InterpStyle::Linear,
                extrapolation: ExtrapolationPolicy::Flat,
                config,
                curve_day_count: DayCount::Act365F,
                residual_notional: 1.0,
            },
            MarketContext::new(),
        );

        let maturity = base_date + time::Duration::days(90);
        let p_time = DayCount::Act365F
            .year_fraction(base_date, maturity, DayCountContext::default())
            .expect("year_fraction");

        // Build two futures quotes: one without adjustment, one with 20bp adjustment
        let make_futures_quote = |adj: f64| -> PreparedQuote<RateQuote> {
            let quote = crate::quotes::RateQuote::Futures {
                id: crate::quotes::QuoteId::new("FUT-3M"),
                contract:
                    finstack_quant_valuations_core::market::conventions::ids::IrFutureContractId::new(
                        "CME:SR3",
                    ),
                expiry: maturity,
                price: 95.0, // implies 5% futures rate
                convexity_adjustment: adj,
            };
            // Use a Deposit instrument as a placeholder -- initial_guess only
            // inspects the quote, not the instrument.
            let instrument =
                std::sync::Arc::new(finstack_quant_valuations_rates::deposit::Deposit {
                    id: InstrumentId::new("FUT-3M"),
                    fixed_rate: Some(rust_decimal::Decimal::try_from(0.05).expect("valid decimal")),
                    discount_curve_id: CurveId::new("USD-OIS"),
                    instrument_pricing_overrides: Default::default(),
                    metric_pricing_overrides: Default::default(),
                    scenario_pricing_overrides: Default::default(),
                    attributes: Default::default(),
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: None,
                    start_date: base_date,
                    maturity,
                    notional: Money::from((1_i64, Currency::USD)),
                    day_count: DayCount::Act360,
                });

            PreparedQuote::new(std::sync::Arc::new(quote), instrument, maturity, p_time)
        };

        let quote_no_adj = make_futures_quote(0.0);
        let quote_with_adj = make_futures_quote(0.002); // 20bp adjustment

        let guess_no_adj =
            BootstrapTarget::initial_guess(&target, &quote_no_adj, &[]).expect("guess no adj");
        let guess_with_adj =
            BootstrapTarget::initial_guess(&target, &quote_with_adj, &[]).expect("guess with adj");

        // With a positive convexity adjustment, forward_rate < futures_rate,
        // so the discount factor should be higher (closer to 1).
        println!(
            "guess_no_adj={:.10}, guess_with_adj={:.10}, diff={:.2e}",
            guess_no_adj,
            guess_with_adj,
            (guess_no_adj - guess_with_adj).abs()
        );

        assert!(
            guess_with_adj > guess_no_adj,
            "Convexity adjustment should increase the DF (lower forward rate); \
             got no_adj={}, with_adj={}",
            guess_no_adj,
            guess_with_adj
        );

        let quote_zero = make_futures_quote(0.0);
        let guess_zero =
            BootstrapTarget::initial_guess(&target, &quote_zero, &[]).expect("guess zero");
        assert!(
            (guess_no_adj - guess_zero).abs() < 1e-15,
            "explicit 0.0 convexity must match the no-adjustment guess"
        );
    }

    #[test]
    fn replay_recipe_preserves_supported_mixed_quote_shapes_losslessly() {
        let date = Date::from_calendar_date(2025, Month::September, 17).expect("valid date");
        let index = finstack_quant_core::types::IndexId::new("USD-SOFR-OIS");
        let quotes = [
            RateQuote::Deposit {
                id: crate::quotes::QuoteId::new("DEP"),
                index: index.clone(),
                pillar: crate::quotes::Pillar::Date(date),
                rate: 0.043,
            },
            RateQuote::Fra {
                id: crate::quotes::QuoteId::new("FRA"),
                index: index.clone(),
                start: crate::quotes::Pillar::Tenor("3M".parse().expect("valid tenor")),
                end: crate::quotes::Pillar::Date(date),
                rate: 0.041,
            },
            RateQuote::Futures {
                id: crate::quotes::QuoteId::new("FUT"),
                contract:
                    finstack_quant_valuations_core::market::conventions::ids::IrFutureContractId::new(
                        "CME:SR3",
                    ),
                expiry: date,
                price: 95.75,
                convexity_adjustment: 0.0001,
            },
            RateQuote::Swap {
                id: crate::quotes::QuoteId::new("SWAP"),
                index,
                pillar: crate::quotes::Pillar::Tenor("5Y".parse().expect("valid tenor")),
                rate: 0.039,
                spread_decimal: Some(0.00025),
            },
        ];
        let replay_quotes: Vec<_> = quotes.iter().map(RateCalibrationQuote::from).collect();

        assert!(matches!(
            &replay_quotes[0],
            RateCalibrationQuote::Deposit {
                pillar: RateCalibrationPillar::Date(value),
                ..
            } if *value == date
        ));
        assert!(matches!(
            &replay_quotes[1],
            RateCalibrationQuote::Fra {
                start: RateCalibrationPillar::Tenor(_),
                end: RateCalibrationPillar::Date(value),
                ..
            } if *value == date
        ));
        assert!(matches!(
            &replay_quotes[2],
            RateCalibrationQuote::Futures {
                convexity_adjustment: Some(value),
                ..
            } if (*value - 0.0001).abs() < f64::EPSILON
        ));
        assert!(matches!(
            &replay_quotes[3],
            RateCalibrationQuote::Swap {
                spread_decimal: Some(value),
                ..
            } if (*value - 0.00025).abs() < f64::EPSILON
        ));
    }
}
