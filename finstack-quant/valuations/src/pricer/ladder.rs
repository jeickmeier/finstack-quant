//! One-factor full-revaluation risk ladders.

use crate::results::ValuationResult;
use finstack_quant_core::table::{TableColumn, TableEnvelope};
use finstack_quant_core::{Error, FxHashMap};
use std::iter::repeat_n;

const SHOCKS: &[f64] = &[-50., -25., -10., -5., 0., 5., 10., 25., 50.];

/// Reprice a position across a shock grid and measure local slope and curvature.
///
/// Each row reports PV, P&L relative to the unshocked mark, and the first
/// and second central differences at that row. Spot derivatives are per unit
/// of underlying and per unit squared. Additive derivatives are per bp and
/// per bp squared. No position scaling, sign inversion or half-gamma is applied.
///
/// # Arguments
///
/// * `reprice` - Prices the same position in the same currency on the same
///   date at one signed shock from the original market. Apply the whole
///   shock independently each time. Use common random numbers for simulations.
///   Repeated identical shocks reuse the first mark, including zero.
/// * `spot` - Positive unshocked underlying level for relative shocks in
///   percentage points (+5 means +5%). Omit for additive basis-point shocks
///   (+5 means +0.0005 in decimal rates or spreads).
/// * `shocks` - Distinct finite shocks, returned in ascending order. Defaults
///   to zero and both signs of 5, 10, 25 and 50. Zero is always priced.
/// * `step` - Positive half-width of the local stencil in shock units.
///   Defaults to 0.1 percentage point of the original spot or 1 bp.
///
/// # Errors
///
/// Propagates pricing errors. Returns a validation error for invalid grids,
/// nonpositive stressed spots, inconsistent marks or nonfinite results.
pub fn risk_ladder<E: From<Error>>(
    mut reprice: impl FnMut(f64) -> Result<ValuationResult, E>,
    spot: Option<f64>,
    shocks: Option<&[f64]>,
    step: Option<f64>,
) -> Result<TableEnvelope, E> {
    let mut grid = shocks.unwrap_or(SHOCKS).to_vec();
    grid.sort_by(f64::total_cmp);
    if grid.is_empty() || grid.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(Error::Validation("shocks must be nonempty and distinct".into()).into());
    }
    let (unit, default_step) = if spot.is_some() {
        ("percent", 0.1)
    } else {
        ("bp", 1.0)
    };
    let step = step.unwrap_or(default_step);
    let h = spot.map_or(step, |s| s * (step / 100.));
    if !step.is_finite() || step <= 0. || h <= 0. || !(h * h).is_normal() {
        return Err(Error::Validation(
            "spot and step must be finite, positive and representable".into(),
        )
        .into());
    }
    let level = |x: f64| spot.map_or(x, |s| s * (1. + x / 100.));
    for &x in &grid {
        let (lo, mid, hi) = (level(x - step), level(x), level(x + step));
        if !(lo.is_finite() && lo < mid && mid < hi && hi.is_finite())
            || (spot.is_some() && lo <= 0.)
        {
            return Err(Error::Validation(format!(
                "invalid shock {x} {unit} with step {step}: need distinct finite levels and positive stressed spots"
            )).into());
        }
    }

    let base = reprice(0.)?;
    let currency = base.value.currency();
    let initial = base.value.amount();
    let mut marks = FxHashMap::default();
    marks.insert(0_f64.to_bits(), initial);
    let mut price = |x: f64| -> Result<f64, E> {
        let key = if x == 0. { 0 } else { x.to_bits() };
        if let Some(&pv) = marks.get(&key) {
            return Ok(pv);
        }
        let mark = reprice(x)?;
        if mark.instrument_id != base.instrument_id
            || mark.as_of != base.as_of
            || mark.value.currency() != currency
        {
            return Err(Error::Validation(format!(
                "reprice must preserve instrument_id, as_of and currency at shock {x} {unit}"
            ))
            .into());
        }
        let value = mark.value.amount();
        marks.insert(key, value);
        Ok(value)
    };

    let n = grid.len();
    let mut pv = Vec::with_capacity(n);
    let mut pnl = Vec::with_capacity(n);
    let mut delta = Vec::with_capacity(n);
    let mut gamma = Vec::with_capacity(n);
    for &x in &grid {
        let mid = price(x)?;
        let up = price(x + step)?;
        let down = price(x - step)?;
        let change = mid - initial;
        let slope = (up - down) / (2. * h);
        let curvature = ((up - mid) - (mid - down)) / (h * h);
        if ![mid, change, slope, curvature]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err(Error::Validation(format!("nonfinite risk at shock {x} {unit}")).into());
        }
        pv.push(mid);
        pnl.push(change);
        delta.push(slope);
        gamma.push(curvature);
    }
    let text =
        |name: &str, value: String| TableColumn::nullable_string_values(name, repeat_n(value, n));
    TableEnvelope::new(
        vec![
            text("instrument_id", base.instrument_id),
            text("as_of", base.as_of.to_string()),
            text("currency", currency.to_string()),
            text("shock_unit", unit.into()),
            TableColumn::nullable_finite_f64("shock", grid.iter().copied()),
            TableColumn::nullable_finite_f64("step", repeat_n(step, n)),
            TableColumn::nullable_finite_f64("spot", grid.iter().map(|&x| spot.map(|_| level(x)))),
            TableColumn::nullable_finite_f64("pv", pv),
            TableColumn::nullable_finite_f64("pnl", pnl),
            TableColumn::nullable_finite_f64("delta", delta),
            TableColumn::nullable_finite_f64("gamma", gamma),
        ],
        Default::default(),
    )
    .map_err(E::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::table::TableColumnData;
    use time::macros::date;

    fn mark(pv: f64) -> Result<ValuationResult, Error> {
        Ok(ValuationResult::stamped(
            "X",
            date!(2025 - 02 - 03),
            Money::new(pv, Currency::USD)?,
        ))
    }

    fn numbers(table: &TableEnvelope, name: &str, expected: &[Option<f64>]) {
        assert_eq!(
            table.column(name).expect("numeric column").data,
            TableColumnData::NullableFloat64(expected.to_vec())
        );
    }

    #[test]
    fn risk_ladder_spot_is_in_units_of_the_underlying() -> Result<(), Error> {
        let table = risk_ladder(
            |x| mark((200. + 2. * x).powi(2)),
            Some(200.),
            Some(&[25., -50.]),
            Some(0.5),
        )?;
        numbers(&table, "shock", &[Some(-50.), Some(25.)]);
        numbers(&table, "spot", &[Some(100.), Some(250.)]);
        numbers(&table, "pnl", &[Some(-30000.), Some(22500.)]);
        numbers(&table, "delta", &[Some(200.), Some(500.)]);
        numbers(&table, "gamma", &[Some(2.), Some(2.)]);
        Ok(())
    }

    #[test]
    fn risk_ladder_per_bp_reuses_overlapping_marks() -> Result<(), Error> {
        let mut calls = vec![];
        let table = risk_ladder(
            |x| {
                calls.push(x);
                mark(5. - 10. * x + x * x)
            },
            None,
            Some(&[1., -0., -1.]),
            None,
        )?;
        calls.sort_by(f64::total_cmp);
        assert_eq!(calls, [-2., -1., 0., 1., 2.]);
        numbers(&table, "spot", &[None; 3]);
        numbers(&table, "delta", &[Some(-12.), Some(-10.), Some(-8.)]);
        numbers(&table, "gamma", &[Some(2.); 3]);
        numbers(&table, "pnl", &[Some(11.), Some(0.), Some(-9.)]);
        Ok(())
    }

    #[test]
    fn risk_ladder_invalid_grids_fail_before_pricing() {
        for (grid, spot, step) in [
            (vec![], None, 1.),
            (vec![0., -0.], None, 1.),
            (vec![f64::INFINITY], None, 1.),
            (vec![f64::NAN], None, 1.),
            (vec![-99.], Some(100.), 1.),
            (vec![0.], Some(0.), 1.),
            (vec![1.], None, 0.),
            (vec![1e30], None, 1.),
        ] {
            let mut called = false;
            let result = risk_ladder(
                |x| {
                    called = true;
                    mark(x)
                },
                spot,
                Some(&grid),
                Some(step),
            );
            assert!(result.is_err() && !called);
        }
    }

    #[test]
    fn risk_ladder_rejects_inconsistent_marks() {
        for field in ["instrument", "currency", "date"] {
            let result = risk_ladder::<Error>(
                |x| {
                    let mut m = mark(x)?;
                    if x != 0. {
                        match field {
                            "instrument" => m.instrument_id = "Y".to_owned(),
                            "currency" => m.value = Money::new(x, Currency::EUR)?,
                            _ => m.as_of = date!(2025 - 02 - 04),
                        }
                    }
                    Ok(m)
                },
                None,
                None,
                None,
            );
            assert!(matches!(result, Err(Error::Validation(_))));
        }
    }
}
