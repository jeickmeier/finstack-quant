//! Exact date placement (and bounded nearest-node fallback) for homogeneous equity and commodity trees.
use crate::instruments::pricing_overrides::ModelConfig;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::trees::binomial_tree::BinomialMethod;

/// Prepared uniform binomial lattice step count, branching method, and event nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignedLattice {
    /// Total number of time steps on the lattice.
    pub steps: usize,
    /// Branching method selected for the lattice (`LeisenReimer` or `Crr`).
    pub method: BinomialMethod,
    /// Lattice step indices corresponding to each input event date, in input order.
    pub nodes: Vec<usize>,
}

/// Select the least admissible lattice step count at or above the owner's target.
///
/// Uses an exact odd Leisen–Reimer grid whenever the rational date horizon
/// permits an odd base step count within `tree_node_budget`. When the exact
/// base step count is even and fits within budget, selects an exact even-step
/// Cox–Ross–Rubinstein lattice. If exact placement exceeds the work budget,
/// snaps event dates onto distinct nearest interior nodes of the odd
/// Leisen–Reimer target grid.
///
/// # Arguments
///
/// * `config` - Instrument-level step target and maximum visited lattice nodes.
/// * `default_steps` - Step target when the instrument omits its own, selected by the valuation or risk owner.
/// * `as_of` - Valuation date, defining time zero.
/// * `expiry` - Option expiry date after valuation.
/// * `clock` - Day count for volatility and every contractual event.
/// * `dates` - Live exercise or ex-dividend dates in input order. Coincident phases may share a date.
/// * `deterministic` - Whether a zero-volatility rollback needs only a single state at each slice.
///
/// # Errors
///
/// Returns a validation error if even the fallback odd target exceeds the work
/// limit, distinct dates collapse on the clock or snapped grid, or a date or
/// clock conversion is invalid.
pub fn aligned_lattice_nodes(
    config: &ModelConfig,
    default_steps: usize,
    as_of: Date,
    expiry: Date,
    clock: DayCount,
    dates: &[Date],
    deterministic: bool,
) -> Result<AlignedLattice> {
    let target = config.tree_steps.unwrap_or(default_steps);
    let budget = config.tree_node_budget.unwrap_or(10_000_000);
    if target == 0
        || budget == 0
        || expiry <= as_of
        || dates.iter().any(|&date| date < as_of || date > expiry)
    {
        return Err(Error::Validation(
            "invalid LR dates, target or node-evaluation budget".into(),
        ));
    }
    // For each admitted clock the exact date fraction is an integer multiple
    // of 1/denominator. ISDA and AFB fractions combine whole years and actual
    // days divided by either 365 or 366. Resolve that integer once, before
    // selecting any grid, so there is no candidate-count search.
    let denominator = match clock {
        DayCount::OneOne => 1,
        DayCount::Act360
        | DayCount::Thirty360
        | DayCount::ThirtyE360
        | DayCount::Thirty360Isda
        | DayCount::Thirty360It => 360,
        DayCount::Act365F | DayCount::Nl365 => 365,
        DayCount::ActAct | DayCount::ActActAfb => 365 * 366,
        _ => {
            return Err(Error::Validation(format!(
                "option lattice clock {clock:?} requires additional date context"
            )));
        }
    };
    let ticks = |date| -> Result<u64> {
        let t = clock.year_fraction(as_of, date, DayCountContext::default())?;
        let scaled = t * f64::from(denominator);
        let nearest = scaled.round();
        // The conversion from the clock's known rational unit must identify a
        // unique integer. At these magnitudes a few rounding ULPs are below
        // half a clock unit, independently of the requested lattice size.
        let accuracy = 4.0 * f64::EPSILON * scaled.abs().max(1.0);
        if !scaled.is_finite()
            || scaled < 0.0
            || accuracy >= 0.5
            || (scaled - nearest).abs() > accuracy
        {
            return Err(Error::Validation(format!(
                "cannot resolve {date} on option clock {clock:?}"
            )));
        }
        Ok(nearest as u64)
    };
    let horizon = ticks(expiry)?;
    if horizon == 0 {
        return Err(Error::Validation(
            "option expiry must have a positive finite clock horizon".into(),
        ));
    }
    let event_ticks = dates
        .iter()
        .copied()
        .map(ticks)
        .collect::<Result<Vec<_>>>()?;
    let mut chronology: Vec<_> = dates
        .iter()
        .copied()
        .zip(event_ticks.iter().copied())
        .collect();
    chronology.sort_by_key(|&(date, _)| date);
    if chronology
        .windows(2)
        .any(|p| p[0].0 != p[1].0 && p[0].1 >= p[1].1)
        || chronology
            .iter()
            .any(|&(date, t)| (date > as_of && t == 0) || (date < expiry && t >= horizon))
    {
        return Err(Error::Validation(
            "distinct contractual dates collapse on the selected option clock".into(),
        ));
    }
    let work_for = |steps: usize| -> u128 {
        let n = steps as u128;
        if deterministic {
            n + 1
        } else {
            (n + 1) * (n + 2) / 2
        }
    };
    let mut gcd = horizon;
    for mut event in event_ticks.iter().copied() {
        while event != 0 {
            (gcd, event) = (event, gcd % event);
        }
    }
    let base = usize::try_from(horizon / gcd)
        .map_err(|_| Error::Validation("LR alignment exceeds supported step count".into()))?;
    let (method, multiple) = if base.is_multiple_of(2) {
        (BinomialMethod::Crr, target.div_ceil(base).max(1))
    } else {
        let mut m = target.div_ceil(base);
        if m.is_multiple_of(2) {
            m += 1;
        }
        (BinomialMethod::LeisenReimer, m)
    };
    if let Some(count) = multiple.checked_mul(base)
        && work_for(count) <= budget as u128
    {
        let n = count as u128;
        let nodes = event_ticks
            .iter()
            .map(|&t| (u128::from(t) * n / u128::from(horizon)) as usize)
            .collect();
        return Ok(AlignedLattice {
            steps: count,
            method,
            nodes,
        });
    }

    // Exact alignment exceeded the budget; snap to nearest nodes on the odd LR target grid.
    let odd_target = if target.is_multiple_of(2) {
        target + 1
    } else {
        target
    };
    if work_for(odd_target) > budget as u128 {
        return Err(Error::Validation(format!(
            "no exactly aligned LR grid within {budget} node evaluations: dates {dates:?}, clock {clock:?}, target {target}"
        )));
    }
    let n = odd_target as u128;
    let h = u128::from(horizon);
    let nodes: Vec<usize> = dates
        .iter()
        .copied()
        .zip(event_ticks.iter().copied())
        .map(|(date, t)| {
            if date == as_of {
                0
            } else if date == expiry {
                odd_target
            } else {
                let raw = ((u128::from(t) * n + h / 2) / h) as usize;
                raw.clamp(1, odd_target.saturating_sub(1))
            }
        })
        .collect();
    let mut snapped_chronology: Vec<_> = dates.iter().copied().zip(nodes.iter().copied()).collect();
    snapped_chronology.sort_by_key(|&(date, _)| date);
    if snapped_chronology
        .windows(2)
        .any(|p| p[0].0 != p[1].0 && p[0].1 >= p[1].1)
    {
        return Err(Error::Validation(format!(
            "distinct contractual dates collapse when snapped onto {odd_target}-step LR grid after exact alignment exceeded {budget} node evaluations: {dates:?}, clock {clock:?}"
        )));
    }
    Ok(AlignedLattice {
        steps: odd_target,
        method: BinomialMethod::LeisenReimer,
        nodes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn synthetic_clock_rejects_collapsed_maturity_and_interior_dates() {
        let cfg = ModelConfig::default();
        let jan30 = date!(2025 - 01 - 30);
        let jan31 = date!(2025 - 01 - 31);
        assert!(
            aligned_lattice_nodes(&cfg, 201, jan30, jan31, DayCount::ThirtyE360, &[], true)
                .is_err()
        );
        assert!(
            aligned_lattice_nodes(
                &cfg,
                201,
                jan30,
                date!(2025 - 02 - 28),
                DayCount::ThirtyE360,
                &[jan31],
                true
            )
            .is_err()
        );
        assert!(
            aligned_lattice_nodes(
                &cfg,
                201,
                date!(2025 - 01 - 01),
                jan31,
                DayCount::ThirtyE360,
                &[jan30],
                true
            )
            .is_err()
        );
    }

    #[test]
    fn act_act_across_leap_year_uses_exact_even_crr_grid() {
        let cfg = ModelConfig {
            tree_steps: Some(3),
            tree_node_budget: Some(usize::MAX),
            ..Default::default()
        };
        // One year before and one year after January 1, 2024 is exactly half
        // the two-year ISDA clock, selecting an exact even-step CRR lattice.
        let lattice = aligned_lattice_nodes(
            &cfg,
            201,
            date!(2023 - 01 - 01),
            date!(2025 - 01 - 01),
            DayCount::ActAct,
            &[date!(2024 - 01 - 01)],
            true,
        )
        .expect("exact even CRR grid");
        assert_eq!(
            lattice,
            AlignedLattice {
                steps: 4,
                method: BinomialMethod::Crr,
                nodes: vec![2],
            }
        );
    }

    #[test]
    fn odd_base_selects_exact_leisen_reimer_and_over_budget_snaps_to_odd_lr() {
        let as_of = date!(2025 - 01 - 01);
        let expiry = date!(2025 - 01 - 04);
        let event = date!(2025 - 01 - 02);
        let cfg = ModelConfig {
            tree_steps: Some(9),
            tree_node_budget: Some(1_000),
            ..Default::default()
        };
        let lr =
            aligned_lattice_nodes(&cfg, 201, as_of, expiry, DayCount::Act365F, &[event], false)
                .expect("odd LR grid");
        assert_eq!(lr.method, BinomialMethod::LeisenReimer);
        assert_eq!(lr.steps, 9);
        assert_eq!(lr.nodes, vec![3]);

        // Force exact even base (364 days, mid at 182) over a tight budget so fallback snaps.
        let tight = ModelConfig {
            tree_steps: Some(201),
            tree_node_budget: Some(20_600),
            ..Default::default()
        };
        let snapped = aligned_lattice_nodes(
            &tight,
            201,
            date!(2025 - 01 - 01),
            date!(2025 - 12 - 31),
            DayCount::Act365F,
            &[date!(2025 - 07 - 02)],
            false,
        )
        .expect("snapped odd LR fallback");
        assert_eq!(snapped.method, BinomialMethod::LeisenReimer);
        assert_eq!(snapped.steps, 201);
        assert_eq!(snapped.nodes, vec![101]);
    }
}
