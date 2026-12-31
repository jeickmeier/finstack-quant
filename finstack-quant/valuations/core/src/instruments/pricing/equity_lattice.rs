//! Exact date placement for uniform recombining lattices.
use crate::instruments::pricing_overrides::ModelConfig;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::{Error, Result};

/// Prepared uniform lattice step count and event nodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignedLattice {
    /// Total number of time steps on the lattice.
    pub steps: usize,
    /// Maximum visited nodes admitted by the product owner.
    pub budget: usize,
    /// Lattice step indices corresponding to each input event date, in input order.
    pub nodes: Vec<usize>,
}

/// Select the least admissible lattice step count at or above the owner's target.
///
/// Both parities are allowed. Contractual events are never moved off their
/// clock coordinates to satisfy `tree_node_budget`.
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
/// Returns a validation error if the exact grid exceeds the work limit,
/// distinct dates collapse on the clock, or a date or clock conversion is invalid.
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
            "invalid lattice dates, step target or node-evaluation budget".into(),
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
    let mut gcd = horizon;
    for mut event in event_ticks.iter().copied() {
        while event != 0 {
            (gcd, event) = (event, gcd % event);
        }
    }
    let base = usize::try_from(horizon / gcd)
        .map_err(|_| Error::Validation("lattice alignment exceeds supported step count".into()))?;
    let steps = target.div_ceil(base).checked_mul(base).ok_or_else(|| {
        Error::Validation("lattice alignment exceeds supported step count".into())
    })?;
    let n = steps as u128;
    if steps >= budget || (!deterministic && (n + 1) * (n + 2) / 2 > budget as u128) {
        return Err(Error::Validation(format!(
            "exact lattice alignment on {clock:?} requires {steps} steps for target {target}, exceeding {budget} node evaluations"
        )));
    }
    let nodes = event_ticks
        .into_iter()
        .map(|t| (u128::from(t) * n / u128::from(horizon)) as usize)
        .collect();
    Ok(AlignedLattice {
        steps,
        nodes,
        budget,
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
    fn act_act_across_leap_year_uses_exact_even_grid() {
        let cfg = ModelConfig {
            tree_steps: Some(3),
            tree_node_budget: Some(usize::MAX),
            ..Default::default()
        };
        // One year before and one year after January 1, 2024 is exactly half
        // the two-year ISDA clock, which only an even step count can place.
        let lattice = aligned_lattice_nodes(
            &cfg,
            201,
            date!(2023 - 01 - 01),
            date!(2025 - 01 - 01),
            DayCount::ActAct,
            &[date!(2024 - 01 - 01)],
            true,
        )
        .expect("exact even grid");
        assert_eq!(
            lattice,
            AlignedLattice {
                steps: 4,
                budget: usize::MAX,
                nodes: vec![2],
            }
        );
    }

    #[test]
    fn exact_alignment_uses_the_smallest_multiple_and_never_snaps() {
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
        assert_eq!(lr.steps, 9);
        assert_eq!(lr.nodes, vec![3]);

        let aligned = |budget| {
            let cfg = ModelConfig {
                tree_node_budget: Some(budget),
                ..Default::default()
            };
            aligned_lattice_nodes(
                &cfg,
                201,
                as_of,
                date!(2025 - 12 - 31),
                DayCount::Act365F,
                &[date!(2025 - 07 - 02), as_of, date!(2025 - 07 - 02)],
                false,
            )
        };
        let exact = aligned(20_706).expect("202-step lattice exactly at the work limit");
        assert_eq!(exact.steps, 202);
        assert_eq!(exact.nodes, vec![101, 0, 101]);
        assert!(matches!(aligned(20_705), Err(Error::Validation(_))));
    }
}
