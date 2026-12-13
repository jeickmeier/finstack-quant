//! The holder uses one fixed strike-centered polynomial, trained on eligible legs.
use super::types::{ExerciseBoundaryPoint, LsmcSettings, reserve};
use crate::types::OptionMarketParams;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::stats::OnlineStats;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::{Error, Result};
use nalgebra::{DMatrix, DVector};
use num_rational::BigRational;
use num_traits::{ToPrimitive, Zero};

fn checked_power(product: f64, nonzero: bool) -> Result<f64> {
    if !product.is_finite() || (product == 0. && nonzero) {
        return Err(Error::Validation(
            "LSMC polynomial value outside representable range".into(),
        ));
    }
    Ok(product)
}

fn powers(spot: f64, strike: f64, degree: usize) -> Result<[f64; 5]> {
    if !spot.is_finite() || spot <= 0. || !strike.is_finite() || strike <= 0. || degree > 4 {
        return Err(Error::Validation("invalid LSMC predictor input".into()));
    }
    let mut row = [1.; 5];
    if degree != 0 {
        let z = checked_power((spot - strike) / strike, spot.to_bits() != strike.to_bits())?;
        for i in 1..=degree {
            row[i] = checked_power(row[i - 1] * z, z != 0.)?;
        }
    }
    Ok(row)
}

impl ExerciseBoundaryPoint {
    pub(super) fn fit(
        config: &LsmcSettings,
        step: usize,
        time: f64,
        strike: f64,
        groups: usize,
        spots: &[f64],
        responses: &[f64],
    ) -> Result<Self> {
        let n = spots.len();
        let p = super::types::validated_columns(config.basis_degree, config.rank_tolerance)?;
        let mut point = Self {
            step,
            time,
            critical_spot: None,
            itm_paths: n,
            itm_groups: groups,
            exercised_paths: 0,
            continue_only: groups < p.max(2),
            continuation_coeffs: Vec::new(),
            column_scales: Vec::new(),
            response_scale: None,
            rank_ratio: None,
        };
        if n != responses.len()
            || groups > n
            || responses.iter().any(|v| !v.is_finite())
            || spots.iter().any(|s| !s.is_finite() || *s <= 0.)
            || !strike.is_finite()
            || strike <= 0.
            || config.max_iterations == 0
        {
            return Err(Error::Validation("invalid LSMC regression rows".into()));
        }
        if point.continue_only {
            return Ok(point);
        }
        if p == 1 {
            let mut stats = OnlineStats::new();
            for &v in responses {
                stats.update(v)?;
            }
            let mean = stats
                .get_mean()?
                .ok_or_else(|| Error::Validation("missing LSMC intercept".into()))?;
            point.continuation_coeffs = vec![mean];
            point.column_scales = vec![1.];
            point.response_scale = Some(1.);
            return Ok(point);
        }
        let mut data = reserve(n * p)?;
        data.resize(n * p, 0.);
        let mut scales = vec![0.0_f64; p];
        for (i, &spot) in spots.iter().enumerate() {
            let row = powers(spot, strike, p - 1)?;
            for j in 0..p {
                data[j * n + i] = row[j];
                scales[j] = scales[j].max(row[j].abs());
            }
        }
        for (column, &scale) in data.chunks_exact_mut(n).zip(&scales) {
            if scale == 0. {
                return Err(Error::Validation("zero LSMC design column".into()));
            }
            for x in column {
                *x = checked_power(*x / scale, *x != 0.)?;
            }
        }
        let scale = responses.iter().map(|v| v.abs()).fold(0., f64::max);
        let mut rhs = reserve(n)?;
        for &v in responses {
            rhs.push(if scale == 0. {
                0.
            } else {
                checked_power(v / scale, v != 0.)?
            });
        }
        let svd = DMatrix::from_vec(n, p, data)
            .try_svd(true, true, f64::EPSILON, config.max_iterations)
            .ok_or_else(|| Error::Validation("LSMC SVD did not converge".into()))?;
        let ratio = svd.singular_values[p - 1] / svd.singular_values[0];
        if !ratio.is_finite()
            || ratio <= config.rank_tolerance
            || svd
                .singular_values
                .iter()
                .any(|x| !x.is_finite() || *x <= 0.)
            || svd
                .u
                .as_ref()
                .is_none_or(|u| u.iter().any(|x| !x.is_finite()))
            || svd
                .v_t
                .as_ref()
                .is_none_or(|v| v.iter().any(|x| !x.is_finite()))
        {
            return Err(Error::Validation(format!(
                "LSMC rank admission failed (ratio {ratio}, tolerance {})",
                config.rank_tolerance
            )));
        }
        let coeffs = svd
            .solve(&DVector::from_vec(rhs), 0.)
            .map_err(|e| Error::Validation(e.into()))?;
        if coeffs.iter().any(|c| !c.is_finite()) {
            return Err(Error::Validation("nonfinite LSMC coefficients".into()));
        }
        point.continuation_coeffs = coeffs.as_slice().to_vec();
        point.column_scales = scales;
        point.response_scale = Some(scale);
        point.rank_ratio = Some(ratio);
        Ok(point)
    }

    pub(super) fn continuation(&self, spot: f64, strike: f64) -> Result<f64> {
        let p = self.predictor_size()?;
        let features = powers(spot, strike, p - 1)?;
        let scale = self
            .response_scale
            .ok_or_else(|| Error::Validation("continue-only rule has no predictor".into()))?;
        if scale == 0. {
            return Ok(0.);
        }
        let mut terms = [0.; 5];
        let mut largest = 0.0_f64;
        let mut lost = false;
        for i in 0..p {
            let c = self.continuation_coeffs[i];
            let scaled = features[i] / self.column_scales[i];
            terms[i] = scaled * c;
            lost |= scaled.is_subnormal()
                || terms[i].is_subnormal()
                || !terms[i].is_finite()
                || (terms[i] == 0. && c != 0. && features[i] != 0.);
            largest = largest.max(terms[i].abs());
        }
        if !lost && let Ok(sum) = neumaier_sum(terms[..p].iter().copied()) {
            let value = sum * scale;
            if value.is_finite()
                && (largest == 0. || (value != 0. && sum.abs() > 32. * f64::EPSILON * largest))
            {
                return Ok(value);
            }
        }
        // Preserve cancellation and scale across a quotient that would overflow
        // or underflow as a standalone binary64 intermediate.
        let exact = |v: f64| {
            BigRational::from_float(v)
                .ok_or_else(|| Error::Validation("invalid LSMC predictor".into()))
        };
        let mut sum = BigRational::zero();
        for ((&x, &c), &s) in features
            .iter()
            .zip(&self.continuation_coeffs)
            .zip(&self.column_scales)
        {
            sum += exact(x)? * exact(c)? / exact(s)?;
        }
        let value = sum * exact(scale)?;
        checked_power(
            value
                .to_f64()
                .ok_or_else(|| Error::Validation("LSMC predictor overflow".into()))?,
            !value.is_zero(),
        )
    }

    pub(super) fn crossing(
        &self,
        spots: &mut [f64],
        market: &OptionMarketParams,
    ) -> Result<Option<f64>> {
        if self.continue_only {
            return Ok(None);
        }
        spots.sort_unstable_by(f64::total_cmp);
        if market.option_type == crate::types::OptionType::Put {
            spots.reverse();
        }
        let gap = |s| -> Result<f64> {
            Ok(market.option_type.intrinsic(s, market.strike)
                - self.continuation(s, market.strike)?)
        };
        let mut previous: Option<(f64, f64)> = None;
        for &spot in spots.iter() {
            let value = gap(spot)?;
            if value == 0. {
                return Ok(Some(spot));
            }
            if let Some((last, v)) = previous
                && value.is_sign_positive() != v.is_sign_positive()
            {
                return BrentSolver::new((market.strike * 1e-10).max(f64::MIN_POSITIVE), 100)?
                    .solve_in_bracket(gap, last.min(spot), last.max(spot))
                    .map(Some);
            }
            previous = Some((spot, value));
        }
        Ok(None)
    }
}
