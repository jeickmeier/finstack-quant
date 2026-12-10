use finstack_quant_calibration::quotes::CdsQuote;
use finstack_quant_calibration::recalibration::hazard_pillar_par_spreads;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::diff::{
    HazardDiffQuery, HazardDiffScale, RateDiffScale, ZeroRateDiffParams,
    measure_hazard_intensity_diff, measure_price_scalar_diff, measure_unitless_scalar_diff,
    zero_rate_difference,
};
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::math::stats;
use finstack_quant_core::types::CurveId;

#[inline]
fn exact_f64_eq(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || ((a.to_bits() << 1) == 0 && (b.to_bits() << 1) == 0)
}
use finstack_quant_core::{Error, FxHashMap, Result};
use finstack_quant_valuations::metrics::{MetricId, parse_key_rate_label};
use finstack_quant_valuations::recalibration::RecalibrationProvider;

/// Diagnostic tenor grid (in years) shared by aggregate rolling-horizon attribution shift helpers.
pub(crate) const DIAGNOSTIC_RATE_TENORS_YEARS: [f64; 9] =
    [0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 30.0];

/// Explicit rate-curve family preventing silent discount/forward registry fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RateCurveFamily {
    /// Discount-factor curve measured via continuously compounded zero rates.
    Discount,
    /// Projection-factor curve measured via continuously compounded zero rates.
    Forward,
}

/// Extract every supplied key-rate coordinate for the declared curves.
///
/// # Arguments
///
/// * `measures` - Flattened sensitivity metrics from the opening valuation.
/// * `curve_ids` - Complete declared curve set for this factor family.
/// * `metric_prefix` - Canonical per-tenor sensitivity metric identifier.
///
/// A nonempty bucketed family must cover every declared curve. Invalid labels,
/// duplicate coordinates and missing curves are errors, never partial success.
pub(crate) fn extract_keyrate_per_curve(
    measures: &indexmap::IndexMap<MetricId, f64>,
    curve_ids: &[CurveId],
    metric_prefix: &str,
) -> Result<FxHashMap<CurveId, Vec<(f64, f64)>>> {
    let mut result = FxHashMap::default();
    for curve_id in curve_ids {
        let prefix = format!("{metric_prefix}::{curve_id}::");
        let mut buckets = measures
            .iter()
            .filter_map(|(key, sensitivity)| {
                key.as_str()
                    .strip_prefix(&prefix)
                    .map(|label| parse_key_rate_label(label).map(|tenor| (tenor, *sensitivity)))
            })
            .collect::<Result<Vec<_>>>()?;
        buckets.sort_by(|left, right| left.0.total_cmp(&right.0));
        if buckets.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(Error::Validation(format!(
                "{metric_prefix} for '{curve_id}' contains duplicate year coordinates"
            )));
        }
        if !buckets.is_empty() {
            result.insert(curve_id.clone(), buckets);
        }
    }
    validate_curve_coverage(&result, curve_ids, metric_prefix)?;
    Ok(result)
}

fn validate_curve_coverage<T>(
    buckets: &FxHashMap<CurveId, T>,
    curve_ids: &[CurveId],
    metric_prefix: &str,
) -> Result<()> {
    if !buckets.is_empty() {
        for curve_id in curve_ids {
            if !buckets.contains_key(curve_id) {
                return Err(Error::Validation(format!(
                    "{metric_prefix} is incomplete: declared curve '{curve_id}' has no buckets"
                )));
            }
        }
    }
    Ok(())
}

/// Where the linear methods measure credit moves: D3 applied to credit.
///
/// A hazard curve's move is measured at each opening calibration pillar as
/// the par spread of that dated contract on the closing market less its par
/// spread on the opening market rolled to `as_of`
/// ([`hazard_pillar_par_spreads`]). Both sides price the same contracts on
/// the same date, so a curve that only rolls shows no move and a window across
/// a CDS maturity roll still pairs every pillar. A pillar that matures inside
/// the window has no move. A risky discount curve's move is its zero-rate
/// change from the rolled opening curve.
#[derive(Clone, Copy)]
pub(crate) struct CreditMoveBasis<'a> {
    /// Opening market; its hazard curves carry the calibration recipes.
    pub(crate) opening: &'a MarketContext,
    /// The opening market rolled to `as_of`.
    pub(crate) rolled: &'a MarketContext,
    /// Closing market.
    pub(crate) closing: &'a MarketContext,
    /// Closing date the contracts are priced on.
    pub(crate) as_of: finstack_quant_core::dates::Date,
}

/// One opening calibration pillar and its measured par-spread move.
pub(crate) struct PillarMove {
    pub(crate) pillar_date: finstack_quant_core::dates::Date,
    pub(crate) pillar_time: f64,
    /// `None` when the pillar matures on or before the closing date.
    pub(crate) move_bp: Option<f64>,
}

impl CreditMoveBasis<'_> {
    /// Par-spread move at every opening pillar of hazard curve `curve_id`.
    pub(crate) fn hazard_pillar_moves(&self, curve_id: &str) -> Result<Vec<PillarMove>> {
        let opening = self.opening.get_hazard(curve_id)?;
        let recipe = opening.hazard_calibration().ok_or_else(|| {
            Error::Validation(format!(
                "credit move for '{curve_id}' requires the opening curve's calibration recipe"
            ))
        })?;
        let rolled = hazard_pillar_par_spreads(&opening, self.rolled, self.as_of)?;
        let closing = hazard_pillar_par_spreads(&opening, self.closing, self.as_of)?;
        recipe
            .spread_risk_inputs()
            .iter()
            .zip(rolled.into_iter().zip(closing))
            .map(|(input, spreads)| {
                let move_bp = match spreads {
                    (Some(rolled), Some(closing)) => {
                        let movement = closing - rolled;
                        if !movement.is_finite() {
                            return Err(Error::Validation(format!(
                                "credit par-spread move for '{curve_id}' is not finite"
                            )));
                        }
                        Some(movement)
                    }
                    _ => None,
                };
                Ok(PillarMove {
                    pillar_date: input.pillar_date,
                    pillar_time: input.pillar_time,
                    move_bp,
                })
            })
            .collect()
    }
}

/// One credit sensitivity paired with its observed, unit-consistent move.
pub(crate) struct CreditKeyRateBucket {
    pub(crate) tenor_years: f64,
    pub(crate) sensitivity: f64,
    pub(crate) move_bp: f64,
    /// Exact opening replay index; absent for caller-supplied curve-coordinate risk.
    pub(crate) quote_index: Option<usize>,
}

/// Pair every credit bucket with its move on `basis`.
///
/// A quote-space bucket (`bucketed_cs01` over a recipe's spread-risk quotes)
/// is paired by its pillar date with the opening pillar's par-spread move; a
/// pillar matured inside the window has zero move. Caller-supplied
/// curve-coordinate buckets use the per-tenor move of their curve family.
///
/// # Arguments
///
/// * `measures` - Quote-space CS01 metrics, in currency per basis point,
///   measured on `sensitivity_market`.
/// * `curve_ids` - Complete declared credit curve set.
/// * `sensitivity_market` - Market the metrics were measured on: the opening
///   market (metrics-based) or the horizon market whose curves were requoted
///   at T₁ (Taylor). Its recipes define the buckets.
/// * `basis` - Where the moves are measured.
/// * `provider` - Calibration provider resolving the replay buckets.
pub(crate) fn extract_credit_keyrates(
    measures: &indexmap::IndexMap<MetricId, f64>,
    curve_ids: &[CurveId],
    sensitivity_market: &MarketContext,
    basis: &CreditMoveBasis<'_>,
    provider: &dyn RecalibrationProvider,
) -> Result<FxHashMap<CurveId, Vec<CreditKeyRateBucket>>> {
    let mut result = FxHashMap::default();
    for curve_id in curve_ids {
        let prefix = format!("bucketed_cs01::{curve_id}::");
        let supplied: indexmap::IndexMap<_, _> = measures
            .iter()
            .filter_map(|(key, value)| {
                key.as_str()
                    .strip_prefix(&prefix)
                    .map(|label| (label, *value))
            })
            .collect();
        if supplied.is_empty() {
            continue;
        }
        let hazard = sensitivity_market
            .get_hazard(curve_id.as_str())
            .ok()
            .filter(|curve| curve.hazard_calibration().is_some());
        let buckets = if let Some(hazard) = hazard {
            let replay_buckets = provider.hazard_spread_risk_buckets(&hazard)?;
            if supplied.len() != replay_buckets.len() {
                return Err(Error::Validation(format!(
                    "bucketed_cs01 for '{curve_id}' has {} buckets but the replay contract requires {}",
                    supplied.len(),
                    replay_buckets.len()
                )));
            }
            let moves = basis.hazard_pillar_moves(curve_id.as_str())?;
            replay_buckets
                .iter()
                .map(|bucket| {
                    let label = bucket.get_metric_label(&replay_buckets);
                    let sensitivity = supplied.get(label.as_str()).copied().ok_or_else(|| {
                        Error::Validation(format!(
                            "bucketed_cs01 for '{curve_id}' is missing exact replay bucket '{label}'"
                        ))
                    })?;
                    let pillar = moves
                        .iter()
                        .find(|pillar| pillar.pillar_date == bucket.pillar_date)
                        .ok_or_else(|| {
                            Error::Validation(format!(
                                "bucketed_cs01 for '{curve_id}' pillar {} is not an opening \
                                 calibration pillar",
                                bucket.pillar_date
                            ))
                        })?;
                    Ok(CreditKeyRateBucket {
                        tenor_years: bucket.pillar_time,
                        sensitivity,
                        move_bp: pillar.move_bp.unwrap_or(0.0),
                        quote_index: Some(bucket.quote_index),
                    })
                })
                .collect::<Result<Vec<_>>>()?
        } else {
            // Caller-supplied curve-coordinate CS01 uses the same per-tenor
            // par-spread/zero-rate measurement as its declared curve family.
            let numeric = extract_keyrate_per_curve(
                measures,
                std::slice::from_ref(curve_id),
                "bucketed_cs01",
            )?;
            let coordinates = numeric
                .get(curve_id)
                .ok_or_else(|| Error::Internal("missing credit coordinates".into()))?;
            let tenors: Vec<_> = coordinates.iter().map(|(tenor, _)| *tenor).collect();
            let moves = measure_per_tenor_credit_curve_shift_bp(curve_id.as_str(), basis, &tenors)?;
            coordinates
                .iter()
                .zip(moves)
                .map(|((tenor, sensitivity), move_bp)| CreditKeyRateBucket {
                    tenor_years: *tenor,
                    sensitivity: *sensitivity,
                    move_bp,
                    quote_index: None,
                })
                .collect()
        };
        result.insert(curve_id.clone(), buckets);
    }
    validate_curve_coverage(&result, curve_ids, "bucketed_cs01")?;
    Ok(result)
}

/// Pair direct-intensity hazard sensitivity buckets (`bucketed_hazard01`) with native
/// [`measure_hazard_intensity_diff`] shifts in intensity basis points.
///
/// # Arguments
///
/// * `measures` - Opening sensitivity map containing optional `bucketed_hazard01::<curve>::<tenor>` entries.
/// * `curve_ids` - Complete declared credit curve set.
/// * `market_t0` - Earlier market snapshot.
/// * `market_t1` - Later market snapshot.
pub(crate) fn extract_hazard_intensity_keyrates(
    measures: &indexmap::IndexMap<MetricId, f64>,
    curve_ids: &[CurveId],
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> Result<FxHashMap<CurveId, Vec<CreditKeyRateBucket>>> {
    let per_curve = extract_keyrate_per_curve(measures, curve_ids, "bucketed_hazard01")?;
    let mut result = FxHashMap::default();
    for (curve_id, coordinates) in per_curve {
        let opening = market_t0.get_hazard(curve_id.as_str())?;
        let closing = market_t1.get_hazard(curve_id.as_str())?;
        if !coordinates
            .iter()
            .map(|&(tenor, _)| tenor)
            .eq(opening.knots().iter().copied())
        {
            return Err(Error::Validation(format!(
                "bucketed_hazard01 for '{curve_id}' must cover every exact opening intensity parameter"
            )));
        }
        let source_knots = matched_hazard_source_knots(&opening, &closing)?;
        let live_source_knots = &source_knots[source_knots.len() - opening.len()..];
        let diff = measure_hazard_intensity_diff(
            &HazardDiffQuery::new(
                curve_id.as_str(),
                live_source_knots,
                HazardDiffScale::IntensityBp,
            ),
            market_t0,
            market_t1,
        )?;
        let buckets = coordinates
            .into_iter()
            .zip(diff.into_rows())
            .map(|((tenor_years, sensitivity), row)| CreditKeyRateBucket {
                tenor_years,
                sensitivity,
                move_bp: row.diff,
                quote_index: None,
            })
            .collect();
        result.insert(curve_id, buckets);
    }
    Ok(result)
}

/// Match parameter identities before measuring either bucket or parallel risk.
fn matched_hazard_source_knots(opening: &HazardCurve, closing: &HazardCurve) -> Result<Vec<f64>> {
    let knots: Vec<_> = opening.iter_source_knots().map(|(t, _)| t).collect();
    if !knots
        .iter()
        .copied()
        .eq(closing.iter_source_knots().map(|(t, _)| t))
    {
        return Err(Error::Validation(format!(
            "Hazard01 for '{}' requires matching original intensity parameter grids",
            opening.id()
        )));
    }
    Ok(knots)
}

/// Measure one additive intensity shift across all declared source parameters.
///
/// # Arguments
/// * `curve_ids` - Complete credit source scope of the parallel Hazard01 metric.
/// * `market_t0` - Opening market snapshot supplying the intensity parameters.
/// * `market_t1` - Closing market snapshot on the same grids and source clocks.
pub(super) fn measure_parallel_hazard_shift_bp(
    curve_ids: &[CurveId],
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> Result<f64> {
    let mut levels = Vec::new();
    for id in curve_ids {
        let opening = market_t0.get_hazard(id.as_str())?;
        let closing = market_t1.get_hazard(id.as_str())?;
        let times = matched_hazard_source_knots(&opening, &closing)?;
        let diffs = measure_hazard_intensity_diff(
            &HazardDiffQuery::new(id.as_str(), &times, HazardDiffScale::Decimal),
            market_t0,
            market_t1,
        )?;
        for (((_, open), (_, close)), row) in opening
            .iter_source_knots()
            .zip(closing.iter_source_knots())
            .zip(diffs.rows())
        {
            levels.push((open, close, row.diff));
        }
    }
    let &(first_open, first_close, first_shift) = levels.first().ok_or_else(|| {
        Error::Validation("Hazard01 requires at least one declared intensity parameter".into())
    })?;
    // FastTwoSum recovers the residual of close - open. Its larger-magnitude
    // operand goes first. Equal rounded shifts alone can hide distinct closes
    // when a large opening intensity drops to almost zero.
    let residual = |open: f64, close: f64, shift: f64| {
        if open > close {
            close - (open + shift)
        } else {
            (close - shift) - open
        }
    };
    let first_residual = residual(first_open, first_close, first_shift);
    let shift = if levels.iter().all(|&(open, close, delta)| {
        exact_f64_eq(delta, first_shift)
            && exact_f64_eq(residual(open, close, delta), first_residual)
    }) {
        first_shift
    } else {
        // A common shock can round to different observed differences at different
        // levels. Verify one amplitude by replaying binary64 addition at every
        // parameter. Include each outer neighbor of the rounded subtractions.
        let mut low = levels
            .iter()
            .map(|&(_, _, d)| d)
            .fold(first_shift, f64::min)
            .next_down()
            .max(-f64::MAX);
        let mut high = levels
            .iter()
            .map(|&(_, _, d)| d)
            .fold(first_shift, f64::max)
            .next_up()
            .min(f64::MAX);
        let mut common = None;
        while low <= high {
            let candidate = low.midpoint(high);
            let below = levels.iter().any(|&(a, b, _)| a + candidate < b);
            let above = levels.iter().any(|&(a, b, _)| a + candidate > b);
            if !below && !above {
                common = Some(candidate);
                break;
            }
            if below && above {
                break;
            }
            if below {
                low = candidate.next_up();
            } else {
                high = candidate.next_down();
            }
        }
        common.ok_or_else(|| {
            Error::Validation(
                "Hazard01 requires one parallel intensity move across all parameters and curves"
                    .into(),
            )
        })?
    };
    let bp = shift * 10_000.0;
    if !bp.is_finite() {
        return Err(Error::Validation(
            "parallel Hazard01 movement exceeds the basis-point range".into(),
        ));
    }
    Ok(bp)
}

/// Measure the per-tenor discount-curve zero-rate shift (in basis points) at
/// the supplied tenors strictly from [`MarketContext::get_discount`].
///
/// # Arguments
///
/// * `curve_id` - Discount curve identifier in both market snapshots.
/// * `market_t0` - Earlier market snapshot.
/// * `market_t1` - Later market snapshot.
/// * `tenors` - Non-empty slice of strictly positive tenor coordinates in years.
pub(crate) fn measure_discount_curve_tenor_shifts_bp(
    curve_id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    tenors: &[f64],
) -> Result<Vec<f64>> {
    if tenors.is_empty() {
        return Err(Error::Validation(
            "discount curve tenor shift measurement requires at least one tenor".to_string(),
        ));
    }
    let curve_t0 = market_t0.get_discount(curve_id)?;
    let curve_t1 = market_t1.get_discount(curve_id)?;
    factor_zero_rate_shifts_bp(tenors, |t| curve_t0.df(t), |t| curve_t1.df(t))
}

/// Continuously compounded zero-rate shift (bp) between two factor curves at each tenor.
fn factor_zero_rate_shifts_bp(
    tenors: &[f64],
    df_t0: impl Fn(f64) -> Result<f64>,
    df_t1: impl Fn(f64) -> Result<f64>,
) -> Result<Vec<f64>> {
    tenors
        .iter()
        .map(|&t| {
            zero_rate_difference(ZeroRateDiffParams {
                d0_anchor: 1.0,
                d0_maturity: df_t0(t)?,
                d1_anchor: 1.0,
                d1_maturity: df_t1(t)?,
                alpha: t,
                scale: RateDiffScale::BasisPoints,
            })
        })
        .collect()
}

/// Measure the signed mean discount-curve zero-rate shift (in bp) over [`DIAGNOSTIC_RATE_TENORS_YEARS`].
///
/// # Arguments
///
/// * `curve_id` - Discount curve identifier in both market snapshots.
/// * `market_t0` - Earlier market snapshot.
/// * `market_t1` - Later market snapshot.
pub(crate) fn measure_discount_curve_shift_bp(
    curve_id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> Result<f64> {
    let shifts = measure_discount_curve_tenor_shifts_bp(
        curve_id,
        market_t0,
        market_t1,
        &DIAGNOSTIC_RATE_TENORS_YEARS,
    )?;
    stats::mean(&shifts)?
        .ok_or_else(|| Error::Validation("discount curve shift produced an empty mean".to_string()))
}

/// Measure the per-tenor projection-factor zero-rate shift (in basis points)
/// strictly from [`MarketContext::get_forward`].
///
/// Uses the continuously compounded zero rate of the projection factor, the
/// same coordinate that forward-curve key-rate bumps shock.
///
/// # Arguments
///
/// * `curve_id` - Forward curve identifier in both market snapshots.
/// * `market_t0` - Earlier market snapshot.
/// * `market_t1` - Later market snapshot.
/// * `tenors` - Non-empty slice of strictly positive tenor coordinates in years.
pub(crate) fn measure_forward_curve_tenor_shifts_bp(
    curve_id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    tenors: &[f64],
) -> Result<Vec<f64>> {
    if tenors.is_empty() {
        return Err(Error::Validation(
            "forward curve tenor shift measurement requires at least one tenor".to_string(),
        ));
    }
    let curve_t0 = market_t0.get_forward(curve_id)?;
    let curve_t1 = market_t1.get_forward(curve_id)?;
    factor_zero_rate_shifts_bp(tenors, |t| curve_t0.df(t), |t| curve_t1.df(t))
}

/// Signed mean projection-factor zero-rate shift (bp) over [`DIAGNOSTIC_RATE_TENORS_YEARS`].
fn measure_forward_curve_shift_bp(
    curve_id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> Result<f64> {
    let shifts = measure_forward_curve_tenor_shifts_bp(
        curve_id,
        market_t0,
        market_t1,
        &DIAGNOSTIC_RATE_TENORS_YEARS,
    )?;
    stats::mean(&shifts)?
        .ok_or_else(|| Error::Validation("forward curve shift produced an empty mean".to_string()))
}

/// Per-tenor rate shift (bp) dispatched strictly on the declared [`RateCurveFamily`].
pub(super) fn measure_per_tenor_rate_shift(
    curve_id: &str,
    family: RateCurveFamily,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    tenors: &[f64],
) -> Result<Vec<f64>> {
    match family {
        RateCurveFamily::Discount => {
            measure_discount_curve_tenor_shifts_bp(curve_id, market_t0, market_t1, tenors)
        }
        RateCurveFamily::Forward => {
            measure_forward_curve_tenor_shifts_bp(curve_id, market_t0, market_t1, tenors)
        }
    }
}

/// Arithmetic mean of `shift(item)` over the items where it is `Some`.
///
/// # Arguments
///
/// * `items` - Curves, ids or other keys to sample.
/// * `shift` - Per-item shift; `None` excludes the item from the mean.
///
/// Returns `(mean, count)`; the mean is `None` when nothing contributed.
pub(super) fn average_over<T>(
    items: impl IntoIterator<Item = T>,
    mut shift: impl FnMut(T) -> Option<f64>,
) -> (Option<f64>, usize) {
    let values: Vec<f64> = items.into_iter().filter_map(&mut shift).collect();
    let count = values.len();
    let mean = stats::mean(&values).ok().flatten();
    (mean, count)
}

fn l1_mean(shifts: &[f64]) -> f64 {
    let abs_vals: Vec<f64> = shifts
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(f64::abs)
        .collect();
    stats::mean(&abs_vals).ok().flatten().unwrap_or(0.0)
}

/// Signed mean rate shift (bp) dispatched strictly on the declared [`RateCurveFamily`].
pub(super) fn measure_rate_curve_shift_bp(
    curve_id: &str,
    family: RateCurveFamily,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> Result<f64> {
    match family {
        RateCurveFamily::Discount => {
            measure_discount_curve_shift_bp(curve_id, market_t0, market_t1)
        }
        RateCurveFamily::Forward => measure_forward_curve_shift_bp(curve_id, market_t0, market_t1),
    }
}

/// L1-mean rate shift (bp) dispatched strictly on [`RateCurveFamily`] for twist diagnostics.
///
/// Returns `0.0` if either side's curve is missing or invalid.
pub(super) fn rate_curve_abs_shift_bp(
    curve_id: &str,
    family: RateCurveFamily,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> f64 {
    match family {
        RateCurveFamily::Discount => measure_discount_curve_tenor_shifts_bp(
            curve_id,
            market_t0,
            market_t1,
            &DIAGNOSTIC_RATE_TENORS_YEARS,
        ),
        RateCurveFamily::Forward => measure_forward_curve_tenor_shifts_bp(
            curve_id,
            market_t0,
            market_t1,
            &DIAGNOSTIC_RATE_TENORS_YEARS,
        ),
    }
    .map(|shifts| l1_mean(&shifts))
    .unwrap_or(0.0)
}

/// Extract matched quote-space delta tuples `(pillar_time, delta_bp)` from two calibrated hazard recipes.
fn extract_matched_quote_deltas(
    curve_id: &str,
    h0: &HazardCurve,
    h1: &HazardCurve,
) -> Result<Vec<(f64, f64)>> {
    let (Some(recipe0), Some(recipe1)) = (h0.hazard_calibration(), h1.hazard_calibration()) else {
        return Err(Error::Validation(format!(
            "credit par-spread diff for '{curve_id}' requires matched hazard calibration recipes on both snapshots"
        )));
    };
    let inputs0 = recipe0.spread_risk_inputs();
    let inputs1 = recipe1.spread_risk_inputs();
    if inputs0.is_empty() || inputs0.len() != inputs1.len() {
        return Err(Error::Validation(format!(
            "credit par-spread diff for '{curve_id}' requires aligned non-empty spread_risk_inputs across both snapshots"
        )));
    }
    let parsed1 = inputs1
        .iter()
        .map(|item| {
            serde_json::from_value::<CdsQuote>(item.quote.clone())
                .map(|q| (item.pillar_date, q))
                .map_err(|error| {
                    Error::Validation(format!(
                        "invalid closing spread-risk quote on '{curve_id}': {error}"
                    ))
                })
        })
        .collect::<Result<Vec<_>>>()?;

    let mut deltas = Vec::with_capacity(inputs0.len());
    for item0 in inputs0 {
        let q0: CdsQuote = serde_json::from_value(item0.quote.clone()).map_err(|error| {
            Error::Validation(format!(
                "invalid opening spread-risk quote on '{curve_id}': {error}"
            ))
        })?;
        let mut matches = parsed1.iter().filter(|(date1, q1)| {
            *date1 == item0.pillar_date && q1.id().as_str() == q0.id().as_str()
        });
        let Some((_, q1)) = matches.next() else {
            return Err(Error::Validation(format!(
                "credit par-spread diff for '{curve_id}' missing matching closing quote '{}' at {}",
                q0.id(),
                item0.pillar_date
            )));
        };
        if matches.next().is_some() {
            return Err(Error::Validation(format!(
                "credit par-spread diff for '{curve_id}' found ambiguous closing quote '{}'",
                q0.id()
            )));
        }
        let delta_bp = q1.coupon_bp() - q0.coupon_bp();
        if !delta_bp.is_finite() {
            return Err(Error::Validation(format!(
                "calibrated CDS spread delta overflowed for '{curve_id}'"
            )));
        }
        deltas.push((item0.pillar_time, delta_bp));
    }
    Ok(deltas)
}

/// Measure aggregate hazard par-spread move (bp) from matched calibration spread-risk inputs.
fn measure_hazard_par_spread_mean_bp(
    curve_id: &str,
    h0: &HazardCurve,
    h1: &HazardCurve,
) -> Result<f64> {
    let quote_deltas: Vec<f64> = extract_matched_quote_deltas(curve_id, h0, h1)?
        .into_iter()
        .map(|(_, delta_bp)| delta_bp)
        .collect();
    stats::mean(&quote_deltas)?
        .ok_or_else(|| Error::Validation("credit spread delta mean was empty".to_string()))
}

fn dispatch_credit_family<T>(
    curve_id: &str,
    basis: &CreditMoveBasis<'_>,
    on_hazard: impl FnOnce(Vec<PillarMove>) -> Result<T>,
    on_discount: impl FnOnce() -> Result<T>,
) -> Result<T> {
    match basis.opening.get_hazard(curve_id) {
        Ok(_) => {
            basis.closing.get_hazard(curve_id)?;
            on_hazard(basis.hazard_pillar_moves(curve_id)?)
        }
        Err(err) => {
            if basis.opening.get_discount(curve_id).is_ok() {
                on_discount()
            } else {
                Err(err)
            }
        }
    }
}

/// Measure per-tenor credit-curve moves (bp) on `basis`.
///
/// A hazard curve's `tenors` must be its opening calibration pillar times
/// (exactly); each takes that pillar's par-spread move, zero once matured. A
/// risky discount curve takes the zero-rate move from its rolled opening
/// curve at each tenor.
///
/// # Arguments
///
/// * `curve_id` - Credit curve identifier present as the same family (`HazardCurve` or risky `DiscountCurve`) in both snapshots.
/// * `basis` - Where the moves are measured.
/// * `tenors` - Non-empty slice of positive tenor coordinates in years.
pub(crate) fn measure_per_tenor_credit_curve_shift_bp(
    curve_id: &str,
    basis: &CreditMoveBasis<'_>,
    tenors: &[f64],
) -> Result<Vec<f64>> {
    if tenors.is_empty() {
        return Err(Error::Validation(
            "credit curve tenor shift measurement requires at least one tenor".to_string(),
        ));
    }
    dispatch_credit_family(
        curve_id,
        basis,
        |pillars| {
            tenors
                .iter()
                .map(|&t| {
                    let mut matching = pillars
                        .iter()
                        .filter(|pillar| exact_f64_eq(pillar.pillar_time, t));
                    let pillar = matching.next().ok_or_else(|| {
                        Error::Validation(format!(
                            "credit par-spread move for '{curve_id}' has no calibrated pillar at tenor {t}"
                        ))
                    })?;
                    if matching.next().is_some() {
                        return Err(Error::Validation(format!(
                            "credit par-spread move for '{curve_id}' found multiple pillars at tenor {t}; use typed replay bucket labels"
                        )));
                    }
                    Ok(pillar.move_bp.unwrap_or(0.0))
                })
                .collect()
        },
        || measure_discount_curve_tenor_shifts_bp(curve_id, basis.rolled, basis.closing, tenors),
    )
}

/// Measure the aggregate credit-curve move (bp) on `basis`: the mean
/// par-spread move over a hazard curve's unmatured opening pillars, or the
/// mean zero-rate move of a risky discount curve.
///
/// # Arguments
///
/// * `curve_id` - Credit curve identifier present as the same family (`HazardCurve` or risky `DiscountCurve`) in both snapshots.
/// * `basis` - Where the moves are measured.
pub(crate) fn measure_credit_curve_shift_bp(
    curve_id: &str,
    basis: &CreditMoveBasis<'_>,
) -> Result<f64> {
    dispatch_credit_family(
        curve_id,
        basis,
        |pillars| {
            let moves: Vec<f64> = pillars.iter().filter_map(|pillar| pillar.move_bp).collect();
            Ok(stats::mean(&moves)?.unwrap_or(0.0))
        },
        || measure_discount_curve_shift_bp(curve_id, basis.rolled, basis.closing),
    )
}

/// Measure aggregate par CDS spread shift (bp) strictly over [`MarketContext::get_hazard`].
///
/// # Arguments
///
/// * `curve_id` - Hazard curve identifier in both snapshots.
/// * `market_t0` - Earlier market snapshot.
/// * `market_t1` - Later market snapshot.
pub(crate) fn measure_par_spread_shift_bp(
    curve_id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> Result<f64> {
    let h0 = market_t0.get_hazard(curve_id)?;
    let h1 = market_t1.get_hazard(curve_id)?;
    measure_hazard_par_spread_mean_bp(curve_id, &h0, &h1)
}

/// Threshold below which a signed mean shift is considered twist-dominated
/// relative to its L1 magnitude. Below this level, signed-average convexity
/// understates the true quadratic contribution, so downstream consumers should
/// fall back to per-tenor convexity.
const TWIST_FRACTION_THRESHOLD: f64 = 1e-2;

/// Mean of the per-tenor *absolute* credit-curve shift (bp) on [`DIAGNOSTIC_RATE_TENORS_YEARS`].
///
/// Returns `0.0` if either side's curve is missing or incomparable.
pub(super) fn credit_curve_abs_shift_bp(curve_id: &str, basis: &CreditMoveBasis<'_>) -> f64 {
    dispatch_credit_family(
        curve_id,
        basis,
        |pillars| {
            let moves: Vec<f64> = pillars.iter().filter_map(|pillar| pillar.move_bp).collect();
            Ok(l1_mean(&moves))
        },
        || {
            measure_discount_curve_tenor_shifts_bp(
                curve_id,
                basis.rolled,
                basis.closing,
                &DIAGNOSTIC_RATE_TENORS_YEARS,
            )
            .map(|shifts| l1_mean(&shifts))
        },
    )
    .unwrap_or(0.0)
}

/// Measure per-tenor annual inflation-curve rate shifts (in bp) strictly from [`MarketContext::get_inflation_curve`].
///
/// Never falls back to [`InflationIndex`](finstack_quant_core::market_data::scalars::InflationIndex).
fn measure_inflation_curve_tenor_shifts_bp(
    curve_id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    tenors: &[f64],
) -> Result<Vec<f64>> {
    if tenors.is_empty() {
        return Err(Error::Validation(
            "inflation curve shift measurement requires at least one tenor".to_string(),
        ));
    }
    let c0 = market_t0.get_inflation_curve(curve_id)?;
    let c1 = market_t1.get_inflation_curve(curve_id)?;
    let mut shifts = Vec::with_capacity(tenors.len());
    for &t in tenors {
        let i0_a = c0.base_cpi();
        let i0_m = c0.cpi(t)?;
        let i1_a = c1.base_cpi();
        let i1_m = c1.cpi(t)?;
        let delta_r = -zero_rate_difference(ZeroRateDiffParams {
            d0_anchor: i0_a,
            d0_maturity: i0_m,
            d1_anchor: i1_a,
            d1_maturity: i1_m,
            alpha: t,
            scale: RateDiffScale::Decimal,
        })?;
        let r0 = (i0_m / i0_a).ln() / t;
        if !r0.is_finite() {
            return Err(Error::Validation(format!(
                "baseline annual CPI log-growth overflowed at tenor {t} for '{curve_id}'"
            )));
        }
        let diff_bp = if delta_r <= 0.0 && 0.0 <= delta_r {
            0.0
        } else {
            r0.exp() * delta_r.exp_m1() * 10_000.0
        };
        if !diff_bp.is_finite() {
            return Err(Error::Validation(format!(
                "inflation curve shift overflowed at tenor {t} for '{curve_id}'"
            )));
        }
        shifts.push(diff_bp);
    }
    Ok(shifts)
}

/// Measure signed mean annual inflation-curve rate shift (bp) strictly over [`MarketContext::get_inflation_curve`].
///
/// # Arguments
///
/// * `curve_id` - Inflation curve identifier in both market snapshots.
/// * `market_t0` - Earlier market snapshot.
/// * `market_t1` - Later market snapshot.
pub(crate) fn measure_inflation_curve_shift_bp(
    curve_id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> Result<f64> {
    let shifts = measure_inflation_curve_tenor_shifts_bp(
        curve_id,
        market_t0,
        market_t1,
        &DIAGNOSTIC_RATE_TENORS_YEARS,
    )?;
    stats::mean(&shifts)?.ok_or_else(|| {
        Error::Validation("inflation curve shift produced an empty mean".to_string())
    })
}

/// Mean of the per-tenor *absolute* inflation-curve shift (bp) on [`DIAGNOSTIC_RATE_TENORS_YEARS`].
///
/// Returns `0.0` if either side's curve is missing or invalid.
pub(super) fn inflation_curve_abs_shift_bp(
    curve_id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> f64 {
    measure_inflation_curve_tenor_shifts_bp(
        curve_id,
        market_t0,
        market_t1,
        &DIAGNOSTIC_RATE_TENORS_YEARS,
    )
    .map(|shifts| l1_mean(&shifts))
    .unwrap_or(0.0)
}

/// Measure exact native scalar difference `x1 - x0` in currency/unitless units.
///
/// Dispatches strictly within matching scalar kinds: `Price` entries subtract via
/// [`measure_price_scalar_diff`] (exact `Decimal` subtraction before `.amount()`) and
/// `Unitless` entries subtract via [`measure_unitless_scalar_diff`].
///
/// # Arguments
///
/// * `id` - Market scalar identifier in both market snapshots.
/// * `market_t0` - Earlier market snapshot.
/// * `market_t1` - Later market snapshot.
pub(crate) fn measure_scalar_native_amount_diff(
    id: &str,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
) -> Result<f64> {
    let s0 = market_t0.get_price(id)?;
    if s0.get_price().is_some() {
        Ok(measure_price_scalar_diff(id, id, market_t0, market_t1)?.amount())
    } else {
        measure_unitless_scalar_diff(id, id, market_t0, market_t1)
    }
}

/// Push the twist diagnostic for `factor_label` when `signed_avg_bp` is small
/// against the L1 mean of `abs_shift_bp` over `items` (items with no
/// measurable move are skipped).
pub(super) fn note_twist<I>(
    notes: &mut Vec<String>,
    factor_label: &str,
    signed_avg_bp: f64,
    items: impl IntoIterator<Item = I>,
    abs_shift_bp: impl Fn(I) -> f64,
) {
    let (Some(l1_avg), _) = average_over(items, |item| {
        let shift = abs_shift_bp(item);
        (shift > 0.0).then_some(shift)
    }) else {
        return;
    };
    if let Some(note) = twist_diagnostic_note(factor_label, signed_avg_bp, l1_avg) {
        notes.push(note);
        notes.push(format!("{factor_label}: unreliable / bounds-exceeded"));
    }
}

/// Format a diagnostic note when a signed average shift is twist-dominated
/// — i.e. `|signed_avg| < TWIST_FRACTION_THRESHOLD × l1_avg`. In that regime,
/// scalar second-order terms `½·γ·avg²` collapse toward 0 even though the
/// true `½·Δxᵀ·H·Δx` contribution is non-trivial.
///
/// Returns `None` when not twist-dominated (signed average is the dominant
/// component) or when there is no L1 magnitude to compare against.
pub(super) fn twist_diagnostic_note(
    factor_label: &str,
    signed_avg: f64,
    l1_avg: f64,
) -> Option<String> {
    if l1_avg <= 0.0 {
        return None;
    }
    if signed_avg.abs() >= TWIST_FRACTION_THRESHOLD * l1_avg {
        return None;
    }
    Some(format!(
        "{factor_label} second-order may be understated: curves twisted \
         (signed mean shift {signed_avg:.3}bp vs L1 mean shift {l1_avg:.3}bp); \
         the scalar `½·γ·avg²` term collapses for twist-dominated moves. \
         Consider per-tenor second-order or parallel/waterfall attribution \
         for an accurate second-order contribution."
    ))
}
