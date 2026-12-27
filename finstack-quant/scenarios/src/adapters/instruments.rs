//! Instrument-level shock adapters.
//!
//! Applies price and spread shocks to instrument collections via typed scenario
//! pricing overrides. A matched instrument whose pricer cannot honour the shock
//! (no scenario overrides for a price shock; `scenario_spread_shock_supported()`
//! false for a spread shock) is left unchanged, is not counted as applied, and
//! raises [`Warning::InstrumentShockNotApplied`].

use crate::error::{Error, Result};
use crate::warning::{UnresolvedTargetKind, Warning};
use finstack_quant_core::types::Attributes;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::instrument_json_of;
use finstack_quant_valuations::pricer::InstrumentType;

/// Result of applying one instrument shock.
pub(crate) struct InstrumentShockOutcome {
    /// Number of instruments mutated by the shock.
    pub(crate) count: usize,
    /// Zero-based portfolio indices of the mutated instruments.
    pub(crate) changed_indices: Vec<usize>,
    /// Non-fatal warnings raised while routing the shock.
    pub(crate) warnings: Vec<Warning>,
}

fn accumulate_optional_shock(current: Option<f64>, raw_value: f64, kind: ShockKind) -> Result<f64> {
    let current = current.unwrap_or(0.0);
    let result = match kind {
        ShockKind::Price => {
            const MAX_RELATIVE_FACTOR_ERROR: f64 = 1e-9;
            if !current.is_finite() || current < -1.0 {
                return Err(Error::Validation(format!(
                    "existing scenario_price_shock_decimal ({current}) must be finite and >= -1.0"
                )));
            }
            if !raw_value.is_finite() || raw_value < -100.0 {
                return Err(Error::Validation(format!(
                    "price shock ({raw_value}%) must be finite and >= -100.0%"
                )));
            }
            let cur_factor = 1.0 + current;
            let step_factor = (100.0 + raw_value) / 100.0;
            if cur_factor == 0.0 || step_factor == 0.0 {
                -1.0
            } else {
                let (target_factor, result) = if current == 0.0 {
                    (step_factor, raw_value / 100.0)
                } else {
                    let target_factor = cur_factor * step_factor;
                    (target_factor, target_factor - 1.0)
                };
                let reconstructed = 1.0 + result;
                if !target_factor.is_finite()
                    || target_factor <= 0.0
                    || !result.is_finite()
                    || !reconstructed.is_finite()
                    || reconstructed <= 0.0
                    || (reconstructed - target_factor).abs()
                        > MAX_RELATIVE_FACTOR_ERROR * target_factor
                {
                    return Err(Error::Validation(format!(
                        "price shock {raw_value}% onto {current} yields a residual price factor \
                         ({target_factor:.17e}) that cannot be accurately represented in \
                         scenario_price_shock_decimal"
                    )));
                }
                result
            }
        }
        ShockKind::Spread => current + raw_value,
    };
    if !result.is_finite() {
        return Err(Error::Validation(format!(
            "accumulated {} shock is non-finite ({result})",
            kind.label()
        )));
    }
    Ok(result)
}

/// Kind of instrument shock: price (percent) or spread (bp).
#[derive(Clone, Copy)]
pub(crate) enum ShockKind {
    /// Percentage price shock.
    Price,
    /// Additive spread shock in basis points.
    Spread,
}

impl ShockKind {
    fn label(self) -> &'static str {
        match self {
            ShockKind::Price => "price",
            ShockKind::Spread => "spread",
        }
    }
}

/// Apply a shock to every instrument matching `matcher`.
fn apply_shock<M>(
    instruments: &mut [Box<dyn Instrument>],
    matcher: M,
    kind: ShockKind,
    raw_value: f64,
) -> Result<InstrumentShockOutcome>
where
    M: Fn(&dyn Instrument) -> bool,
{
    let mut changed_indices = Vec::new();
    let mut warnings = Vec::new();

    for (index, instrument) in instruments.iter_mut().enumerate() {
        let changed =
            apply_shock_to_instrument(instrument, &matcher, kind, raw_value, &mut warnings)?;
        if changed > 0 {
            changed_indices.push(index);
        }
    }

    Ok(InstrumentShockOutcome {
        count: changed_indices.len(),
        changed_indices,
        warnings,
    })
}

/// Apply at the first matching node on each instrument branch.
///
/// A matching composite receives the shock once and stops descent. Otherwise
/// its self-contained legs are rebuilt recursively with unchanged quantities,
/// so scenario application cannot trigger a rebalance. A leg that cannot be
/// rebuilt fails the shock: skipping it would stress only part of the composite.
fn apply_shock_to_instrument<M>(
    instrument: &mut Box<dyn Instrument>,
    matcher: &M,
    kind: ShockKind,
    raw_value: f64,
    warnings: &mut Vec<Warning>,
) -> Result<usize>
where
    M: Fn(&dyn Instrument) -> bool,
{
    if matcher(instrument.as_ref()) {
        return Ok(usize::from(apply_shock_to_matching_instrument(
            instrument.as_mut(),
            kind,
            raw_value,
            warnings,
        )?));
    }

    let Some(composite) = instrument
        .as_any_mut()
        .downcast_mut::<finstack_quant_valuations::instruments::composite::CompositeInstrument>(
    ) else {
        return Ok(0);
    };

    // Composite cloning preserves frozen state and overrides while clearing
    // its boxed-leg cache. Mutate this distinct definition, then replace the
    // original only when a descendant actually changed.
    let mut rebuilt = composite.clone();
    let mut changed = 0usize;
    for leg in &mut rebuilt.spec.legs {
        let leg_error = |reason: &str| {
            Error::Validation(format!(
                "Cannot apply a {} shock to composite '{}': leg '{}' {reason}",
                kind.label(),
                composite.spec.id,
                leg.instrument_id
            ))
        };
        let mut child = leg
            .instrument
            .as_ref()
            .clone()
            .into_boxed()
            .map_err(|error| leg_error(&format!("does not build: {error}")))?;
        let child_changed =
            apply_shock_to_instrument(&mut child, matcher, kind, raw_value, warnings)?;
        if child_changed == 0 {
            continue;
        }
        *leg.instrument = instrument_json_of(child.as_ref())
            .ok_or_else(|| leg_error("has no registered instrument definition"))?;
        changed += child_changed;
    }
    if changed > 0 {
        *instrument = Box::new(rebuilt);
    }
    Ok(changed)
}

/// Route a shock to a matched instrument's scenario pricing overrides.
///
/// Returns whether the shock was applied. An instrument whose pricer cannot
/// honour it is left unchanged and records [`Warning::InstrumentShockNotApplied`].
fn apply_shock_to_matching_instrument(
    instrument: &mut dyn Instrument,
    kind: ShockKind,
    raw_value: f64,
    warnings: &mut Vec<Warning>,
) -> Result<bool> {
    let supported = match kind {
        ShockKind::Price => true,
        ShockKind::Spread => instrument.scenario_spread_shock_supported(),
    };
    let overrides = if supported {
        instrument.get_scenario_pricing_overrides_mut()
    } else {
        None
    };
    if let Some(overrides) = overrides {
        let slot = match kind {
            ShockKind::Price => &mut overrides.scenario_price_shock_decimal,
            ShockKind::Spread => &mut overrides.scenario_spread_shock_bp,
        };
        *slot = Some(accumulate_optional_shock(*slot, raw_value, kind)?);
        return Ok(true);
    }
    warnings.push(Warning::InstrumentShockNotApplied {
        shock_kind: kind.label().to_string(),
        inst_type: instrument.key(),
        instrument_id: instrument.id().to_string(),
    });
    Ok(false)
}

/// Which instruments an instrument shock targets.
pub(crate) enum InstrumentFilter<'a> {
    /// Instruments whose type is in the list.
    Types(&'a [InstrumentType]),
    /// Instruments whose metadata matches every pair (AND, case-insensitive).
    Attrs(&'a indexmap::IndexMap<String, String>),
}

/// Apply a price (percent) or spread (bp) shock to the instruments selected by `filter`.
///
/// A filter that matches no instrument records
/// [`Warning::UnresolvedTarget`]. A composite leg that cannot be rebuilt with
/// the shock is an error.
pub(crate) fn apply_instrument_shock(
    instruments: &mut [Box<dyn Instrument>],
    filter: InstrumentFilter<'_>,
    kind: ShockKind,
    raw_value: f64,
) -> Result<InstrumentShockOutcome> {
    let (mut outcome, target_kind, target) = match filter {
        InstrumentFilter::Types(types) => (
            apply_shock(
                instruments,
                |inst| types.contains(&inst.key()),
                kind,
                raw_value,
            )?,
            UnresolvedTargetKind::InstrumentTypes,
            types
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
        ),
        InstrumentFilter::Attrs(attrs) => {
            let filters = normalise_filters(attrs);
            (
                apply_shock(
                    instruments,
                    |inst| matches_attr_filter(inst.attributes(), &filters),
                    kind,
                    raw_value,
                )?,
                UnresolvedTargetKind::InstrumentAttrs,
                attrs
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        }
    };
    // Every matched instrument either changes or records a not-applied
    // warning, so no change and no warning means nothing matched.
    if outcome.count == 0 && outcome.warnings.is_empty() {
        outcome.warnings.push(Warning::UnresolvedTarget {
            target_kind,
            target,
        });
    }
    Ok(outcome)
}

fn matches_attr_filter(attrs: &Attributes, filters: &[(String, String)]) -> bool {
    filters.iter().all(|(key, value)| {
        attrs
            .meta
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case(key) && v.eq_ignore_ascii_case(value))
    })
}

fn normalise_filters(attrs: &indexmap::IndexMap<String, String>) -> Vec<(String, String)> {
    attrs
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.to_lowercase()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_valuations::instruments::composite::CompositeInstrument;

    #[test]
    fn sequential_price_losses_compound_and_spreads_remain_additive() {
        let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(
            finstack_quant_valuations::instruments::fixed_income::bond::Bond::example()
                .expect("bond"),
        )];
        for _ in 0..2 {
            apply_instrument_shock(
                &mut instruments,
                InstrumentFilter::Types(&[InstrumentType::Bond]),
                ShockKind::Price,
                -60.0,
            )
            .expect("price shock");
            apply_instrument_shock(
                &mut instruments,
                InstrumentFilter::Types(&[InstrumentType::Bond]),
                ShockKind::Spread,
                25.0,
            )
            .expect("spread shock");
        }
        let overrides = instruments[0]
            .get_scenario_pricing_overrides()
            .expect("overrides");
        let shock = overrides.scenario_price_shock_decimal.expect("price shock");
        assert!((shock - (-0.84)).abs() < 1e-12);
        assert_eq!(overrides.scenario_spread_shock_bp, Some(50.0));
    }

    #[test]
    fn type_shock_descends_into_composite_without_rebalancing() {
        let composite = CompositeInstrument::example().expect("composite example should build");
        let quantities: Vec<f64> = composite
            .state
            .resolved_legs
            .iter()
            .map(|leg| leg.quantity)
            .collect();
        let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(composite)];

        let outcome = apply_instrument_shock(
            &mut instruments,
            InstrumentFilter::Types(&[InstrumentType::Equity]),
            ShockKind::Price,
            10.0,
        )
        .expect("leg shock");
        assert_eq!(outcome.count, 1);
        let shocked = instruments[0]
            .as_any()
            .downcast_ref::<CompositeInstrument>()
            .expect("root should remain a composite");
        assert_eq!(
            quantities,
            shocked
                .state
                .resolved_legs
                .iter()
                .map(|leg| leg.quantity)
                .collect::<Vec<_>>()
        );
        for leg in &shocked.spec.legs {
            let child = leg
                .instrument
                .as_ref()
                .clone()
                .into_boxed()
                .expect("embedded child should materialize");
            assert_eq!(
                child
                    .get_scenario_pricing_overrides()
                    .and_then(|overrides| overrides.scenario_price_shock_decimal),
                Some(0.1)
            );
        }
    }

    #[test]
    fn matching_composite_root_stops_branch_descent() {
        let composite = CompositeInstrument::example().expect("composite example should build");
        let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(composite)];

        let outcome = apply_instrument_shock(
            &mut instruments,
            InstrumentFilter::Types(&[InstrumentType::Composite]),
            ShockKind::Price,
            10.0,
        )
        .expect("composite shock");
        assert_eq!(outcome.count, 1);
        let shocked = instruments[0]
            .as_any()
            .downcast_ref::<CompositeInstrument>()
            .expect("root should remain a composite");
        assert_eq!(
            shocked
                .get_scenario_pricing_overrides()
                .and_then(|overrides| overrides.scenario_price_shock_decimal),
            Some(0.1)
        );
        for leg in &shocked.spec.legs {
            let child = leg
                .instrument
                .as_ref()
                .clone()
                .into_boxed()
                .expect("embedded child should materialize");
            assert_eq!(
                child
                    .get_scenario_pricing_overrides()
                    .and_then(|overrides| overrides.scenario_price_shock_decimal),
                None
            );
        }
    }

    #[test]
    fn shock_accumulation_rejects_wipeout_collapse_and_overflow() {
        let near_wipeout = (-100.0_f64).next_up();
        assert!(accumulate_optional_shock(None, near_wipeout, ShockKind::Price).is_err());
        let first = accumulate_optional_shock(None, -99.9999, ShockKind::Price)
            .expect("representable near-wipeout succeeds");
        assert!(1.0 + first > 0.0);
        assert!(accumulate_optional_shock(Some(first), -99.9999, ShockKind::Price).is_err());
        assert!(accumulate_optional_shock(Some(-0.65), near_wipeout, ShockKind::Price).is_err());
        assert_eq!(
            accumulate_optional_shock(None, -100.0, ShockKind::Price).expect("explicit wipeout"),
            -1.0
        );
        assert!(accumulate_optional_shock(Some(1e308), 1e308, ShockKind::Spread).is_err());
        assert!(accumulate_optional_shock(Some(1e307), 1e308, ShockKind::Price).is_err());
    }

    #[test]
    fn shock_accumulation_rejects_negative_existing_factor_and_preserves_wipeout() {
        assert!(accumulate_optional_shock(Some(-1.5), 10.0, ShockKind::Price).is_err());
        assert!(accumulate_optional_shock(Some(-1.5), -100.0, ShockKind::Price).is_err());
        assert!(
            accumulate_optional_shock(Some((-1.0_f64).next_down()), 10.0, ShockKind::Price)
                .is_err()
        );
        assert!(accumulate_optional_shock(Some(f64::NAN), 10.0, ShockKind::Price).is_err());
        assert!(accumulate_optional_shock(None, -150.0, ShockKind::Price).is_err());
        assert_eq!(
            accumulate_optional_shock(Some(-1.0), 10.0, ShockKind::Price)
                .expect("exact wipeout persists"),
            -1.0
        );
        assert_eq!(
            accumulate_optional_shock(Some(-0.5), -100.0, ShockKind::Price)
                .expect("explicit wipeout on existing shock"),
            -1.0
        );
    }
}
