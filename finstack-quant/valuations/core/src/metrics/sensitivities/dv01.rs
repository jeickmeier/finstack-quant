//! Unified DV01 calculator supporting parallel and triangular key-rate
//! sensitivities.
//!
//! Computes parallel DV01 (combined or per-curve) and triangular key-rate
//! DV01 across buckets so **sum of bucketed DV01 ≈ parallel DV01**. Quote-level
//! par-rate key-rate DV01 is computed via [`rate_quote_dv01_series`].
//!
//! # Units and Sign Convention
//!
//! - **DV01 is expressed in currency units per basis point (1bp = 0.0001)**
//! - A DV01 of -100 means the instrument loses $100 when rates rise by 1bp
//! - Positive DV01: instrument gains value when rates rise (rare, e.g., short positions)
//! - Negative DV01: instrument loses value when rates rise (typical for long bonds)
//!
//! # Key Features
//!
//! - **Type-safe curve discovery**: Uses canonical instrument market dependencies
//! - **Mathematically correct**: Triangular weights partition unity across bucket grid
//! - **Multiple curve types**: Handles discount, forward, and credit curves
//! - **Quote-level series**: Supported via [`rate_quote_dv01_series`] for exact
//!   calibrated-curve attribution
//!
//! # Quick Start
//!
//! For DV01 calculations, use the [`MetricId::Dv01`] or [`MetricId::BucketedDv01`]
//! metrics via the [`Instrument::price_with_metrics`] method:

use crate::instruments::Instrument;
use crate::instruments::RatesCurveKind;
use crate::metrics::MetricCalculator;
use crate::metrics::sensitivities::bump_config;
use crate::metrics::{MetricContext, MetricId};

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::CurveId;

type RateReprice =
    fn(&MetricContext, &MarketContext, Option<&CurveId>) -> finstack_quant_core::Result<f64>;

/// Reprice for a rate scenario. Instruments whose projected cashflows respond
/// to rates (agency mortgages) rebuild themselves through
/// [`Instrument::rate_risk_rebuild`]; the generic bucket/parallel machinery
/// and active pricing dispatch stay identical.
fn reprice_rate_risk(
    context: &MetricContext,
    market: &MarketContext,
    _changed_curve: Option<&CurveId>,
) -> finstack_quant_core::Result<f64> {
    let as_of = context.as_of;
    match context
        .instrument
        .rate_risk_rebuild(context.curves.as_ref(), market, as_of)?
    {
        Some(rebuilt) => context.reprice_instrument_raw(rebuilt.as_ref(), market, as_of),
        None => context.reprice_raw(market, as_of),
    }
}

// Configuration Types

/// DV01 calculation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dv01ComputationMode {
    /// Single scalar from parallel bump of all curves together.
    ParallelCombined,
    /// Per-curve parallel bumps (stored as series).
    ParallelPerCurve,
    /// Key-rate buckets per curve using triangular zero-rate bumps.
    KeyRateTriangular,
}

/// Rate-curve subset to include in a DV01-style bump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RateCurveSelection {
    /// Include all rate curves declared by the instrument.
    All,
    /// Include only forward/projection curves.
    ForwardOnly,
    /// Include only the discount/funding curve.
    ///
    /// Use this for Rho calculations where only the discount curve is bumped,
    /// leaving the forward swap rate (and hence the option's intrinsic value)
    /// unchanged — which is the correct definition of option rho.
    DiscountOnly,
}

/// Configuration for DV01 calculations.
#[derive(Clone, Debug)]
pub struct Dv01CalculatorConfig {
    /// Computation mode (parallel vs bucketed, triangular vs per-curve).
    pub(crate) mode: Dv01ComputationMode,
    /// MetricId under which to store per-curve or per-bucket series.
    /// Defaults to `BucketedDv01`. Set to e.g. `Pv01` when using
    /// `ParallelPerCurve` mode for PV01 so keys read `pv01::USD-OIS`.
    pub(crate) series_id: MetricId,
    /// Subset of rate curves included in the bump.
    pub(crate) curve_selection: RateCurveSelection,
}

impl Default for Dv01CalculatorConfig {
    fn default() -> Self {
        Self {
            mode: Dv01ComputationMode::KeyRateTriangular,
            series_id: MetricId::BucketedDv01,
            curve_selection: RateCurveSelection::All,
        }
    }
}

impl Dv01CalculatorConfig {
    /// Create config for parallel DV01 (all curves together).
    pub fn parallel_combined() -> Self {
        Self {
            mode: Dv01ComputationMode::ParallelCombined,
            series_id: MetricId::BucketedDv01,
            curve_selection: RateCurveSelection::All,
        }
    }

    /// Create config for parallel bump of the discount/funding curve only.
    ///
    /// This is the correct configuration for option **Rho**: bumping only the
    /// discount curve isolates pure discounting sensitivity while leaving the
    /// forward swap rate (and hence the option's intrinsic value) unchanged.
    /// Contrast with `parallel_combined()` which bumps both discount and forward
    /// curves and conflates Rho with Delta.
    pub fn parallel_discount_only() -> Self {
        Self {
            mode: Dv01ComputationMode::ParallelCombined,
            series_id: MetricId::BucketedDv01,
            curve_selection: RateCurveSelection::DiscountOnly,
        }
    }

    /// Create config for parallel DV01 over forward/projection curves only.
    pub fn parallel_forward_only() -> Self {
        Self {
            mode: Dv01ComputationMode::ParallelCombined,
            series_id: MetricId::BucketedDv01,
            curve_selection: RateCurveSelection::ForwardOnly,
        }
    }

    /// Create config for parallel DV01 per curve.
    pub fn parallel_per_curve() -> Self {
        Self {
            mode: Dv01ComputationMode::ParallelPerCurve,
            series_id: MetricId::BucketedDv01,
            curve_selection: RateCurveSelection::All,
        }
    }

    /// Create config for triangular key-rate DV01.
    ///
    /// This is the default and recommended method for most use cases.
    /// Uses triangular weights on the bucket grid, ensuring sum ≈ parallel within ~0.1%.
    pub fn triangular_key_rate() -> Self {
        Self {
            mode: Dv01ComputationMode::KeyRateTriangular,
            ..Self::default()
        }
    }

    /// Create config for triangular key-rate DV01 on discount curves only.
    pub fn triangular_discount_only() -> Self {
        Self {
            curve_selection: RateCurveSelection::DiscountOnly,
            ..Self::triangular_key_rate()
        }
    }

    /// Override the metric ID used for storing per-curve or per-bucket series.
    pub fn with_series_id(mut self, id: MetricId) -> Self {
        self.series_id = id;
        self
    }

    fn includes_curve_kind(&self, kind: RatesCurveKind) -> bool {
        matches!(
            (self.curve_selection, kind),
            (
                RateCurveSelection::All,
                RatesCurveKind::Discount | RatesCurveKind::Forward
            ) | (RateCurveSelection::ForwardOnly, RatesCurveKind::Forward)
                | (RateCurveSelection::DiscountOnly, RatesCurveKind::Discount)
        )
    }
}

// Unified DV01 Calculator

/// Unified DV01 calculator supporting all computation modes.
///
/// This calculator provides two mathematically correct key-rate methods:
///
/// 1. **Triangular Zero-Rate** (`KeyRateTriangular`): Uses triangular weights
///    defined by the bucket grid, ensuring sum of bucketed DV01 ≈ parallel DV01.
///
/// 2. **Par-Rate Bumping** ([`rate_quote_dv01_series`]): Bumps par rates of
///    calibration instruments and re-bootstraps, ensuring exact sum = parallel.
pub struct UnifiedDv01Calculator {
    config: Dv01CalculatorConfig,
    reprice: RateReprice,
    last_exposure: Option<(Date, Date)>,
}

impl UnifiedDv01Calculator {
    /// Create a new calculator with the given configuration.
    ///
    /// # Arguments
    ///
    /// * `config` - Rate curve roles, shock mode and series key for DV01.
    pub fn new(config: Dv01CalculatorConfig) -> Self {
        Self {
            config,
            reprice: reprice_rate_risk,
            last_exposure: None,
        }
    }

    /// Keep zero buckets on the requested grid without shocking a curve beyond
    /// the last possible exposure. Only use this for known dated factor queries.
    ///
    /// # Arguments
    ///
    /// * `discount` - Last date at which pricing can query the discount source,
    ///   including any projection backed by that same source.
    /// * `projection` - Last date queried on a separate projection curve.
    #[must_use]
    pub fn with_last_exposure(mut self, discount: Date, projection: Date) -> Self {
        self.last_exposure = Some((discount, projection));
        self
    }

    /// Reuse product-specific projection state for each rate shock.
    ///
    /// # Arguments
    ///
    /// * `reprice` - Returns the raw holder PV on the supplied bumped market.
    ///   The last argument identifies the independent curve shocked, or is
    ///   `None` for a joint parallel shock. The callback must preserve the
    ///   metric context's selected pricing dispatch and valuation date.
    #[must_use]
    pub fn with_reprice(mut self, reprice: RateReprice) -> Self {
        self.reprice = reprice;
        self
    }
}

impl MetricCalculator for UnifiedDv01Calculator {
    fn rate_shock_basis(
        &self,
        _instrument: &dyn Instrument,
        _market: &MarketContext,
    ) -> Option<crate::metrics::ShockBasis> {
        use crate::metrics::ShockBasis;
        Some(match self.config.curve_selection {
            RateCurveSelection::DiscountOnly => ShockBasis::DiscountRate,
            RateCurveSelection::ForwardOnly => ShockBasis::ForwardRate,
            RateCurveSelection::All
                if self.config.mode == Dv01ComputationMode::ParallelPerCurve =>
            {
                ShockBasis::PerCurveRate
            }
            RateCurveSelection::All => ShockBasis::DirectRate,
        })
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        // Resolve bump size from config, then layer instrument overrides.
        let defaults = bump_config::resolve(context)?;
        let bump_bp = defaults.rate_bump_bp;

        let deps = context
            .instrument
            .market_dependencies_at(&context.curves, context.as_of)?;
        let curves = self.collect_sources(&deps.curves, &context.curves)?;

        match self.config.mode {
            Dv01ComputationMode::ParallelCombined => {
                self.compute_parallel_combined(context, &curves, bump_bp)
            }
            Dv01ComputationMode::ParallelPerCurve => {
                self.compute_parallel_per_curve(context, &curves, bump_bp)
            }
            Dv01ComputationMode::KeyRateTriangular => {
                let buckets = &defaults.dv01_buckets_years;
                self.compute_key_rate_triangular(context, &curves, bump_bp, buckets)
            }
        }
    }
}

impl UnifiedDv01Calculator {
    /// Collect independent rate curves to shock for the selected instrument roles.
    ///
    /// A linked overnight projection contributes its source discount curve once.
    /// Nodal and analytic discount sources both support direct zero-rate shocks.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument declaring its active discount and projection curves.
    /// * `market` - Market snapshot holding the curves in their declared roles.
    ///
    /// # Errors
    ///
    /// Returns an error if any selected rate curve cannot be found.
    pub fn collect_curves(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
    ) -> finstack_quant_core::Result<Vec<(CurveId, RatesCurveKind)>> {
        self.collect_sources(&instrument.market_dependencies()?.curves, market)
    }

    fn collect_sources(
        &self,
        deps: &crate::instruments::InstrumentCurves,
        market: &MarketContext,
    ) -> finstack_quant_core::Result<Vec<(CurveId, RatesCurveKind)>> {
        let mut curves = Vec::new();
        let mut missing_curves = Vec::new();
        for (id, kind) in deps
            .all_with_kind()
            .filter(|(_, kind)| self.config.includes_curve_kind(*kind))
        {
            let (id, kind) = match kind {
                RatesCurveKind::Forward
                    if let Some(source) = market.get_overnight_projection_source(&id) =>
                {
                    (source.clone(), RatesCurveKind::Discount)
                }
                _ => (id, kind),
            };
            let found = match kind {
                RatesCurveKind::Discount => market.get_discounting(&id).is_ok(),
                RatesCurveKind::Forward => market.get_forward(&id).is_ok(),
                RatesCurveKind::Credit | RatesCurveKind::Inflation => continue,
            };
            if !found {
                missing_curves.push(id);
            } else if !curves
                .iter()
                .any(|(existing, existing_kind)| existing == &id && existing_kind == &kind)
            {
                curves.push((id, kind));
            }
        }

        if !missing_curves.is_empty() {
            return Err(finstack_quant_core::Error::from(
                finstack_quant_core::InputError::NotFound {
                    id: format!(
                        "rate_curves for DV01 (missing: {})",
                        missing_curves
                            .iter()
                            .map(CurveId::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                },
            ));
        }

        Ok(curves)
    }

    /// Compute parallel DV01 with all curves bumped together (central differencing).
    ///
    /// Uses in-place scratch bumps to avoid cloning the market context for each
    /// bump direction.
    fn compute_parallel_combined(
        &self,
        context: &mut MetricContext,
        curves: &[(CurveId, RatesCurveKind)],
        bump_bp: f64,
    ) -> finstack_quant_core::Result<f64> {
        if curves.is_empty() {
            return Ok(0.0);
        }

        let (pv_up, pv_down) = self.parallel_prices(context, curves, bump_bp)?;
        crate::metrics::finite_difference::sensitivity_central_diff(pv_up, pv_down, bump_bp)
    }

    /// Reprice simultaneous up and down shifts for parallel delta or curvature.
    ///
    /// # Arguments
    ///
    /// * `context` - Base market and pricing dispatch. Scratch bumps are reverted after use.
    /// * `curves` - Distinct active discount and projection roles from [`Self::collect_curves`].
    /// * `bump_bp` - Positive one-sided shift in basis points.
    pub fn parallel_prices(
        &self,
        context: &mut MetricContext,
        curves: &[(CurveId, RatesCurveKind)],
        bump_bp: f64,
    ) -> finstack_quant_core::Result<(f64, f64)> {
        let spec_up = BumpSpec::parallel_bp(bump_bp);
        let spec_down = BumpSpec::parallel_bp(-bump_bp);

        context.with_market_scratch(|context, scratch| {
            // Apply all up bumps, reprice, then revert all.
            let mut tokens_up = Vec::with_capacity(curves.len());
            for (curve_id, _kind) in curves {
                tokens_up.push(scratch.apply_curve_bump_in_place(curve_id, spec_up)?);
            }
            let pv_up = (self.reprice)(context, scratch, None)?;
            for token in tokens_up.into_iter().rev() {
                scratch.revert_scratch_bump(token)?;
            }

            // Apply all down bumps, reprice, then revert all.
            let mut tokens_down = Vec::with_capacity(curves.len());
            for (curve_id, _kind) in curves {
                tokens_down.push(scratch.apply_curve_bump_in_place(curve_id, spec_down)?);
            }
            let pv_down = (self.reprice)(context, scratch, None)?;
            for token in tokens_down.into_iter().rev() {
                scratch.revert_scratch_bump(token)?;
            }

            Ok((pv_up, pv_down))
        })
    }

    /// Compute parallel DV01 per curve and store as series (central differencing).
    ///
    /// Uses in-place scratch bumps to avoid cloning the market context per curve.
    fn compute_parallel_per_curve(
        &self,
        context: &mut MetricContext,
        curves: &[(CurveId, RatesCurveKind)],
        bump_bp: f64,
    ) -> finstack_quant_core::Result<f64> {
        if curves.is_empty() {
            return Ok(0.0);
        }

        let mut series = Vec::with_capacity(curves.len());

        context.with_market_scratch(|context, scratch| {
            for (curve_id, _kind) in curves {
                let token_up =
                    scratch.apply_curve_bump_in_place(curve_id, BumpSpec::parallel_bp(bump_bp))?;
                let pv_up = (self.reprice)(context, scratch, Some(curve_id))?;
                scratch.revert_scratch_bump(token_up)?;

                let token_down =
                    scratch.apply_curve_bump_in_place(curve_id, BumpSpec::parallel_bp(-bump_bp))?;
                let pv_down = (self.reprice)(context, scratch, Some(curve_id))?;
                scratch.revert_scratch_bump(token_down)?;

                let dv01 = crate::metrics::finite_difference::sensitivity_central_diff(
                    pv_up, pv_down, bump_bp,
                )?;
                series.push((curve_id.as_str().to_string(), dv01));
            }
            Ok(())
        })?;

        let total_dv01 = super::bucket_total(&series)?;
        context.store_bucketed_series(self.config.series_id.clone(), series)?;
        Ok(total_dv01)
    }

    /// Compute key-rate DV01 using triangular zero-rate bumps.
    ///
    /// This method uses triangular weights defined by the bucket grid (not curve knots),
    /// ensuring that the sum of bucketed DV01 equals parallel DV01.
    fn compute_key_rate_triangular(
        &self,
        context: &mut MetricContext,
        curves: &[(CurveId, RatesCurveKind)],
        bump_bp: f64,
        buckets: &[f64],
    ) -> finstack_quant_core::Result<f64> {
        if curves.is_empty() {
            return Ok(0.0);
        }

        // Intentionally condition onto `context.as_of` rather than reusing
        // unconditioned `with_market_scratch`: triangular bumps below operate
        // on the conditioned source clock (see `compute_triangular_for_curve`).
        let mut scratch = context.curves.condition(context.as_of)?;
        let mut curve_totals = Vec::with_capacity(curves.len());
        for (curve_id, _kind) in curves.iter() {
            let curve_metric_id = MetricId::composite(&self.config.series_id, &[curve_id.as_str()]);
            let curve_total = self.compute_triangular_for_curve(
                context,
                &mut scratch,
                curve_id,
                curve_metric_id,
                bump_bp,
                buckets,
            )?;

            curve_totals.push((curve_id, curve_total));
        }

        super::bucket_total(&curve_totals)
    }

    /// Compute triangular key-rate DV01 for a single curve (central differencing).
    ///
    /// Uses triangular weights based on the bucket grid, ensuring proper partitioning.
    /// Employs in-place scratch bumps to avoid cloning the market context per bucket.
    fn compute_triangular_for_curve(
        &self,
        context: &mut MetricContext,
        scratch: &mut MarketContext,
        curve_id: &CurveId,
        metric_id: MetricId,
        bump_bp: f64,
        buckets: &[f64],
    ) -> finstack_quant_core::Result<f64> {
        // Triangular weight construction below assumes `buckets` is strictly
        // increasing; an unsorted slice produces zero-sum or inverted buckets
        // silently. Validate up-front rather than letting bad input through.
        crate::metrics::buckets::validate_buckets_strictly_increasing(buckets)?;

        // The shock lives on the conditioned source clock. Subtract the
        // original coordinates, since a day count need not be additive.
        let horizon = if let Some((discount, projection)) = self.last_exposure {
            let remaining =
                |source, day_count: DayCount, ctx, end| -> finstack_quant_core::Result<f64> {
                    Ok(day_count.year_fraction(source, end, ctx)?
                        - day_count.year_fraction(source, context.as_of, ctx)?)
                };
            if let Some(curve) = scratch.curve(curve_id).and_then(|c| c.forward()) {
                remaining(
                    curve.source_base_date(),
                    curve.day_count(),
                    curve.day_count_context(),
                    projection,
                )?
            } else {
                let curve = scratch.get_discounting(curve_id)?;
                remaining(
                    curve.source_base_date(),
                    curve.day_count(),
                    curve.day_count_context(),
                    discount,
                )?
            }
        } else {
            f64::INFINITY
        };

        let mut series: Vec<(std::borrow::Cow<'static, str>, f64)> =
            Vec::with_capacity(buckets.len());

        for (i, &target_time) in buckets.iter().enumerate() {
            let label = std::borrow::Cow::Owned(crate::metrics::format_key_rate_label(target_time));
            if i > 0 && buckets[i - 1] >= horizon {
                series.push((label, 0.0));
                continue;
            }
            // Build bucket-shaped bumps with half-triangle wings at the
            // first and last buckets so the bump-set partitions unity
            // across the full curve. Using a finite `prev = 0.0` at the
            // first bucket would produce a rising triangle from t=0 and
            // understate short-end DV01 — see
            // `BumpSpec::triangular_key_rate_bucket_bp` for the rationale.
            let build = |bp: f64| -> BumpSpec {
                BumpSpec::triangular_key_rate_bucket_bp(
                    buckets[..i].last().copied(),
                    target_time,
                    buckets.get(i + 1).copied(),
                    bp,
                )
            };

            let spec_up = build(bump_bp);
            let token_up = scratch.apply_curve_bump_in_place(curve_id, spec_up)?;
            let pv_up = (self.reprice)(context, scratch, Some(curve_id))?;
            scratch.revert_scratch_bump(token_up)?;

            let spec_down = build(-bump_bp);
            let token_down = scratch.apply_curve_bump_in_place(curve_id, spec_down)?;
            let pv_down = (self.reprice)(context, scratch, Some(curve_id))?;
            scratch.revert_scratch_bump(token_down)?;

            let dv01 = crate::metrics::finite_difference::sensitivity_central_diff(
                pv_up, pv_down, bump_bp,
            )?;
            series.push((label, dv01));
        }

        let total: f64 = super::bucket_total(&series)?;
        context.store_bucketed_series(metric_id, series)?;
        Ok(total)
    }
}

/// Reprice each original rate quote independently in both directions.
///
/// # Arguments
///
/// * `curve_id` - Owning discount or projection curve. Dependent curves may
///   recalibrate, but only one quote belonging to this source is moved.
/// * `recipe` - The owning curve's original accepted calibration execution.
/// * `bump_bp` - Positive symmetric quote shock in basis points.
/// * `reprice` - Callback that replays the exact shock and returns signed
///   instrument PV in its reporting currency.
///
/// # Errors
///
/// Returns an error if the execution is absent, if the reported coordinates
/// collide, or if either scenario cannot be recalibrated and priced.
pub fn rate_quote_dv01_series(
    curve_id: &CurveId,
    recipe: &finstack_quant_core::market_data::term_structures::RateCalibrationRecipe,
    bump_bp: f64,
    mut reprice: impl FnMut(crate::recalibration::QuoteBump) -> finstack_quant_core::Result<f64>,
) -> finstack_quant_core::Result<Vec<(String, f64)>> {
    let execution = recipe
        .execution
        .fit()
        .filter(|execution| execution.outcome.accepted && !execution.bindings.is_empty())
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "bucketed DV01 requires an accepted quote replay for {curve_id}"
            ))
        })?;
    let labels = rate_quote_bucket_labels(curve_id, &execution.bindings)?;
    let mut series = Vec::with_capacity(execution.bindings.len());
    for (binding, label) in execution.bindings.iter().zip(labels) {
        let shock = |bp| crate::recalibration::QuoteBump::RateQuoteBp {
            curve_id: curve_id.clone(),
            quote_id: binding.quote_id.clone(),
            pillar_date: binding.pillar_date,
            bp,
        };
        let up = reprice(shock(bump_bp))?;
        let down = reprice(shock(-bump_bp))?;
        series.push((
            label,
            crate::metrics::finite_difference::sensitivity_central_diff(up, down, bump_bp)?,
        ));
    }
    Ok(series)
}

/// Label each rate quote's DV01 bucket by its pillar's tenor.
///
/// A pillar's year fraction is rounded to whole months by
/// [`crate::metrics::format_bucket_label`], so a one-month deposit maturing
/// 0.093 years out reads `1m` and a ten-year swap 10.016 years out reads
/// `10y`, the rule `bucketed_cs01` applies to a hazard quote on an explicit
/// date (a hazard quote quoted as a tenor is labelled by that tenor). A pillar
/// under half a month, or one whose rounded label another quote of the curve
/// shares, keeps its exact year fraction (`0.0192y`) so every label stays a
/// distinct, parseable coordinate.
///
/// # Arguments
///
/// * `curve_id` - Curve owning the quotes, named in errors.
/// * `bindings` - The curve's resolved quote bindings in replay order.
///
/// # Errors
///
/// Returns a validation error for a non-finite or non-positive pillar time,
/// or when two quotes resolve to the same pillar time.
pub fn rate_quote_bucket_labels(
    curve_id: &CurveId,
    bindings: &[finstack_quant_core::market_data::term_structures::RateQuoteBinding],
) -> finstack_quant_core::Result<Vec<String>> {
    use crate::metrics::{format_bucket_label, format_key_rate_label};
    for binding in bindings {
        if !binding.pillar_time.is_finite() || binding.pillar_time <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rate quote {} has invalid pillar time {} for {curve_id}",
                binding.quote_id, binding.pillar_time
            )));
        }
    }
    let rounded: Vec<_> = bindings
        .iter()
        .map(|binding| format_bucket_label(binding.pillar_time))
        .collect();
    let mut labels = finstack_quant_core::FxHashSet::default();
    let mut result = Vec::with_capacity(bindings.len());
    for (binding, label) in bindings.iter().zip(&rounded) {
        let shared = rounded.iter().filter(|other| *other == label).count() > 1;
        let label = if shared || label == "0m" {
            format_key_rate_label(binding.pillar_time)
        } else {
            label.clone().into_owned()
        };
        if !labels.insert(label.clone()) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "bucketed DV01 has multiple quote targets at {curve_id}::{label}"
            )));
        }
        result.push(label);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::rate_quote_bucket_labels;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::term_structures::RateQuoteBinding;
    use finstack_quant_core::types::CurveId;

    fn binding(quote_id: &str, pillar_time: f64) -> RateQuoteBinding {
        RateQuoteBinding {
            quote_id: quote_id.to_string(),
            // Labels depend on the pillar time only.
            pillar_date: Date::from_calendar_date(2025, time::Month::January, 15)
                .expect("valid date"),
            pillar_time,
        }
    }

    #[test]
    fn rate_quote_buckets_read_as_tenors() {
        // ACT/365F pillars of the USD-OIS fit from 15 January 2025: 34, 92,
        // 372, 736, 1833 and 3656 days after the base date.
        let bindings = [
            binding("USD-OIS-1M", 34.0 / 365.0),
            binding("USD-OIS-3M", 92.0 / 365.0),
            binding("USD-OIS-1Y", 372.0 / 365.0),
            binding("USD-OIS-2Y", 736.0 / 365.0),
            binding("USD-OIS-5Y", 1833.0 / 365.0),
            binding("USD-OIS-10Y", 3656.0 / 365.0),
        ];
        let labels = rate_quote_bucket_labels(&CurveId::new("USD-OIS"), &bindings).expect("labels");
        assert_eq!(labels, ["1m", "3m", "1y", "2y", "5y", "10y"]);
    }

    #[test]
    fn short_or_shared_pillars_keep_exact_coordinates() {
        // 7 and 14 days both round to zero months; 30 and 31 days both to one.
        let bindings = [
            binding("1W", 0.0192),
            binding("2W", 0.0384),
            binding("A", 30.0 / 365.0),
            binding("B", 31.0 / 365.0),
            binding("3M", 0.25),
        ];
        let labels = rate_quote_bucket_labels(&CurveId::new("C"), &bindings).expect("labels");
        assert_eq!(
            labels,
            [
                "0.0192y".to_string(),
                "0.0384y".to_string(),
                format!("{}y", 30.0 / 365.0),
                format!("{}y", 31.0 / 365.0),
                "3m".to_string(),
            ]
        );
        assert!(
            rate_quote_bucket_labels(&CurveId::new("C"), &[binding("X", 1.5), binding("Y", 1.5)])
                .is_err()
        );
    }
}
