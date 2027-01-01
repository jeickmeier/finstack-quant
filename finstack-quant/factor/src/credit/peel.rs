//! Shared single-observation credit hierarchy peel helper.

use std::collections::BTreeMap;

use finstack_quant_core::math::scaled::{ScaledFloat, ScaledSum};
use finstack_quant_core::math::stats::exact;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::types::IssuerId;
use finstack_quant_core::{Error, Result};

use super::calibration::BucketWeighting;
use super::hierarchy::IssuerBetas;

/// Spread duration (years) an issuer needs for DTS bucket weighting.
///
/// # Arguments
///
/// * `issuer` - Issuer whose duration is required.
/// * `spread_durations` - Per-issuer spread durations in years.
///
/// # Errors
///
/// Returns [`Error::Validation`] when the duration is missing, non-finite, or
/// `<= 0`.
pub(crate) fn dts_spread_duration(
    issuer: &IssuerId,
    spread_durations: &BTreeMap<IssuerId, f64>,
) -> Result<f64> {
    let sd = spread_durations.get(issuer).copied().ok_or_else(|| {
        Error::Validation(format!(
            "dts weighting requires spread_duration (years, > 0) for issuer {:?}",
            issuer.as_str()
        ))
    })?;
    if !sd.is_finite() || sd <= 0.0 {
        return Err(Error::Validation(format!(
            "spread_duration for issuer {:?} must be finite and > 0 years, got {sd}",
            issuer.as_str()
        )));
    }
    Ok(sd)
}

/// Compute and validate one issuer's DTS bucket weight (`sd × spread_bp > 0`).
///
/// # Arguments
///
/// * `issuer` - Issuer whose DTS weight is computed.
/// * `sd` - Positive spread duration in years.
/// * `spread_bp` - Observed spread in basis points.
/// * `context` - Context phrase inserted before `" must be > 0"` (empty or `" at panel index N"`).
///
/// # Errors
///
/// Returns [`Error::Validation`] when `sd × spread_bp` is non-finite or `<= 0`.
pub(crate) fn dts_weight(
    issuer: &IssuerId,
    sd: f64,
    spread_bp: f64,
    context: impl std::fmt::Display,
) -> Result<f64> {
    let dts = sd * spread_bp;
    if !dts.is_finite() || dts <= 0.0 {
        return Err(Error::Validation(format!(
            "dts for issuer {:?}{context} must be > 0 (spread_duration {sd} × spread_bp \
             {spread_bp} = {dts})",
            issuer.as_str()
        )));
    }
    Ok(dts)
}

/// Output from peeling one cross-section of issuer spreads.
pub(crate) struct SingleObservationPeel {
    /// Per-level bucket values, in hierarchy level order.
    pub(crate) by_level: Vec<BTreeMap<String, f64>>,
    /// Per-issuer residual after generic and level factors are peeled.
    pub(crate) adder: BTreeMap<IssuerId, f64>,
}

/// Inputs for [`peel_single_observation`].
pub(crate) struct PeelSingleObservation<'a> {
    /// Observed issuer spreads in **bp**.
    pub observed_spreads: &'a BTreeMap<IssuerId, f64>,
    /// Observed generic factor in **bp**.
    pub observed_generic: f64,
    /// Resolved applied coefficients for every observed issuer.
    pub betas: &'a BTreeMap<&'a IssuerId, &'a IssuerBetas>,
    /// Dotted bucket path per issuer at each hierarchy level.
    pub bucket_paths: &'a BTreeMap<IssuerId, Vec<String>>,
    /// Folded levels per issuer (`true` → skip that level, `β_k = 0`).
    pub folded: &'a BTreeMap<IssuerId, Vec<bool>>,
    /// Hierarchy depth.
    pub num_levels: usize,
    /// Per-issuer bucket weights (equal `1.0` or as-of / current DTS).
    ///
    /// Normalized within each bucket. Each contributing weight must be positive.
    pub weights: &'a BTreeMap<IssuerId, f64>,
}

/// Apply only the systematic term, retaining cancellation in the product.
pub(super) fn residual(y: f64, beta: f64, x: f64) -> Result<f64> {
    let value = (-beta).mul_add(x, y);
    if !value.is_finite() {
        return Err(Error::Internal(
            "credit peel residual is not representable".into(),
        ));
    }
    // At the lower end of binary64 a fused zero may represent an
    // unreportable residual. Compare the exact product for those inputs.
    if value == 0.0
        && beta != 0.0
        && x != 0.0
        && y.abs() < 4.0 * (f64::MIN_POSITIVE / f64::EPSILON)
        && exact::rational(y)? != exact::rational(beta)? * exact::rational(x)?
    {
        return Err(Error::Internal("credit peel residual underflowed".into()));
    }
    Ok(value)
}

/// Frozen inputs and scaled totals for a single bucket and date. All
/// leave-one-out fits see the same pre-application observations.
pub(super) struct BucketMean {
    observations: exact::WeightedTotals,
    sum: ScaledFloat,
    mass: ScaledFloat,
    absolute: ScaledFloat,
}

impl BucketMean {
    pub(super) fn new(observations: Vec<(f64, f64)>, scratch: &mut ScaledSum) -> Result<Self> {
        let observations = exact::WeightedTotals::new(observations).map_err(|_| {
            Error::Validation(
                "credit bucket requires finite residuals with positive finite weights".into(),
            )
        })?;
        let pairs = observations.pairs();
        let (sum, mass, absolute) = match Self::ordinary_totals(pairs)? {
            Some(totals) => totals,
            None => {
                let products = pairs
                    .iter()
                    .map(|&(v, w)| ScaledFloat::new(v).mul_scaled(ScaledFloat::new(w)));
                let sum = scratch.sum(products.clone())?;
                let mass = scratch.sum(pairs.iter().map(|&(_, w)| ScaledFloat::new(w)))?;
                let absolute = scratch.sum(products.map(ScaledFloat::abs))?;
                (sum, mass, absolute)
            }
        };
        Ok(Self {
            observations,
            sum,
            mass,
            absolute,
        })
    }

    // Within 2^±200 every rounded product lies on the 2^-452 grid
    // and is bounded by 2^400. Even with a usize-sized count, scaling
    // by the largest exponent cannot make a compensated term subnormal.
    // Thus all three reductions commute with power-of-two scaling. Keep
    // the same term order, and retry original inputs outside that band.
    fn ordinary_totals(
        observations: &[(f64, f64)],
    ) -> Result<Option<(ScaledFloat, ScaledFloat, ScaledFloat)>> {
        const MIN: f64 = f64::from_bits((1023 - 200) << 52);
        const MAX: f64 = f64::from_bits((1023 + 200) << 52);
        let mut sum = NeumaierAccumulator::new();
        let mut mass = NeumaierAccumulator::new();
        let mut absolute = NeumaierAccumulator::new();
        for &(value, weight) in observations {
            if (value != 0. && !(MIN..=MAX).contains(&value.abs()))
                || !(MIN..=MAX).contains(&weight)
            {
                return Ok(None);
            }
            let product = value * weight;
            sum.add(product)?;
            mass.add(weight)?;
            absolute.add(product.abs())?;
        }
        Ok(Some((
            ScaledFloat::new(sum.get_total()?),
            ScaledFloat::new(mass.get_total()?),
            ScaledFloat::new(absolute.get_total()?),
        )))
    }

    pub(super) fn into_observations(self) -> Vec<(f64, f64)> {
        self.observations.into_pairs()
    }

    pub(super) fn mean(&self, exclude: Option<usize>) -> Result<f64> {
        let pairs = self.observations.pairs();
        if exclude.is_some_and(|index| index >= pairs.len() || pairs.len() == 1) {
            return Err(Error::Validation("missing credit bucket peers".into()));
        }
        if pairs.len() == 1 {
            return Ok(pairs[0].0);
        }
        let (sum, mass) = if let Some(index) = exclude {
            if pairs.len() == 2 {
                return Ok(pairs[1 - index].0);
            }
            let (value, weight) = pairs[index];
            let w = ScaledFloat::new(weight);
            (
                self.sum.add_scaled(w.mul_scaled(ScaledFloat::new(-value))),
                self.mass.add_scaled(w.neg_scaled()),
            )
        } else {
            (self.sum, self.mass)
        };
        if self.absolute.is_zero() {
            return Ok(0.0);
        }
        // Subtracting a dominant contributor can erase every peer. Rebuild
        // both totals directly from exact dyadic inputs on cancellation.
        if mass.is_zero()
            || mass.exponent() + 16 < self.mass.exponent()
            || sum.is_zero()
            || sum.exponent() + 16 < self.absolute.exponent()
        {
            // Exact totals allow every subsequent exclusion to remove one
            // unrounded product without scanning the original panel again.
            return self.observations.mean(exclude);
        }
        sum.div_scaled(mass).checked_value()
    }
}

/// Peel the anchor or a dated snapshot using the same weighted aggregation
/// and applied coefficients as the historical calibration.
pub(crate) fn peel_single_observation(
    params: PeelSingleObservation<'_>,
) -> Result<SingleObservationPeel> {
    let PeelSingleObservation {
        observed_spreads,
        observed_generic,
        betas,
        bucket_paths,
        folded,
        num_levels,
        weights,
    } = params;
    let mut residuals = BTreeMap::new();
    for (issuer, &spread) in observed_spreads {
        let row = betas
            .get(issuer)
            .ok_or_else(|| Error::Validation(format!("missing credit loading for {issuer}")))?;
        if row.levels.len() != num_levels
            || bucket_paths
                .get(issuer)
                .is_none_or(|paths| paths.len() != num_levels)
        {
            return Err(Error::Validation(format!(
                "invalid credit peel dimensions for {issuer}"
            )));
        }
        residuals.insert(issuer.clone(), residual(spread, row.pc, observed_generic)?);
    }
    let mut by_level = Vec::with_capacity(num_levels);
    let mut scratch = ScaledSum::default();
    for k in 0..num_levels {
        let mut buckets: BTreeMap<&str, Vec<(f64, f64)>> = BTreeMap::new();
        for (issuer, &value) in &residuals {
            if is_folded(folded, issuer, k) {
                continue;
            }
            let weight = *weights
                .get(issuer)
                .ok_or_else(|| Error::Validation(format!("missing credit weight for {issuer}")))?;
            buckets
                .entry(&bucket_paths[issuer][k])
                .or_default()
                .push((value, weight));
        }
        let mut values = BTreeMap::new();
        for (bucket, observations) in buckets {
            values.insert(
                bucket.to_string(),
                BucketMean::new(observations, &mut scratch)?.mean(None)?,
            );
        }
        for (issuer, value) in &mut residuals {
            if is_folded(folded, issuer, k) {
                continue;
            }
            *value = residual(
                *value,
                betas[issuer].levels[k],
                values[&bucket_paths[issuer][k]],
            )?;
        }
        by_level.push(values);
    }
    Ok(SingleObservationPeel {
        by_level,
        adder: residuals,
    })
}

pub(crate) fn is_folded(
    folded: &BTreeMap<IssuerId, Vec<bool>>,
    issuer: &IssuerId,
    k: usize,
) -> bool {
    folded
        .get(issuer)
        .and_then(|levels| levels.get(k))
        .copied()
        .unwrap_or(false)
}

/// Per-issuer bucket weights for [`BucketWeighting`].
///
/// # Arguments
///
/// * `weighting` - Equal (`1.0` each) or DTS (`SD_years × spread_bp`).
/// * `issuers` - Universe to weight (typically the observed / history set).
/// * `spread_durations` - Duration in years, required and `> 0` when `Dts`.
/// * `spreads_bp` - Spreads in **bp** used to form DTS.
///
/// # Errors
///
/// Returns [`Error::Validation`] when DTS is selected and a duration is
/// missing, non-finite, or `<= 0`, or when `SD × spread_bp` is not `> 0`.
pub(crate) fn issuer_bucket_weights<'a>(
    weighting: BucketWeighting,
    issuers: impl Iterator<Item = &'a IssuerId>,
    spread_durations: &BTreeMap<IssuerId, f64>,
    spreads_bp: &BTreeMap<IssuerId, f64>,
) -> Result<BTreeMap<IssuerId, f64>> {
    let mut weights = BTreeMap::new();
    for issuer in issuers {
        let weight = match weighting {
            BucketWeighting::Equal => 1.0,
            BucketWeighting::Dts => {
                let sd = dts_spread_duration(issuer, spread_durations)?;
                let spread = spreads_bp.get(issuer).copied().ok_or_else(|| {
                    Error::Validation(format!(
                        "dts weighting requires a spread (bp) for issuer {:?}",
                        issuer.as_str()
                    ))
                })?;
                dts_weight(issuer, sd, spread, "")?
            }
        };
        weights.insert(issuer.clone(), weight);
    }
    Ok(weights)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn residual_reports_range_loss_but_keeps_exact_cancellation() {
        assert_eq!(
            residual(f64::MIN_POSITIVE, 1.0, f64::MIN_POSITIVE).unwrap(),
            0.0
        );
        assert!(residual(0.0, 0.5, f64::from_bits(1)).is_err());
        assert!(residual(-1e308, 1.0, 1e308).is_err());
    }

    #[test]
    fn repeated_buckets_rebuild_one_exact_sum_per_date() {
        use crate::credit::calibration::{
            BucketSizeThresholds, CovarianceStrategy, CreditCalibrationConfig,
            CreditCalibrationInputs, CreditCalibrator, GenericFactorSeries, HistoryPanel,
            IssuerTagPanel,
        };
        use crate::credit::hierarchy::{
            CreditHierarchySpec, GenericFactorSpec, HierarchyDimension, IssuerTags,
        };
        use finstack_quant_core::dates::{Date, DateExt};
        // 50 issuers over 36 months. Each rating has only one region, so its
        // second peel sees the cancellation in the first peel's centered
        // residuals.
        let rows: Vec<Vec<f64>> =
            serde_json::from_str(include_str!("../../tests/data/legacy_credit.json")).unwrap();
        let first = Date::from_calendar_date(2021, time::Month::April, 15).unwrap();
        let mut spreads = BTreeMap::new();
        let mut tags = BTreeMap::new();
        for (idx, series) in rows[1..51].iter().enumerate() {
            let id = IssuerId::new(format!("ISSUER-{idx:04}"));
            spreads.insert(id.clone(), series.iter().copied().map(Some).collect());
            tags.insert(
                id,
                IssuerTags(BTreeMap::from([
                    ("rating".into(), ["IG", "HY", "EM"][idx % 3].into()),
                    ("region".into(), ["NA", "EU", "APAC"][idx % 3].into()),
                ])),
            );
        }
        let inputs = CreditCalibrationInputs::from_panel(
            HistoryPanel {
                observation_cut: "New York close".into(),
                dates: (0..36).map(|i| first.add_months(i).unwrap()).collect(),
                spreads,
            },
            IssuerTagPanel { tags },
            GenericFactorSeries {
                observation_cut: "New York close".into(),
                spec: GenericFactorSpec {
                    name: "CDX IG 5Y".into(),
                    series_id: "cdx.ig.5y".into(),
                },
                values: rows[0].clone(),
            },
            BTreeMap::new(),
        )
        .unwrap();
        let config = CreditCalibrationConfig {
            hierarchy: CreditHierarchySpec {
                levels: vec![HierarchyDimension::Rating, HierarchyDimension::Region],
            },
            min_bucket_size_per_level: BucketSizeThresholds {
                per_level: vec![2, 2],
            },
            covariance_strategy: CovarianceStrategy::Diagonal,
            bucket_weighting: BucketWeighting::Equal,
            ..crate::credit::calibration::monthly_config()
        };
        let model = CreditCalibrator::new(config).calibrate(inputs).unwrap();
        assert!((model.anchor_state.by_level[0].values["IG"] - 16.10719317302212).abs() < 1e-10);
    }

    #[test]
    fn equal_weight_cancellation_keeps_small_signal_and_rejects_true_underflow() {
        // The two extreme terms cancel, leaving 6 across three observations.
        let bucket = BucketMean::new(
            vec![(1e300, 7.), (6., 7.), (-1e300, 7.)],
            &mut ScaledSum::default(),
        )
        .unwrap();
        assert_eq!(bucket.mean(None).unwrap(), 2.0);
        let tiny = BucketMean::new(
            vec![(1., 7.), (f64::from_bits(1), 7.), (-1., 7.)],
            &mut ScaledSum::default(),
        )
        .unwrap();
        assert!(tiny.mean(None).is_err());
    }

    #[test]
    fn guarded_reduction_handles_exponents_on_either_side_of_ordinary_band() {
        let mut scratch = ScaledSum::default();
        // Equal weights leave the arithmetic mean of 2, 4, 6 unchanged.
        // The binary64 constants are the rounding of 2^-201, 2^-200,
        // 2^200 and 2^201 respectively.
        for weight in [
            3.111507638930571e-61,
            6.223015277861142e-61,
            1.6069380442589903e60,
            3.2138760885179806e60,
        ] {
            let bucket =
                BucketMean::new(vec![(2., weight), (4., weight), (6., weight)], &mut scratch)
                    .unwrap();
            assert_eq!(bucket.mean(None).unwrap(), 4.);
            assert_eq!(bucket.mean(Some(2)).unwrap(), 3.);
        }
    }

    #[test]
    fn repeated_peer_exclusions_share_one_exact_weighted_total() {
        // Exact signed products cancel at the extremes, with remaining
        // weighted sum 12 and total mass 8. Excluding the 3 or 1 removes
        // weight two from that same frozen set.
        let bucket = BucketMean::new(
            vec![(1e300, 1.), (3., 2.), (-1e300, 1.), (1., 2.), (2., 2.)],
            &mut ScaledSum::default(),
        )
        .unwrap();
        assert_eq!(bucket.mean(None).unwrap(), 1.5);
        assert_eq!(bucket.mean(Some(1)).unwrap(), 1.);
        assert_eq!(bucket.mean(Some(3)).unwrap(), 1.6666666666666667);
        assert_eq!(bucket.mean(None).unwrap(), 1.5);
        assert!(bucket.mean(Some(5)).is_err());
    }

    #[test]
    fn weighted_peel_retains_peers_and_overflowing_totals() {
        let dominating = BucketMean::new(
            vec![(1.0, 1e300), (2.0, 3.0), (6.0, 1.0)],
            &mut ScaledSum::default(),
        )
        .unwrap();
        assert_eq!(dominating.mean(Some(0)).unwrap(), 3.0);
        let huge =
            BucketMean::new(vec![(2.0, 1e308), (4.0, 1e308)], &mut ScaledSum::default()).unwrap();
        assert!((huge.mean(None).unwrap() - 3.0).abs() < 1e-14);
        assert!(BucketMean::new(vec![(2.0, 0.0)], &mut ScaledSum::default()).is_err());
        // Even with balanced weights the excluded term may obscure the
        // entire numerator. The two surviving unit weights carry 2 and 6.
        let signal = BucketMean::new(
            vec![(1e300, 1.), (2., 1.), (6., 1.)],
            &mut ScaledSum::default(),
        )
        .unwrap();
        assert_eq!(signal.mean(Some(0)).unwrap(), 4.);
    }
}
