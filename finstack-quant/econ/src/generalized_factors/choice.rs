//! Rolling pilot selection and complex spectral edge calibration.
//!
//! Use pilot observations only for choosing the span and reserve subsequent
//! endpoints for reporting. The spacing test uses the joint distribution of
//! the largest gap ratio across the requested alternatives.

use super::{
    DynamicRankSpec, GeneralizedFactorsSpec,
    estimation::{Window, validate},
    projection::Recovery,
    spectral::Filters,
};
use crate::{check_work, check_workspace, ensure_finite_computation};
use finstack_quant_core::{
    Error, Result,
    math::{elementary::pow, summation::NeumaierAccumulator},
};

// Onatski (2008), Table 1, doi:10.1214/07-AAP454. Each column is
// the maximum over that many adjacent spacing ratios of the JOINT
// type-two Tracy–Widom edge. A single largest-root quantile is invalid.
const TW2_GAP_MAX: [[f64; 8]; 3] = [
    [3.33, 4.31, 4.91, 5.40, 5.77, 6.13, 6.42, 6.66],
    [4.52, 5.73, 6.46, 7.01, 7.50, 7.95, 8.29, 8.59],
    [8.74, 10.52, 11.67, 12.56, 13.42, 14.26, 14.88, 15.25],
];

pub(super) fn critical(test: &DynamicRankSpec) -> Result<f64> {
    let fail = || {
        Error::Validation("Supply one positive dynamic rank cutoff or a test size of 0.10, 0.05 or 0.01 for one to eight alternatives".into())
    };
    match (test.critical_value, test.size) {
        (Some(c), None) if c.is_finite() && c > 0. => Ok(c),
        (None, Some(size)) => {
            let row = [0.10_f64, 0.05, 0.01]
                .iter()
                .position(|s| s.to_bits() == size.to_bits())
                .ok_or_else(fail)?;
            let width = test.max_rank.saturating_sub(test.null_rank);
            let column = width.checked_sub(1).ok_or_else(fail)?;
            TW2_GAP_MAX[row].get(column).copied().ok_or_else(fail)
        }
        _ => Err(fail()),
    }
}

fn bartlett(request: usize, window: usize) -> usize {
    if request > 0 {
        return request;
    }
    // Newey-West reference lag count. Leave enough observations for
    // every lag and at least one positive frequency on short panels.
    ((4. * pow(window as f64 / 100., 2. / 9.)) as usize)
        .max(1)
        .min(window.saturating_sub(1))
}

fn score(
    spec: &GeneralizedFactorsSpec,
    window: usize,
    pilot: std::ops::Range<usize>,
    scales: &[f64],
) -> Result<f64> {
    let mut error = NeumaierAccumulator::default();
    let mut count = 0_usize;
    for target in pilot {
        let win = Window::prepare(spec, target - window, window)?;
        let filters = Filters::estimate(spec, &win.x)?;
        let fit = Recovery::estimate(&filters, &win.x, spec.static_rank, 1)?;
        for (j, &scale) in scales.iter().enumerate() {
            let Some(mut observed) = spec.values[target][j] else {
                continue;
            };
            if spec.integrated {
                let Some(prior) = spec.values[target - 1][j] else {
                    continue;
                };
                observed -= prior;
            }
            let predicted = win.means[j] + win.scales[j] * fit.forecasts[0][j];
            let residual = ensure_finite_computation(
                (observed - predicted) / scale,
                "factor pilot forecast overflow",
            )?;
            error.add(residual * residual)?;
            count += 1;
        }
    }
    if count == 0 {
        return Err(Error::Validation("No observed factor pilot targets".into()));
    }
    Ok(error.get_total()? / count as f64)
}

// Returns the effective specification and the number of transformed rows
// consumed exclusively by tuning. Neither a fit nor its first output date
// can depend on a later observation through the candidate scores.
pub(super) fn select(
    spec: &GeneralizedFactorsSpec,
) -> Result<(Option<GeneralizedFactorsSpec>, usize)> {
    if spec.auto_window.is_none() && spec.bandwidth != 0 {
        return Ok((None, 0));
    }
    let offset = usize::from(spec.integrated);
    let n = spec.values.len().saturating_sub(offset);
    let p = spec.names.len();
    if p < 2
        || n < 3
        || spec.values.iter().any(|r| r.len() != p)
        || spec
            .periods
            .as_ref()
            .is_some_and(|v| v.len() != spec.values.len())
    {
        return Err(Error::Validation(
            "Invalid panel for automatic factor bandwidth".into(),
        ));
    }
    let candidate_count = spec.auto_window.as_ref().map_or(0, Vec::len);
    check_workspace(
        n.saturating_mul(p)
            .saturating_mul(8)
            .saturating_add(candidate_count),
    )?;
    let mut selected = spec.clone();
    let Some(mut lengths) = selected.auto_window.take() else {
        selected.bandwidth = bartlett(spec.bandwidth, spec.local_window.unwrap_or(n));
        return Ok((Some(selected), 0));
    };
    let invalid = || {
        Error::Validation("Automatic factor windows require at least two distinct lengths from three, no fixed window, one-step support, and observations after the pilot".into())
    };
    if spec.local_window.is_some() || candidate_count < 2 || candidate_count > n {
        return Err(invalid());
    }
    lengths.sort_unstable();
    if lengths[0] < 3 || lengths.windows(2).any(|w| w[0] == w[1]) {
        return Err(invalid());
    }
    let longest = *lengths.last().ok_or_else(invalid)?;
    let steps = longest.isqrt();
    let end = longest.saturating_add(steps);
    if end >= n {
        return Err(invalid());
    }
    let depth = spec.history.unwrap_or(0).saturating_add(1);
    let b = bartlett(spec.bandwidth, longest);
    let spectral = b
        .saturating_add(1)
        .saturating_mul(longest.saturating_add(p).saturating_add(b));
    let recovery = longest
        .saturating_mul(p)
        .saturating_mul(depth.saturating_pow(3));
    check_work(
        candidate_count
            .saturating_mul(steps)
            .saturating_mul(p.saturating_pow(2))
            .saturating_mul(spectral.saturating_add(recovery))
            .saturating_add(candidate_count.saturating_mul(n).saturating_mul(p)),
        "factor bandwidth selection",
    )?;
    // Reuse the same training-only scale across candidates. Candidate
    // windows estimate their own means and projection weights.
    selected.local_window = Some(longest);
    selected.bandwidth = b;
    validate(&selected)?;
    let scales = Window::prepare(&selected, offset, longest)?.scales;
    let mut best = f64::INFINITY;
    let mut winner = None;
    for w in lengths {
        selected.local_window = Some(w);
        selected.bandwidth = bartlett(spec.bandwidth, w);
        if depth > selected.bandwidth {
            return Err(invalid());
        }
        if w != longest {
            validate(&selected)?;
        }
        let loss = score(&selected, w, offset + longest..offset + end, &scales)?;
        if loss < best {
            best = loss;
            winner = Some(w);
        }
    }
    let w = winner.ok_or_else(invalid)?;
    selected.local_window = Some(w);
    selected.bandwidth = bartlett(spec.bandwidth, w);
    Ok((Some(selected), end))
}
