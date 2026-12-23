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

fn accumulate_optional_shock(current: Option<f64>, delta: f64, kind: ShockKind) -> f64 {
    let current = current.unwrap_or(0.0);
    match kind {
        ShockKind::Price if current == 0.0 => delta,
        ShockKind::Price => (1.0 + current) * (1.0 + delta) - 1.0,
        ShockKind::Spread => current + delta,
    }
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

    fn internal_value(self, raw: f64) -> f64 {
        match self {
            ShockKind::Price => raw / 100.0,
            ShockKind::Spread => raw,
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
    let delta = kind.internal_value(raw_value);
    let mut changed_indices = Vec::new();
    let mut warnings = Vec::new();

    for (index, instrument) in instruments.iter_mut().enumerate() {
        let changed = apply_shock_to_instrument(instrument, &matcher, kind, delta, &mut warnings)?;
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
    delta: f64,
    warnings: &mut Vec<Warning>,
) -> Result<usize>
where
    M: Fn(&dyn Instrument) -> bool,
{
    if matcher(instrument.as_ref()) {
        return Ok(usize::from(apply_shock_to_matching_instrument(
            instrument.as_mut(),
            kind,
            delta,
            warnings,
        )));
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
        let child_changed = apply_shock_to_instrument(&mut child, matcher, kind, delta, warnings)?;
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
    delta: f64,
    warnings: &mut Vec<Warning>,
) -> bool {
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
        *slot = Some(accumulate_optional_shock(*slot, delta, kind));
        return true;
    }
    warnings.push(Warning::InstrumentShockNotApplied {
        shock_kind: kind.label().to_string(),
        inst_type: instrument.key(),
        instrument_id: instrument.id().to_string(),
    });
    false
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
}
