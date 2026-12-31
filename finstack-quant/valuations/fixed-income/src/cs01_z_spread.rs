//! Z-spread CS01 fallback for discounting-priced credit instruments.
//!
//! Some credit-risky instruments (term loans, and revolving-credit facilities
//! with no hazard curve) are valued by **deterministic cashflow discounting**:
//! their pricer discounts contractual cashflows on a single discount curve and
//! never consumes a hazard/credit curve. For those instruments the canonical
//! [par-spread / hazard-rebootstrap CS01][canonical] is identically zero — a
//! hazard bump never moves the PV — so credit-spread risk would silently read
//! as `0.0`.
//!
//! This module computes CS01 for those instruments using the **market-standard
//! z-spread bump**, mirroring the bond z-spread fallback in the bond's
//! `metrics::cs01`:
//!
//! ```text
//! CS01 = (PV_z(z* + 1bp) - PV_z(z* - 1bp)) / 2
//! ```
//!
//! where `PV_z(z) = Σ CF_i · DF(settlement, T_i) · shift(z, t_i)` and `shift`
//! adds the spread `z` on the explicit instrument quote basis (see
//! [`Compounding::spread_discount_factor`]). The anchor `z*` is solved so that `PV_z(z*)`
//! reproduces the instrument's quoted price when one is supplied. An explicit
//! quoted spread is used directly; otherwise the anchor is `z* = 0` (the model PV), so unquoted instruments report the
//! spread sensitivity at the current market level.
//!
//! # Relationship to DV01
//!
//! For a **fixed-rate** instrument discounted on a single curve, the z-spread
//! bump and a parallel discount-curve DV01 bump move the same zero rates, so
//! CS01 and DV01 have very similar magnitude — this is expected (spread
//! duration ≈ rate duration for fixed cashflows) and matches the bond z-spread
//! fallback. For a **floating-rate** instrument the two differ: DV01 also
//! reprojects the floating coupons off the forward curve, whereas the z-spread
//! shift only touches discounting (coupons are held fixed), isolating the
//! credit-spread component.
//!
//! # Units and sign convention
//!
//! CS01 is in **currency units per basis point**. A long credit holder loses
//! value when spreads widen, so a long loan reports a **negative** CS01 — the
//! same convention as every other CS01 calculator in the workspace.
//!
//! [canonical]: finstack_quant_valuations_core::metrics::sensitivities::cs01
//! [`Compounding::spread_discount_factor`]: finstack_quant_core::math::Compounding::spread_discount_factor

use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::{
    GenericBucketedCs01, GenericParallelCs01,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, format_key_rate_label, sensitivity_central_diff,
    validate_buckets_strictly_increasing,
};
use std::marker::PhantomData;
use std::sync::Arc;

/// Cashflow inputs an instrument exposes for z-spread CS01.
///
/// The flows are the **holder-view** cashflows the discounting pricer values
/// (e.g. coupons, fees, amortization and redemptions, with PIK and pre-anchor
/// flows already excluded), so `PV_z(0)` reproduces the model PV.
pub struct ZSpreadCs01Inputs {
    /// Date the PV is anchored to (settlement date for term loans, valuation
    /// date for revolvers). Discount factors and z-spread year fractions are
    /// measured from here, matching the discounting pricer.
    pub settlement: Date,
    /// Discount curve the spread is layered on top of.
    pub discount_curve_id: CurveId,
    /// The instrument's quote compounding of the z-spread shift (never derived
    /// from the payment frequency).
    pub compounding: finstack_quant_core::math::Compounding,
    /// Holder-view cashflows `(date, amount)` the pricer discounts.
    pub flows: Vec<(Date, Money)>,
}

/// Instruments whose CS01 is computed via a z-spread (parallel discount-curve
/// spread) bump because their pricer discounts on a single curve.
pub trait ZSpreadCs01 {
    /// Explicit quoted z-spread, in decimal units, used directly as the risk anchor.
    fn z_spread_cs01_quoted_spread(&self) -> Option<f64> {
        None
    }

    /// Label identifying the instrument in conflict diagnostics.
    fn z_spread_cs01_conflict_label(&self) -> &str {
        "instrument"
    }

    /// Build the holder-view cashflow inputs for the z-spread bump.
    fn z_spread_cs01_inputs(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<ZSpreadCs01Inputs>;

    /// Quoted dirty price (settlement, currency units) used to anchor the
    /// spread solve. Returns `None` to anchor the sensitivity at the model PV
    /// (`z* = 0`).
    fn z_spread_cs01_quoted_dirty(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Option<f64>> {
        Ok(None)
    }
}

/// Precomputed `(year_fraction, base_df, amount)` for each future cashflow,
/// measured from the settlement anchor on the discount curve.
type CachedFlow = (f64, f64, f64);

/// Build the cached future-and-settlement-day flow tuples for repeated z-spread
/// repricing. Zero-time rows require a base discount factor of `1.0` and have
/// zero spread sensitivity (Record 10 §5).
fn cache_flows(
    inputs: &ZSpreadCs01Inputs,
    disc: &finstack_quant_core::market_data::term_structures::DiscountCurve,
) -> finstack_quant_core::Result<Vec<CachedFlow>> {
    inputs
        .flows
        .iter()
        .filter(|(d, _)| *d >= inputs.settlement)
        .map(|(d, amt)| -> finstack_quant_core::Result<CachedFlow> {
            let t = disc.time_between_dates(inputs.settlement, *d)?;
            let df = disc.df_between_dates(inputs.settlement, *d)?;
            if *d == inputs.settlement && (df - 1.0).abs() > 1e-12 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "z-spread settlement-day cashflow requires base DF == 1.0, got {df}"
                )));
            }
            Ok((t, df, amt.amount()))
        })
        .collect()
}

/// Present value of cached flows with a uniform spread `z` (decimal) applied to
/// every flow.
fn price_at_spread(
    cached: &[CachedFlow],
    z: f64,
    compounding: finstack_quant_core::math::Compounding,
) -> finstack_quant_core::Result<f64> {
    let mut pv = NeumaierAccumulator::new();
    for (t, df_base, amt) in cached {
        let df_z = compounding.spread_discount_factor(*df_base, *t, z)?;
        pv.add(amt * df_z)?;
    }
    pv.get_total()
}

/// Central PV difference for one bucket, visiting only its assigned flows.
fn bucket_pv_difference(
    cached: &[CachedFlow],
    base_z: f64,
    bumped: &[usize],
    dz: f64,
    compounding: finstack_quant_core::math::Compounding,
) -> finstack_quant_core::Result<f64> {
    let mut pv = NeumaierAccumulator::new();
    for &i in bumped {
        let (t, df_base, amt) = cached[i];
        let up = compounding.spread_discount_factor(df_base, t, base_z + dz)?;
        let down = compounding.spread_discount_factor(df_base, t, base_z - dz)?;
        pv.add(amt * (up - down))?;
    }
    pv.get_total()
}

/// Solve the anchor spread `z*` so that `PV_z(z*)` matches `target` (a quoted
/// dirty price). Invalid quotes and failed solves are returned to the caller.
fn solve_anchor_spread(
    cached: &[CachedFlow],
    compounding: finstack_quant_core::math::Compounding,
    target: f64,
) -> finstack_quant_core::Result<f64> {
    if !target.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "z-spread anchor target must be finite".into(),
        ));
    }
    let objective = |z: f64| price_at_spread(cached, z, compounding).map(|pv| pv - target);
    let solver = BrentSolver::new(1e-10, 100)?;
    let spread = solver.solve(objective, 0.0, -0.99, 5.0, 0.05, 10)?;
    let pv = price_at_spread(cached, spread, compounding)?;
    if !pv.is_finite() || (pv - target).abs() > target.abs().max(1.0) * 1e-8 {
        return Err(finstack_quant_core::Error::Validation(
            "z-spread anchor solve did not reproduce the quoted dirty price".into(),
        ));
    }
    Ok(spread)
}

/// Resolve the anchor spread for an instrument: error on conflicting explicit
/// spread and dirty quote anchors, solve to the quoted dirty price when
/// present, else `0.0` (model PV).
fn anchor_spread<I: ZSpreadCs01>(
    instrument: &I,
    curves: &MarketContext,
    as_of: Date,
    cached: &[CachedFlow],
    compounding: finstack_quant_core::math::Compounding,
) -> finstack_quant_core::Result<f64> {
    let explicit_spread = instrument.z_spread_cs01_quoted_spread();
    let quoted_dirty = instrument.z_spread_cs01_quoted_dirty(curves, as_of)?;
    match (explicit_spread, quoted_dirty) {
        (Some(_), Some(_)) => Err(finstack_quant_core::Error::Validation(format!(
            "Instrument '{}' supplies conflicting z-spread and dirty-price quote anchors",
            instrument.z_spread_cs01_conflict_label()
        ))),
        (Some(spread), None) => Ok(spread),
        (None, Some(target)) => solve_anchor_spread(cached, compounding, target),
        (None, None) => Ok(0.0),
    }
}

/// Resolve the z-spread implied by an instrument's quoted price.
///
/// # Arguments
///
/// * `instrument` - Instrument implementing [`ZSpreadCs01`].
/// * `context` - Metric context supplying market curves and valuation date.
pub fn quoted_z_spread<I>(
    instrument: &I,
    context: &MetricContext,
) -> finstack_quant_core::Result<Option<f64>>
where
    I: Instrument + ZSpreadCs01,
{
    let curves = context.curves.as_ref();
    let Some(target) = instrument.z_spread_cs01_quoted_dirty(curves, context.as_of)? else {
        return Ok(None);
    };
    let inputs = instrument.z_spread_cs01_inputs(curves, context.as_of)?;
    let disc = curves.get_discount(inputs.discount_curve_id.as_str())?;
    let cached = cache_flows(&inputs, disc.as_ref())?;
    Ok(Some(solve_anchor_spread(
        &cached,
        inputs.compounding,
        target,
    )?))
}

/// Assign each cached flow to a key-rate bucket by its year fraction.
///
/// A flow at time `t` is assigned to the first bucket boundary `>= t`, or the
/// final bucket when `t` exceeds the grid. Every flow lands in exactly one
/// bucket, so the per-bucket CS01s sum to the parallel CS01.
fn assign_buckets(cached: &[CachedFlow], buckets: &[f64]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); buckets.len()];
    if buckets.is_empty() {
        return groups;
    }
    for (i, (t, _, _)) in cached.iter().enumerate() {
        let idx = buckets
            .iter()
            .position(|b| *b >= *t)
            .unwrap_or(buckets.len() - 1);
        groups[idx].push(i);
    }
    groups
}

/// Resolve whether the instrument declares a credit (hazard) curve.
fn has_credit_curve<I: Instrument>(instrument: &I) -> finstack_quant_core::Result<bool> {
    Ok(!instrument
        .market_dependencies()?
        .curves
        .credit_curves
        .is_empty())
}

// Parallel z-spread CS01

/// Parallel CS01 via a z-spread bump for discounting-priced instruments.
///
/// When `delegate_to_hazard_when_credit_curve` is set and the instrument
/// declares a credit curve, this delegates to [`GenericParallelCs01`] (the
/// canonical hazard-rebootstrap CS01) — used by revolving credit, whose pricer
/// consumes the hazard curve when one is present. Otherwise CS01 is the
/// z-spread bump, keyed `cs01::<instrument_id>`.
pub struct ZSpreadParallelCs01<I> {
    delegate_to_hazard_when_credit_curve: bool,
    _phantom: PhantomData<I>,
}

impl<I> ZSpreadParallelCs01<I> {
    /// Z-spread CS01 only; never delegates to a hazard-curve calculator.
    pub fn z_spread_only() -> Self {
        Self {
            delegate_to_hazard_when_credit_curve: false,
            _phantom: PhantomData,
        }
    }

    /// Delegate to the canonical hazard CS01 when a credit curve is present,
    /// falling back to the z-spread bump otherwise (e.g. revolving credit).
    pub fn hazard_when_credit_curve() -> Self {
        Self {
            delegate_to_hazard_when_credit_curve: true,
            _phantom: PhantomData,
        }
    }
}

impl<I> MetricCalculator for ZSpreadParallelCs01<I>
where
    I: Instrument + ZSpreadCs01 + 'static,
{
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let inst_arc = Arc::clone(&context.instrument);
        let instrument = inst_arc.as_any().downcast_ref::<I>().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "metric context instrument has an unexpected type".to_string(),
            )
        })?;

        if self.delegate_to_hazard_when_credit_curve && has_credit_curve(instrument)? {
            return GenericParallelCs01.calculate(context);
        }

        let curves = Arc::clone(&context.curves);
        let inputs = instrument.z_spread_cs01_inputs(curves.as_ref(), context.as_of)?;
        let disc = curves.get_discount(inputs.discount_curve_id.as_str())?;
        let cached = cache_flows(&inputs, disc.as_ref())?;

        let bump_bp = bump_config::resolve(context)?.credit_spread_bump_bp;

        let inst_id = instrument.id();
        let cs01 = if cached.is_empty() {
            0.0
        } else {
            let base_z = anchor_spread(
                instrument,
                curves.as_ref(),
                context.as_of,
                &cached,
                inputs.compounding,
            )?;
            let dz = bump_bp * 1e-4;
            let pv_up = price_at_spread(&cached, base_z + dz, inputs.compounding)?;
            let pv_down = price_at_spread(&cached, base_z - dz, inputs.compounding)?;
            sensitivity_central_diff(pv_up, pv_down, bump_bp)?
        };

        context
            .computed
            .insert(MetricId::composite(&MetricId::Cs01, &[inst_id]), cs01);
        Ok(cs01)
    }
}

// Bucketed (key-rate) z-spread CS01

/// Key-rate CS01 via per-tenor z-spread bumps for discounting-priced
/// instruments.
///
/// Bumps the z-spread one tenor bucket at a time and stores a per-bucket series
/// `bucketed_cs01::<instrument_id>::<tenor>` whose sum reconciles to the
/// parallel z-spread CS01. Delegates to [`GenericBucketedCs01`] when configured
/// and a credit curve is present (revolving credit).
pub struct ZSpreadBucketedCs01<I> {
    delegate_to_hazard_when_credit_curve: bool,
    _phantom: PhantomData<I>,
}

impl<I> ZSpreadBucketedCs01<I> {
    /// Z-spread bucketed CS01 only; never delegates to a hazard-curve calculator.
    pub fn z_spread_only() -> Self {
        Self {
            delegate_to_hazard_when_credit_curve: false,
            _phantom: PhantomData,
        }
    }

    /// Delegate to the canonical hazard bucketed CS01 when a credit curve is
    /// present, falling back to the z-spread bump otherwise (revolving credit).
    pub fn hazard_when_credit_curve() -> Self {
        Self {
            delegate_to_hazard_when_credit_curve: true,
            _phantom: PhantomData,
        }
    }
}

impl<I> MetricCalculator for ZSpreadBucketedCs01<I>
where
    I: Instrument + ZSpreadCs01 + 'static,
{
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let inst_arc = Arc::clone(&context.instrument);
        let instrument = inst_arc.as_any().downcast_ref::<I>().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "metric context instrument has an unexpected type".to_string(),
            )
        })?;

        if self.delegate_to_hazard_when_credit_curve && has_credit_curve(instrument)? {
            return GenericBucketedCs01.calculate(context);
        }

        let curves = Arc::clone(&context.curves);
        let inputs = instrument.z_spread_cs01_inputs(curves.as_ref(), context.as_of)?;
        let disc = curves.get_discount(inputs.discount_curve_id.as_str())?;
        let cached = cache_flows(&inputs, disc.as_ref())?;

        let defaults = bump_config::resolve(context)?;
        let buckets = defaults.cs01_buckets_years;
        let bump_bp = defaults.credit_spread_bump_bp;
        validate_buckets_strictly_increasing(&buckets)?;

        let inst_id = instrument.id();
        let series_id = MetricId::composite(&MetricId::BucketedCs01, &[inst_id]);

        if cached.is_empty() {
            let zero_series: Vec<(std::borrow::Cow<'static, str>, f64)> = buckets
                .iter()
                .map(|&b| (std::borrow::Cow::Owned(format_key_rate_label(b)), 0.0))
                .collect();
            context.store_bucketed_series(series_id, zero_series);
            return Ok(0.0);
        }

        let base_z = anchor_spread(
            instrument,
            curves.as_ref(),
            context.as_of,
            &cached,
            inputs.compounding,
        )?;
        let dz = bump_bp * 1e-4;
        let groups = assign_buckets(&cached, &buckets);

        let mut series: Vec<(std::borrow::Cow<'static, str>, f64)> =
            Vec::with_capacity(buckets.len());
        let mut total = NeumaierAccumulator::new();
        for (b, group) in groups.iter().enumerate() {
            let label = std::borrow::Cow::Owned(format_key_rate_label(buckets[b]));
            let cs01 = if group.is_empty() {
                0.0
            } else {
                let difference =
                    bucket_pv_difference(&cached, base_z, group, dz, inputs.compounding)?;
                sensitivity_central_diff(difference, 0.0, bump_bp)?
            };
            series.push((label, cs01));
            total.add(cs01)?;
        }

        context.store_bucketed_series(series_id, series);
        total.get_total()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `PV_z(0)` equals the undiscounted-by-spread base PV (`Σ amt · df_base`).
    #[test]
    fn price_at_spread_zero_matches_base_pv() {
        let cached = vec![(0.5, 0.98, 100.0), (2.0, 0.92, 100.0), (5.0, 0.80, 1000.0)];
        let base = 990.0; // Cash amounts at the three specified factors, in USD.
        let pv = price_at_spread(
            &cached,
            0.0,
            finstack_quant_core::math::Compounding::QUARTERLY,
        )
        .unwrap();
        assert!((pv - base).abs() < 1e-9, "pv={pv} base={base}");
    }

    /// PV is strictly decreasing in the spread for positive cashflows.
    #[test]
    fn price_at_spread_decreases_with_spread() {
        let cached = vec![(1.0, 0.97, 50.0), (3.0, 0.90, 1050.0)];
        let lo = price_at_spread(
            &cached,
            0.0,
            finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN),
        )
        .unwrap();
        let hi = price_at_spread(
            &cached,
            0.01,
            finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN),
        )
        .unwrap();
        assert!(hi < lo, "widening spread must reduce PV: lo={lo} hi={hi}");
    }

    /// Independent annual-compounded DCF at a 123 bp spread.
    #[test]
    fn solve_anchor_spread_matches_fixed_quote() {
        let cached = vec![(1.0, 0.97, 50.0), (2.0, 0.94, 50.0), (3.0, 0.90, 1050.0)];
        let m = finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN);
        let z_true = 0.0123;
        let target = 1_005.943_910_947_496_5;
        assert!((price_at_spread(&cached, z_true, m).unwrap() - target).abs() < 1e-9);
        let z = solve_anchor_spread(&cached, m, target).unwrap();
        assert!((z - z_true).abs() < 1e-8, "z={z} z_true={z_true}");
    }

    #[test]
    fn solve_anchor_spread_rejects_impossible_and_nonfinite_quotes() {
        let cached = [(1.0, 0.97, 50.0), (3.0, 0.90, 1050.0)];
        for target in [-100.0, f64::NAN, f64::INFINITY] {
            assert!(
                solve_anchor_spread(
                    &cached,
                    finstack_quant_core::math::Compounding::Periodic(std::num::NonZeroU32::MIN),
                    target
                )
                .is_err()
            );
        }
    }

    /// Every flow is assigned to exactly one bucket (first boundary >= t, else
    /// the final bucket).
    #[test]
    fn assign_buckets_partitions_all_flows() {
        let cached = vec![
            (0.2, 1.0, 1.0),
            (1.0, 1.0, 1.0),
            (4.0, 1.0, 1.0),
            (40.0, 1.0, 1.0),
        ];
        let buckets = vec![0.25, 0.5, 1.0, 5.0, 30.0];
        let groups = assign_buckets(&cached, &buckets);
        assert_eq!(groups[0], vec![0]); // 0.2 -> 0.25
        assert_eq!(groups[2], vec![1]); // 1.0 -> 1.0
        assert_eq!(groups[3], vec![2]); // 4.0 -> 5.0
        assert_eq!(groups[4], vec![3]); // 40.0 -> last
        assert!(groups[1].is_empty());
        assert_eq!(groups.len(), 5);
    }

    /// Offline DCF on a monthly USD 100 annuity plus USD 1,000 final
    /// principal, 4% continuous base and a quarterly 500 bp spread.
    /// The references are unscaled differences in USD for +/- 1 bp.
    #[test]
    fn bucketed_bumps_match_monthly_annuity_reference() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use time::macros::date;

        let curve =
            DiscountCurve::flat("USD", date!(2025 - 01 - 01), 0.04, DayCount::Act365F).unwrap();
        let monthly = finstack_quant_core::math::time_grid::TimeGrid::uniform(30.0, 360)
            .expect("monthly grid");
        let mut cached: Vec<_> = monthly.get_times()[1..360]
            .iter()
            .map(|&time| (time, curve.df(time).expect("monthly factor"), 100.0))
            .collect();
        cached.push((30.0, curve.df(30.0).expect("maturity factor"), 1100.0));
        let groups = assign_buckets(&cached, &[0.01, 1.0, 3.0, 10.0, 30.0]);
        let m = finstack_quant_core::math::Compounding::QUARTERLY;
        for (spread, expected) in [
            (0.0501, 12_538.111_757_208_873),
            (0.0499, 12_560.569_984_989_783),
        ] {
            let actual = price_at_spread(&cached, spread, m).unwrap();
            assert!((actual - expected).abs() < 1e-9, "{spread} {actual}");
        }
        let expected = [
            0.0,
            -0.119_525_361_692,
            -0.788_258_201_410,
            -5.757_292_653_055,
            -15.793_151_564_752,
        ];
        assert_eq!(groups.len(), expected.len());
        for (group, reference) in groups.iter().zip(expected) {
            let actual = bucket_pv_difference(&cached, 0.05, group, 1e-4, m).unwrap();
            assert!((actual - reference).abs() < 1e-9, "{actual} != {reference}");
        }
    }
}
