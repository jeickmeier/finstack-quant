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
    use crate::instruments::equity::{equity_option::EquityOption, spot::Equity};
    use crate::instruments::fixed_income::bond::Bond;
    use crate::instruments::{Instrument, PricingOptions};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurface, VolSurfaceAxis};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::table::TableColumnData;
    use finstack_quant_core::types::Rate;
    use finstack_quant_valuations_core::metrics::{
        bump_discount_curve_parallel, bump_scalar_price,
    };
    use time::macros::date;

    fn numbers(table: &TableEnvelope, name: &str, expected: &[f64]) {
        let TableColumnData::NullableFloat64(values) =
            &table.column(name).expect("numeric column").data
        else {
            panic!("expected nullable float column: {name}");
        };
        assert_eq!(values.len(), expected.len(), "{name}");
        // Allow cancellation when differencing million-dollar marks.
        for (actual, &target) in values.iter().zip(expected) {
            assert!(
                (actual.expect("numeric value") - target).abs() < 1e-8,
                "{name}: {actual:?} vs {target}"
            );
        }
    }

    #[test]
    fn risk_ladder_spot_is_in_units_of_the_underlying() -> Result<(), Error> {
        let option = EquityOption::example()?;
        let day = date!(2023 - 06 - 22);
        let clock = VolatilityClock::new(day, DayCount::Act365F, DayCountContextState::default())?;
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", day, 0.0, DayCount::Act365F)?)?
            .insert_price(
                "EQUITY-SPOT",
                MarketScalar::price(Money::from((4_500_i64, Currency::USD))),
            )
            .insert_price("EQUITY-DIVYIELD", MarketScalar::unitless(0.0)?)
            .insert_surface(
                VolSurface::flat(
                    "EQUITY-VOL",
                    0.2,
                    VolSurfaceAxis::Strike,
                    VolQuoteType::BlackLognormal,
                )?
                .with_expiry_clock(clock),
            );
        let table = risk_ladder(
            |pct| {
                let shifted = bump_scalar_price(
                    &market,
                    "EQUITY-SPOT",
                    Rate::from_percent(pct)?.as_decimal(),
                )?;
                option.price_with_metrics(&shifted, day, &[], PricingOptions::default())
            },
            Some(4500.),
            Some(&[25., -50., 0.]),
            Some(0.5),
        )?;
        // Offline QuantLib 1.43 BlackCalculator. 365 days to expiry, USD
        // 4500 strike, 100 calls. Spot slopes and curvature use $22.50 steps.
        numbers(&table, "shock", &[-50., 0., 25.]);
        numbers(&table, "spot", &[2250., 4500., 5625.]);
        numbers(
            &table,
            "pv",
            &[
                4.243_990_896_325_711,
                35_845.053_549_326_08,
                119_170.853_511_808_63,
            ],
        );
        numbers(
            &table,
            "pnl",
            &[-35_840.809_558_429_755, 0., 83_325.799_962_482_55],
        );
        numbers(
            &table,
            "delta",
            &[
                0.038_352_514_633_865_915,
                53.981_543_431_234_28,
                88.793_578_851_284_44,
            ],
        );
        numbers(
            &table,
            "gamma",
            &[
                0.000_308_016_091_580_145_15,
                0.044_103_886_055_771_584,
                0.016_937_103_605_093_32,
            ],
        );
        Ok(())
    }

    #[test]
    fn risk_ladder_per_bp_reuses_overlapping_marks() -> Result<(), Error> {
        let bond = Bond::example()?;
        let day = date!(2025 - 01 - 02);
        let market = MarketContext::new().insert(DiscountCurve::flat(
            "USD-TREASURY",
            day,
            0.04,
            DayCount::Act365F,
        )?)?;
        let mut calls = vec![];
        let table = risk_ladder(
            |bp| {
                calls.push(bp);
                let shifted = bump_discount_curve_parallel(&market, &bond.discount_curve_id, bp)?;
                bond.price_with_metrics(&shifted, day, &[], PricingOptions::default())
            },
            None,
            Some(&[1., -0., -1.]),
            None,
        )?;
        calls.sort_by(f64::total_cmp);
        assert_eq!(calls, [-2., -1., 0., 1., 2.]);
        assert_eq!(
            table.column("spot").expect("spot").data,
            TableColumnData::NullableFloat64(vec![None; 3])
        );
        // Offline 48-digit Decimal DCF of $21,250 semiannual coupons and
        // $1m principal on QuantLib US settlement dates, ACT/365F, ±1 bp.
        numbers(
            &table,
            "pv",
            &[
                1_035_911.485_089_273_5,
                1_035_137.611_353_798,
                1_034_364.393_647_512_4,
            ],
        );
        numbers(
            &table,
            "delta",
            &[
                -774.202_037_401_238_5,
                -773.545_720_880_554_8,
                -772.889_978_766_530_7,
            ],
        );
        numbers(
            &table,
            "gamma",
            &[
                0.656_603_851_403_388_2,
                0.656_029_189_963_918_1,
                0.655_455_038_084_276_5,
            ],
        );
        numbers(
            &table,
            "pnl",
            &[773.873_735_475_536_8, 0., -773.217_706_285_572_8],
        );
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
                |_| {
                    called = true;
                    Err(Error::Validation("unexpected reprice".into()))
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
        let day = date!(2025 - 02 - 03);
        let price = |id: &str, currency, as_of| {
            let instrument =
                Equity::new(id, "AAPL", currency, currency.to_string()).with_spot_id("AAPL-SPOT");
            let market = MarketContext::new().insert_price(
                "AAPL-SPOT",
                MarketScalar::price(Money::from((200_i64, currency))),
            );
            instrument
                .price_with_metrics(&market, as_of, &[], PricingOptions::default())
                .expect("equity mark")
        };
        let base = price("X", Currency::USD, day);
        for other in [
            price("Y", Currency::USD, day),
            price("X", Currency::EUR, day),
            price("X", Currency::USD, date!(2025 - 02 - 04)),
        ] {
            let result = risk_ladder::<Error>(
                |x| {
                    Ok(if x == 0.0 {
                        base.clone()
                    } else {
                        other.clone()
                    })
                },
                None,
                None,
                None,
            );
            assert!(
                matches!(result, Err(Error::Validation(message)) if message.contains("reprice must preserve"))
            );
        }
    }
}
