//! Volatility surface shock adapter.
//!
//! Surface shocks are **sticky-strike** multiplicative moves on the stored
//! `(expiry, secondary_value)` grid. They do not re-mark along a sticky-delta
//! convention.
//!
//! Apply the shock without repair. Elect diagnostics separately on the
//! delivered surface, with matching forwards and explicit tolerances.
//! Exactly -100% sets selected annual sigma to zero.

use super::effect::ScenarioEffect;
use crate::context::ExecutionContext;
use crate::error::{Error, Result};
use crate::spec::coordinates::NodeCoordinate;
use crate::warning::Warning;
use crate::{ShockMagnitude, ShockUnit, VolCellChange, VolSurfaceFilter};
use finstack_quant_core::market_data::bumps::BumpSpec;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::types::CurveId;

pub(crate) fn expiry_years(
    surface: &VolSurface,
    label: &str,
    as_of: finstack_quant_core::dates::Date,
) -> Result<f64> {
    let selector = NodeCoordinate::parse(label)?;
    if let NodeCoordinate::Time(t) = selector {
        return Ok(t);
    }
    let clock = surface.expiry_clock().ok_or_else(|| {
        Error::Validation(format!(
            "Volatility surface '{}' requires an expiry_clock for '{label}'",
            surface.id()
        ))
    })?;
    if matches!(selector, NodeCoordinate::Tenor { origin: None, .. })
        && clock.get_reference_date() != as_of
    {
        return Err(Error::Validation(format!(
            "Surface '{}' expiry_clock reference date ({}) disagrees with execution date ({as_of}) for tenor '{label}'",
            surface.id(),
            clock.get_reference_date()
        )));
    }
    Ok(clock.expiry_time(selector.resolve(as_of)?)?)
}

/// The core kernel has already admitted exact distinct coordinates. Use the
/// same binary64 identities to extract evidence, including unchanged cells.
fn selected_cells(
    source: &VolSurface,
    updated: &VolSurface,
    expiries: Option<&[f64]>,
    secondary: Option<&[f64]>,
) -> Vec<VolCellChange> {
    let keys = |values: &[f64]| {
        values
            .iter()
            .map(|v| v.to_bits())
            .collect::<finstack_quant_core::FxHashSet<_>>()
    };
    let rows = expiries.map(keys);
    let columns = secondary.map(keys);
    source
        .grid_points()
        .zip(updated.vols())
        .filter(|((expiry, coordinate, _), _)| {
            rows.as_ref().is_none_or(|r| r.contains(&expiry.to_bits()))
                && columns
                    .as_ref()
                    .is_none_or(|c| c.contains(&coordinate.to_bits()))
        })
        .map(
            |((expiry_years, secondary_value, before), &after)| VolCellChange {
                expiry_years,
                secondary_value,
                before,
                after,
            },
        )
        .collect()
}

pub(crate) fn sigma_factor(vol_surface_id: &CurveId, pct: f64) -> Result<f64> {
    if !pct.is_finite() {
        return Err(Error::Validation(format!(
            "Volatility shock percentage for '{}' must be finite (got {pct})",
            vol_surface_id.as_str()
        )));
    }
    let factor = (100.0 + pct) / 100.0;
    if !factor.is_finite() || factor < 0.0 {
        return Err(Error::Validation(format!(
            "Volatility shock percentage {pct:.1}% for '{}' implies invalid scaling factor \
             {factor}; minimum permitted volatility shock is -100%",
            vol_surface_id.as_str()
        )));
    }

    Ok(factor)
}

/// Generate a single checked volatility replacement and its delivery evidence.
pub(crate) fn vol_effects(
    vol_surface_id: &CurveId,
    expiries: Option<&[String]>,
    secondary: Option<&VolSurfaceFilter>,
    pct: f64,
    ctx: &ExecutionContext,
) -> Result<Vec<ScenarioEffect>> {
    let factor = sigma_factor(vol_surface_id, pct)?;
    let surface = ctx.market.get_surface(vol_surface_id.as_str()).map_err(|err| {
        let source_kind = if ctx.market.get_vol_cube(vol_surface_id.as_str()).is_ok() {
            "VolCube"
        } else if ctx.market.get_fx_delta_vol_surface(vol_surface_id.as_str()).is_ok() {
            "FxDeltaVolSurface"
        } else {
            return err;
        };
        finstack_quant_core::Error::Validation(format!(
            "Cannot apply scenario volatility shock to '{vol_surface_id}': registered as {source_kind}, which does not support VolSurface grid bumps"
        ))
    })?;

    if let Some(filter) = secondary {
        surface.require_secondary_axis(filter.axis)?;
    }
    let exp_years = expiries
        .map(|labels| {
            labels
                .iter()
                .map(|label| expiry_years(&surface, label, ctx.as_of))
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?;
    let values = secondary.map(|filter| filter.values.as_slice());
    let updated =
        surface.apply_bucket_bump(exp_years.as_deref(), values, BumpSpec::multiplier(factor))?;
    let cells = selected_cells(&surface, &updated, exp_years.as_deref(), values);
    let empty = cells.is_empty();
    let shock = ShockMagnitude::VolBucket {
        expiries_years: exp_years,
        secondary: secondary.cloned(),
        axis: surface.secondary_axis(),
        quote_type: surface.quote_type(),
        flat: surface.is_flat(),
        cells,
        factor,
        value: pct,
        unit: ShockUnit::Percent,
    };
    let mut effects = vec![ScenarioEffect::UpdateVolSurface {
        surface: std::sync::Arc::new(updated),
        shock: Box::new(shock),
    }];

    if empty {
        effects.push(ScenarioEffect::Warning(
            Warning::VolSurfaceBucketEmptySelection {
                vol_surface_id: vol_surface_id.as_str().to_string(),
            },
        ));
    }

    Ok(effects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::{Date, DayCount, DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    use time::macros::date;

    fn test_clock(as_of: Date) -> VolatilityClock {
        VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
            .expect("valid Act/365F clock")
    }

    // Independent ACT/365F coordinates for Jan 1 to Apr 1 and Jul 1, 2025.
    const THREE_MONTHS: f64 = 0.2465753424657534; // 90 days
    const SIX_MONTHS: f64 = 0.4958904109589041; // 181 days

    fn strike_black_surface(
        id: &str,
        expiries: &[f64],
        strikes: &[f64],
        rows: &[&[f64]],
        clock: Option<VolatilityClock>,
    ) -> VolSurface {
        let mut builder = VolSurface::builder(id)
            .expiries(expiries)
            .secondary_values(strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol);
        if let Some(c) = clock {
            builder = builder.expiry_clock(c);
        }
        for row in rows {
            builder = builder.row(row);
        }
        builder.build().expect("valid strike Black VolSurface")
    }

    #[test]
    fn surface_shock_selects_exact_source_and_preserves_positive_boundary_factor()
    -> crate::error::Result<()> {
        use crate::engine::ScenarioEngine;
        use crate::spec::{OperationSpec, ScenarioSpec};
        use finstack_quant_core::market_data::surfaces::{SabrParameterData, VolCube};

        let as_of = date!(2025 - 01 - 01);
        let surface = strike_black_surface("VOL", &[0.5], &[100.0], &[&[0.20]], None);
        let sabr = SabrParameterData::new(0.2, 0.5, 0.3, -0.2, None)?;
        let cube = VolCube::from_grid("VOL", &[1.0], &[5.0], &[sabr], &[0.03])?;
        let mut market = MarketContext::new()
            .insert_surface(surface)
            .insert_vol_cube(cube);
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        let pct = (-100.0_f64).next_up();
        let scenario = ScenarioSpec {
            id: "stress_sigma".into(),
            operations: vec![OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "VOL".into(),
                pct,
            }],
            ..Default::default()
        };
        ScenarioEngine::default().apply(&scenario, &mut ctx)?;
        let expected = 2.842170943040401e-17;
        assert!(expected > 0.0);
        assert_eq!(market.get_surface("VOL")?.vols(), &[expected]);
        assert_eq!(market.get_vol_cube("VOL")?.forwards(), &[0.03]);
        Ok(())
    }

    #[test]
    fn test_vol_surface_parallel_pct_integration() -> crate::error::Result<()> {
        use crate::engine::ScenarioEngine;
        use crate::spec::{OperationSpec, ScenarioSpec};

        let surface = strike_black_surface("VOL", &[0.5, 1.0], &[100.0], &[&[0.20], &[0.22]], None);
        let mut market = MarketContext::new().insert_surface(surface);
        let mut model = finstack_quant_statements::types::FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                vec![],
            )
            .expect("valid period plan"),
        );

        let scenario = ScenarioSpec {
            id: "vol_parallel".into(),
            name: None,
            description: None,
            operations: vec![OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "VOL".into(),
                pct: 10.0,
            }],
            priority: 0,
            template_lineage: Vec::new(),
            resolution_mode: Default::default(),
        };

        let engine = ScenarioEngine::default();
        {
            let mut ctx = ExecutionContext {
                market: &mut market,
                model: Some(&mut model),
                instruments: None,
                calendar: None,
                as_of: date!(2025 - 01 - 01),
            };
            let report = engine.apply(&scenario, &mut ctx)?;
            assert_eq!(report.operations_applied, 1);
        }

        let bumped = market.get_surface("VOL")?;
        let v_05 = finstack_quant_models::volatility::get_surface_vol(&bumped, 0.5, 100.0)?;
        let v_10 = finstack_quant_models::volatility::get_surface_vol(&bumped, 1.0, 100.0)?;
        assert!((v_05 - 0.22).abs() < 1e-10);
        assert!((v_10 - 0.242).abs() < 1e-10);
        Ok(())
    }

    /// Shock a 3x3 surface with one operation and return the stored vol grid.
    fn shocked_vols(operation: crate::spec::OperationSpec) -> crate::error::Result<Vec<f64>> {
        use crate::engine::ScenarioEngine;
        use crate::spec::ScenarioSpec;

        let surface = strike_black_surface(
            "VOL",
            &[0.25, 0.5, 1.0],
            &[90.0, 100.0, 110.0],
            &[
                &[0.27, 0.21, 0.23],
                &[0.26, 0.205, 0.225],
                &[0.25, 0.2, 0.22],
            ],
            None,
        );
        let mut market = MarketContext::new().insert_surface(surface);
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: date!(2025 - 01 - 01),
        };
        let scenario = ScenarioSpec {
            id: "vol".into(),
            operations: vec![operation],
            ..Default::default()
        };
        ScenarioEngine::default().apply(&scenario, &mut ctx)?;
        Ok(market.get_surface("VOL")?.vols().to_vec())
    }

    /// A parallel surface shock is the bucket shock over every expiry and
    /// strike: the stored vols are bit-identical, not merely close.
    #[test]
    fn parallel_shock_equals_unfiltered_bucket_shock_bit_for_bit() -> crate::error::Result<()> {
        use crate::spec::OperationSpec;

        // Independent decimal products of the nine input quotes and
        // factors 0, .50, .90, 1, 1.075 and 1.40 (SCENARIOS-009).
        // 2e-16 in annual sigma covers input conversion and multiplication
        // rounding for these quotes below .40. Wipeout is exact.
        for (pct, expected) in [
            (-100.0, [0.0; 9]),
            (
                -50.0,
                [
                    0.135, 0.105, 0.115, 0.130, 0.1025, 0.1125, 0.125, 0.10, 0.110,
                ],
            ),
            (
                -10.0,
                [
                    0.243, 0.189, 0.207, 0.234, 0.1845, 0.2025, 0.225, 0.18, 0.198,
                ],
            ),
            (0.0, [0.27, 0.21, 0.23, 0.26, 0.205, 0.225, 0.25, 0.2, 0.22]),
            (
                7.5,
                [
                    0.29025, 0.22575, 0.24725, 0.27950, 0.220375, 0.241875, 0.26875, 0.2150,
                    0.23650,
                ],
            ),
            (
                40.0,
                [
                    0.378, 0.294, 0.322, 0.364, 0.2870, 0.3150, 0.350, 0.28, 0.308,
                ],
            ),
        ] {
            let parallel = shocked_vols(OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "VOL".into(),
                pct,
            })?;
            let bucket = shocked_vols(OperationSpec::VolSurfaceBucketPct {
                vol_surface_id: "VOL".into(),
                expiries: None,
                secondary: None,
                pct,
            })?;
            for quotes in [&parallel, &bucket] {
                assert_eq!(quotes.len(), expected.len());
                for (&actual, reference) in quotes.iter().zip(expected) {
                    if reference == 0.0 {
                        assert_eq!(actual, 0.0);
                    } else {
                        assert!((actual - reference).abs() <= 2e-16);
                    }
                }
            }
            let parallel_bits: Vec<u64> = parallel.iter().map(|vol| vol.to_bits()).collect();
            let bucket_bits: Vec<u64> = bucket.iter().map(|vol| vol.to_bits()).collect();
            assert_eq!(parallel_bits, bucket_bits, "pct = {pct}");
        }
        Ok(())
    }

    /// Under SCENARIOS-009 / CORE-MARKET-14, -100% stress zeroes stored vols
    /// cleanly, while pct < -100% is rejected outright.
    #[test]
    fn parallel_and_bucket_minus_100_zero_vols_and_below_minus_100_rejected()
    -> crate::error::Result<()> {
        use crate::engine::ScenarioEngine;
        use crate::spec::{OperationSpec, ScenarioSpec};

        let as_of = date!(2025 - 01 - 01);
        let clock = test_clock(as_of);
        let t_3m = THREE_MONTHS;
        let t_6m = SIX_MONTHS;
        let surface = strike_black_surface(
            "VOL",
            &[t_3m, t_6m],
            &[100.0],
            &[&[0.20], &[0.22]],
            Some(clock),
        );

        let mut market_parallel = MarketContext::new().insert_surface(surface.clone());
        let mut ctx_parallel = ExecutionContext {
            market: &mut market_parallel,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        let parallel_scenario = ScenarioSpec {
            id: "zero_parallel".into(),
            operations: vec![OperationSpec::VolSurfaceParallelPct {
                vol_surface_id: "VOL".into(),
                pct: -100.0,
            }],
            ..Default::default()
        };
        ScenarioEngine::default().apply(&parallel_scenario, &mut ctx_parallel)?;
        assert_eq!(market_parallel.get_surface("VOL")?.vols(), &[0.0, 0.0]);

        let vol_surface_id = CurveId::from("VOL");
        let mut market_bucket = MarketContext::new().insert_surface(surface);
        let ctx_bucket = ExecutionContext {
            market: &mut market_bucket,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        let bucket_effects = vol_effects(
            &vol_surface_id,
            Some(&["6M".to_string()]),
            None,
            -100.0,
            &ctx_bucket,
        )?;
        // A zero quote after a positive earlier expiry is allowed. Only the
        // separately requested fixed-strike heuristic reports the fall.
        let [ScenarioEffect::UpdateVolSurface { surface, .. }] = bucket_effects.as_slice() else {
            return Err(Error::Validation("expected only a grid replacement".into()));
        };
        assert_eq!(surface.vols(), &[0.20, 0.0]);
        let violations = surface.calendar_violations();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].later_total_variance, 0.0);

        let err = vol_effects(&vol_surface_id, None, None, -100.1, &ctx_bucket)
            .expect_err("pct < -100% must be rejected");
        assert!(err.to_string().contains("-100%"));
        Ok(())
    }

    #[test]
    fn tenor_shocks_require_matching_clock_and_exact_expiries() {
        let as_of = date!(2025 - 01 - 01);
        let id = CurveId::from("VOL");

        // No clock attached -> error
        let no_clock_surface =
            strike_black_surface("VOL", &[0.25, 0.5], &[100.0], &[&[0.20], &[0.22]], None);
        let mut market = MarketContext::new().insert_surface(no_clock_surface);
        let ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        let err = vol_effects(&id, Some(&["6M".to_string()]), None, 10.0, &ctx)
            .expect_err("tenor bucket shock without expiry_clock must fail closed");
        assert!(err.to_string().contains("expiry_clock"));

        // Mismatched reference_date -> error
        let wrong_clock = test_clock(date!(2025 - 02 - 01));
        let wrong_ref_surface = strike_black_surface(
            "VOL",
            &[SIX_MONTHS],
            &[100.0],
            &[&[0.20]],
            Some(wrong_clock),
        );
        let mut market = MarketContext::new().insert_surface(wrong_ref_surface);
        let ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        let err = vol_effects(&id, Some(&["6M".to_string()]), None, 10.0, &ctx)
            .expect_err("mismatched expiry_clock reference_date must fail closed");
        assert!(err.to_string().contains("disagrees"));

        // Matching clock but non-matching grid coordinate -> error (no snapping)
        let right_clock = test_clock(as_of);
        let non_matching = strike_black_surface(
            "VOL",
            &[0.5], // not clock("6M") = 181/365
            &[100.0],
            &[&[0.20]],
            Some(right_clock),
        );
        let mut market = MarketContext::new().insert_surface(non_matching);
        let ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        vol_effects(&id, Some(&["6M".to_string()]), None, 10.0, &ctx)
            .expect_err("inexact tenor mapping must fail closed without snapping");
    }

    #[test]
    fn empty_bucket_selector_emits_warning_and_tenor_axis_rejects_strike_filters()
    -> crate::error::Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let id = CurveId::from("VOL");

        // An explicit empty strike selector emits a no-effect diagnostic.
        let normal_strike = VolSurface::builder("VOL")
            .expiries(&[0.25, 0.5])
            .secondary_values(&[100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::Normal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.0080])
            .row(&[0.0040])
            .build()?;
        let mut market = MarketContext::new().insert_surface(normal_strike);
        let ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        let effects = vol_effects(
            &id,
            None,
            Some(&VolSurfaceFilter {
                axis: VolSurfaceAxis::Strike,
                values: vec![],
            }),
            5.0,
            &ctx,
        )?;
        assert!(effects.iter().any(|e| matches!(
            e,
            ScenarioEffect::Warning(Warning::VolSurfaceBucketEmptySelection { .. })
        )));

        // Tenor-axis surface rejects strike filters
        let tenor_surface = VolSurface::builder("VOL")
            .expiries(&[0.5, 1.0])
            .secondary_values(&[1.0, 2.0])
            .secondary_axis(VolSurfaceAxis::Tenor)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.25, 0.24])
            .row(&[0.20, 0.19])
            .build()?;
        let mut market = MarketContext::new().insert_surface(tenor_surface);
        let ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        vol_effects(
            &id,
            None,
            Some(&VolSurfaceFilter {
                axis: VolSurfaceAxis::Strike,
                values: vec![1.0],
            }),
            5.0,
            &ctx,
        )
        .expect_err("strike filter on Tenor secondary_axis must fail");
        Ok(())
    }

    /// M7: a 6M/1Y column at 20%/22% with +60% on 6M. With 6M = 181/365 on
    /// the Act/365F clock, total variance at 6M is 0.32² × 181/365 =
    /// 0.0507792 > 0.22² × 1 = 0.0484 at 1Y: one fixed-strike finding.
    #[test]
    fn vol_bucket_fixed_strike_heuristic_is_separate() -> crate::error::Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let clock = test_clock(as_of);
        let (t6m, t1y) = (SIX_MONTHS, 1.0);
        let surface = strike_black_surface(
            "VOL",
            &[t6m, t1y],
            &[100.0],
            &[&[0.20], &[0.22]],
            Some(clock),
        );
        let mut market = MarketContext::new().insert_surface(surface);
        let ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        let effects = vol_effects(
            &CurveId::from("VOL"),
            Some(&["6M".to_string()]),
            None,
            60.0,
            &ctx,
        )?;
        let [ScenarioEffect::UpdateVolSurface { surface, .. }] = effects.as_slice() else {
            return Err(Error::Validation("expected only a grid replacement".into()));
        };
        let violations = surface.calendar_violations();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].secondary_value, 100.0);
        let earlier = violations[0].earlier_total_variance;
        let later = violations[0].later_total_variance;
        assert!((earlier - 0.05077917808219178).abs() < 1e-12, "{earlier}");
        assert!((later - 0.0484).abs() < 1e-12, "{later}");
        Ok(())
    }

    /// A tenor-axis (swaption) surface whose σ²t falls at long expiries takes
    /// a parallel +10% shock with no calendar warning: a column there is a
    /// fixed underlying tenor, not a strike.
    #[test]
    fn tenor_axis_surface_shock_does_not_warn_calendar() -> crate::error::Result<()> {
        let surface = VolSurface::builder("SWPN")
            .expiries(&[20.0, 30.0])
            .secondary_values(&[10.0])
            .secondary_axis(VolSurfaceAxis::Tenor)
            .quote_type(VolQuoteType::Normal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.0060])
            .row(&[0.0045])
            .build()?;
        let mut market = MarketContext::new().insert_surface(surface);
        let ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: date!(2025 - 01 - 01),
        };
        let effects = vol_effects(&CurveId::from("SWPN"), None, None, 10.0, &ctx)?;
        assert!(
            !effects
                .iter()
                .any(|e| matches!(e, ScenarioEffect::Warning(_))),
            "{effects:?}"
        );
        Ok(())
    }
}
