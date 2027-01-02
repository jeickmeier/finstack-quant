//! Exact, ordered instrument overrides on the engine's staged inventory.

use crate::error::{Error, Result};
use crate::{InstrumentOverrideEffect, InstrumentParameter};
use finstack_quant_core::dates::Date;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::composite::CompositeInstrument;
use finstack_quant_valuations::instruments::json_loader::{InstrumentJson, instrument_json_of};
use finstack_quant_valuations::pricer::{InstrumentType, ModelKey};
use indexmap::IndexMap;

/// Result of applying one instrument shock.
#[derive(Default)]
pub(crate) struct InstrumentShockOutcome {
    /// Number of top-level holdings mutated by the shock.
    pub(crate) count: usize,
    /// Zero-based inventory indices of the mutated holdings.
    pub(crate) changed_indices: Vec<usize>,
    /// Selected collateral model transitions for deals and notes.
    pub(crate) collateral: Vec<crate::CollateralChange>,
    /// One row per selected occurrence, even when its parameter did not change.
    pub(crate) overrides: Vec<InstrumentOverrideEffect>,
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
            if raw_value == 0.0 {
                return Ok(current);
            }
            let cur_factor = 1.0 + current;
            let step_factor = (100.0 + raw_value) / 100.0;
            if cur_factor == 0.0 || step_factor == 0.0 {
                -1.0
            } else {
                use finstack_quant_core::decimal::decimal_rational;
                use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
                // Compute (1 + s)(1 + p/100) − 1 on canonical decimal
                // inputs. A binary64 intermediate can turn +10% then −10%
                // into a one-dollar error on a USD 10^16 holding.
                let one = rational(1.0)?;
                let factor = (&one + decimal_rational(current)?)
                    * (&one + decimal_rational(raw_value)? / rational(100.0)?);
                let result = rational_to_f64(&(factor - one)).map_err(|_| {
                    Error::Validation(
                        "accumulated price change is outside the representable range".into(),
                    )
                })?;
                // Both canonical and binary64 consumers must retain the
                // original near-wipeout precision guarantee.
                let target_factor = cur_factor * step_factor;
                let canonical = rational_to_f64(&(rational(1.0)? + decimal_rational(result)?))?;
                let reconstructed = 1.0 + result;
                if !target_factor.is_finite()
                    || target_factor <= 0.0
                    || step_factor.to_bits() == 1.0_f64.to_bits()
                    || reconstructed.to_bits() == cur_factor.to_bits()
                    || !result.is_finite()
                    || !reconstructed.is_finite()
                    || reconstructed <= 0.0
                    || (canonical - target_factor).abs() > MAX_RELATIVE_FACTOR_ERROR * target_factor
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
        ShockKind::Spread => {
            let next = current + raw_value;
            if raw_value != 0.0 && next.to_bits() == current.to_bits() {
                return Err(Error::Validation(
                    "spread shock lost in accumulation".into(),
                ));
            }
            next
        }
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
    fn parameter(self) -> InstrumentParameter {
        match self {
            Self::Price => InstrumentParameter::PriceDecimal,
            Self::Spread => InstrumentParameter::SpreadBp,
        }
    }

    fn apply(self, before: Option<f64>, raw_value: f64) -> Result<Option<f64>> {
        let next = accumulate_optional_shock(before, raw_value, self)?;
        Ok(
            if raw_value == 0.0 || next.to_bits() == before.unwrap_or_default().to_bits() {
                before
            } else {
                (next != 0.0).then_some(next)
            },
        )
    }

    fn label(self) -> &'static str {
        match self {
            ShockKind::Price => "price",
            ShockKind::Spread => "spread",
        }
    }
}

/// Which instruments an instrument shock targets.
pub(crate) enum InstrumentFilter<'a> {
    Types(&'a [InstrumentType]),
    Attrs(&'a IndexMap<String, String>),
}

/// Resolve price and spread requests identically during application and replay.
pub(crate) fn override_request(
    operation: &crate::OperationSpec,
) -> Option<(InstrumentFilter<'_>, ShockKind, f64)> {
    use crate::OperationSpec::*;
    Some(match operation {
        InstrumentPricePctByType {
            instrument_types,
            pct,
        } => (
            InstrumentFilter::Types(instrument_types),
            ShockKind::Price,
            *pct,
        ),
        InstrumentPricePctByAttr { attrs, pct } => {
            (InstrumentFilter::Attrs(attrs), ShockKind::Price, *pct)
        }
        InstrumentSpreadBpByType {
            instrument_types,
            bp,
        } => (
            InstrumentFilter::Types(instrument_types),
            ShockKind::Spread,
            *bp,
        ),
        InstrumentSpreadBpByAttr { attrs, bp } => {
            (InstrumentFilter::Attrs(attrs), ShockKind::Spread, *bp)
        }
        _ => return None,
    })
}

impl InstrumentFilter<'_> {
    fn matches(&self, instrument: &dyn Instrument) -> bool {
        match self {
            Self::Types(types) => types.contains(&instrument.key()),
            Self::Attrs(attrs) => attrs
                .iter()
                .all(|(key, value)| instrument.attributes().meta.get(key) == Some(value)),
        }
    }
}

// Scenario admission requires an explicit settlement quote, even for
// zero bp. The valuation owner supplies model selection and support.
fn admitted_spread_route(instrument: &dyn Instrument) -> bool {
    instrument.key() == InstrumentType::Bond
        && instrument.default_model() == ModelKey::Discounting
        && instrument.scenario_spread_shock_supported()
        && instrument
            .get_instrument_pricing_overrides()
            .and_then(|overrides| overrides.market_quotes.quoted_z_spread)
            .is_some_and(f64::is_finite)
}

// Admission and restoration both check the full stored state of the
// selected occurrence. A new spread action cannot mask a malformed price
// factor, and a price action cannot legitimize an unsupported spread.
fn validate_stored_overrides(instrument: &dyn Instrument) -> Result<()> {
    if let Some(overrides) = instrument.get_scenario_pricing_overrides() {
        accumulate_optional_shock(
            overrides.scenario_price_shock_decimal,
            0.0,
            ShockKind::Price,
        )?;
        if overrides.scenario_spread_shock_bp.is_some() && !admitted_spread_route(instrument) {
            return Err(Error::UnsupportedInstrumentShock {
                inst_type: instrument.key(),
                instrument_id: instrument.id().to_owned(),
                shock_kind: ShockKind::Spread.label().into(),
            });
        }
    }
    Ok(())
}

struct TreeShock<'a> {
    filter: &'a InstrumentFilter<'a>,
    kind: ShockKind,
    raw_value: f64,
    root_index: usize,
    root_id: String,
    // Initial tree validation proves repeated IDs have the same definition.
    // A repeated subtree uses the admitted replacement and replays its evidence.
    replacements: IndexMap<String, (InstrumentJson, Vec<InstrumentOverrideEffect>)>,
    rows: Vec<InstrumentOverrideEffect>,
}

impl TreeShock<'_> {
    fn apply(&mut self, instrument: &mut dyn Instrument, path: &mut Vec<String>) -> Result<bool> {
        if self.filter.matches(instrument) {
            let id = instrument.id().to_owned();
            let inst_type = instrument.key();
            let unsupported = || Error::UnsupportedInstrumentShock {
                inst_type,
                instrument_id: id.clone(),
                shock_kind: self.kind.label().into(),
            };
            validate_stored_overrides(instrument)?;
            if matches!(self.kind, ShockKind::Spread) && !admitted_spread_route(instrument) {
                return Err(unsupported());
            }
            let overrides = instrument
                .get_scenario_pricing_overrides_mut()
                .ok_or_else(unsupported)?;
            let parameter = self.kind.parameter();
            let slot = match self.kind {
                ShockKind::Price => &mut overrides.scenario_price_shock_decimal,
                ShockKind::Spread => &mut overrides.scenario_spread_shock_bp,
            };
            let before = *slot;
            *slot = self.kind.apply(before, self.raw_value)?;
            let after = *slot;
            self.rows.push(InstrumentOverrideEffect {
                root_index: self.root_index,
                root_id: self.root_id.clone(),
                leg_path: path.clone(),
                parameter,
                before,
                after,
            });
            return Ok(before != after);
        }
        let Some(composite) = instrument
            .as_any_mut()
            .downcast_mut::<CompositeInstrument>()
        else {
            return Ok(false);
        };
        let mut changed = false;
        for leg in &mut composite.spec.legs {
            let id = leg.instrument_id.to_string();
            path.push(id.clone());
            if let Some((replacement, prior)) = self.replacements.get(&id) {
                *leg.instrument = replacement.clone();
                for row in prior {
                    let mut occurrence = row.clone();
                    occurrence.leg_path.splice(..0, path.iter().cloned());
                    self.rows.push(occurrence);
                }
                changed = true;
            } else {
                let mut child = leg.instrument.as_ref().clone().into_boxed()?;
                let first = self.rows.len();
                if self.apply(child.as_mut(), path)? {
                    let replacement = instrument_json_of(child.as_ref()).ok_or_else(|| {
                        Error::Validation(format!(
                            "Cannot restore composite '{}' leg '{id}': unregistered definition",
                            self.root_id
                        ))
                    })?;
                    let mut relative = self.rows[first..].to_vec();
                    for row in &mut relative {
                        row.leg_path.drain(..path.len());
                    }
                    self.replacements
                        .insert(id, (replacement.clone(), relative));
                    *leg.instrument = replacement;
                    changed = true;
                }
            }
            path.pop();
        }
        Ok(changed)
    }
}

/// Preserve the owner's full-tree rejection. Some leaf validation errors
/// carry no instrument ID, so recover the failing path only on rejection.
fn validate_shock_target(instrument: &dyn Instrument) -> Result<()> {
    use finstack_quant_valuations::instruments::composite::{
        MAX_COMPOSITE_DEPTH, MAX_COMPOSITE_LEGS,
    };
    instrument.validate_for_pricing().map_err(|error| {
        let Some(mut composite) = instrument.as_any().downcast_ref::<CompositeInstrument>() else {
            return error.into();
        };
        let mut path = vec![instrument.id()];
        for _ in 0..MAX_COMPOSITE_DEPTH {
            let Some(leg) = composite
                .spec
                .legs
                .iter()
                .take(MAX_COMPOSITE_LEGS)
                .find(|leg| leg.instrument.validate_for_pricing().is_err())
            else {
                break;
            };
            path.push(leg.instrument_id.as_str());
            let InstrumentJson::Composite(child) = leg.instrument.as_ref() else {
                break;
            };
            composite = child;
        }
        Error::Validation(format!("Invalid composite '{}': {error}", path.join(" / ")))
    })
}

/// Check all levels even when a matched parent stops the selection walk.
fn validate_holdings(composite: &CompositeInstrument, as_of: Date) -> Result<()> {
    if composite.state.effective_date > as_of {
        return Err(Error::Validation(format!(
            "composite '{}' has future-effective holdings",
            composite.id()
        )));
    }
    for leg in &composite.spec.legs {
        if let InstrumentJson::Composite(child) = leg.instrument.as_ref() {
            validate_holdings(child, as_of)?;
        }
    }
    Ok(())
}

/// Check the arithmetic and continuity available without the held inventory.
/// Complete restoration additionally resolves the selector against that tree.
pub(crate) fn verify_effects(shocks: &[crate::AppliedShock]) -> Result<()> {
    use crate::{AppliedShockTarget, ShockMagnitude, ShockUnit};
    use finstack_quant_valuations::instruments::composite::MAX_COMPOSITE_DEPTH;
    let invalid = || Error::Validation("invalid instrument override transition".into());
    let mut last = finstack_quant_core::FxHashMap::default();
    let mut roots = finstack_quant_core::FxHashMap::default();
    for (index, shock) in shocks.iter().enumerate() {
        let (
            AppliedShockTarget::Instruments { overrides, .. },
            ShockMagnitude::Uniform { unit, value },
        ) = (&shock.applies_to, &shock.shock)
        else {
            continue;
        };
        let kind = match unit {
            ShockUnit::Percent => ShockKind::Price,
            ShockUnit::Bp => ShockKind::Spread,
            // The credit owner verifies default copula transitions.
            ShockUnit::Absolute => continue,
        };
        let mut previous = None;
        for row in overrides {
            if row.root_id.trim().is_empty()
                || previous.is_some_and(|i| i > row.root_index)
                || roots
                    .insert(row.root_index, &row.root_id)
                    .is_some_and(|id| id != &row.root_id)
                || row.leg_path.len() > MAX_COMPOSITE_DEPTH
                || row.leg_path.iter().any(|id| id.trim().is_empty())
                || row.parameter != kind.parameter()
                || kind.apply(row.before, *value)? != row.after
            {
                return Err(invalid());
            }
            previous = Some(row.root_index);
            let key = (row.root_index, &row.leg_path, row.parameter);
            if let Some((step, after)) = last.insert(key, (index, row.after))
                && (step == index || after != row.before)
            {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

/// Re-resolve the complete ordered selection. Metadata, leg IDs and instrument
/// types are invariant under the retained override operations.
pub(crate) fn verify_transitions(
    instruments: &[Box<dyn Instrument>],
    operation: &crate::OperationSpec,
    rows: &[InstrumentOverrideEffect],
) -> Result<()> {
    fn walk(
        node: &dyn Instrument,
        filter: &InstrumentFilter<'_>,
        path: &mut Vec<String>,
        check: &mut impl FnMut(&[String]) -> Result<()>,
    ) -> Result<()> {
        if filter.matches(node) {
            return check(path);
        }
        if let Some(composite) = node.as_any().downcast_ref::<CompositeInstrument>() {
            for leg in &composite.spec.legs {
                let child = leg.instrument.as_ref().clone().into_boxed()?;
                path.push(leg.instrument_id.to_string());
                walk(child.as_ref(), filter, path, check)?;
                path.pop();
            }
        }
        Ok(())
    }

    let invalid = || {
        Error::Validation(
            "instrument transitions do not match the requested selection or shock".into(),
        )
    };
    let (filter, kind, raw_value) = override_request(operation).ok_or_else(invalid)?;
    if rows.is_empty() {
        return Err(invalid());
    }
    let mut pending = rows.iter();
    let mut path = Vec::new();
    for (index, root) in instruments.iter().enumerate() {
        if root.as_any().is::<CompositeInstrument>() {
            root.validate_for_pricing()?;
        }
        walk(root.as_ref(), &filter, &mut path, &mut |path| {
            let row = pending.next().ok_or_else(invalid)?;
            if row.root_index != index
                || row.root_id != root.id()
                || row.leg_path != path
                || row.parameter != kind.parameter()
                || kind.apply(row.before, raw_value)? != row.after
            {
                return Err(invalid());
            }
            Ok(())
        })?;
    }
    if pending.next().is_some() {
        return Err(invalid());
    }
    Ok(())
}

/// Bind opening or final report evidence to the exact held occurrence on restoration.
pub(crate) fn verify_override(
    instrument: &dyn Instrument,
    row: &InstrumentOverrideEffect,
    expected: Option<f64>,
) -> Result<()> {
    fn check_node(
        node: &dyn Instrument,
        path: &[String],
        row: &InstrumentOverrideEffect,
        expected: Option<f64>,
    ) -> Result<()> {
        let invalid = || {
            Error::Validation(format!(
                "instrument override evidence does not match '{}' path {:?}",
                row.root_id, row.leg_path
            ))
        };
        if let Some((id, rest)) = path.split_first() {
            let leg = node
                .as_any()
                .downcast_ref::<CompositeInstrument>()
                .and_then(|composite| {
                    composite
                        .spec
                        .legs
                        .iter()
                        .find(|leg| leg.instrument_id.as_str() == id)
                })
                .ok_or_else(invalid)?;
            let child = leg.instrument.as_ref().clone().into_boxed()?;
            return check_node(child.as_ref(), rest, row, expected);
        }
        validate_stored_overrides(node)?;
        let overrides = node.get_scenario_pricing_overrides().ok_or_else(invalid)?;
        let slot = match row.parameter {
            InstrumentParameter::PriceDecimal => overrides.scenario_price_shock_decimal,
            InstrumentParameter::SpreadBp if admitted_spread_route(node) => {
                overrides.scenario_spread_shock_bp
            }
            _ => return Err(invalid()),
        };
        if slot != expected {
            return Err(invalid());
        }
        Ok(())
    }
    instrument.validate_for_pricing()?;
    check_node(instrument, &row.leg_path, row, expected)
}

/// Apply one operation to the engine's private inventory. Validate the opening
/// and final definitions to catch conflicts across stopped and selected paths.
pub(crate) fn apply_instrument_shock(
    instruments: &mut [Box<dyn Instrument>],
    as_of: Date,
    filter: InstrumentFilter<'_>,
    kind: ShockKind,
    raw_value: f64,
) -> Result<InstrumentShockOutcome> {
    let mut outcome = InstrumentShockOutcome::default();
    for (root_index, instrument) in instruments.iter_mut().enumerate() {
        let root_id = instrument.id().to_owned();
        if let Some(composite) = instrument.as_any().downcast_ref::<CompositeInstrument>() {
            validate_shock_target(instrument.as_ref())?;
            validate_holdings(composite, as_of)?;
        } else if !filter.matches(instrument.as_ref()) {
            continue;
        } else {
            instrument.validate_for_pricing()?;
        }
        let mut shock = TreeShock {
            filter: &filter,
            kind,
            raw_value,
            root_index,
            root_id,
            replacements: IndexMap::new(),
            rows: Vec::new(),
        };
        if shock.apply(instrument.as_mut(), &mut Vec::new())? {
            validate_shock_target(instrument.as_ref())?;
            outcome.changed_indices.push(root_index);
        }
        outcome.overrides.extend(shock.rows);
    }
    if outcome.overrides.is_empty() {
        return Err(Error::NoInstrumentMatch {
            selector: match filter {
                InstrumentFilter::Types(types) => format!(
                    "instrument types [{}]",
                    types
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                InstrumentFilter::Attrs(attrs) => format!("attribute filter {attrs:?}"),
            },
        });
    }
    outcome.count = outcome.changed_indices.len();
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_valuations::instruments::composite::CompositeInstrument;

    #[test]
    fn sequential_price_losses_compound_and_spreads_remain_additive() {
        let mut bond = finstack_quant_valuations::instruments::fixed_income::bond::Bond::example()
            .expect("bond");
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_z_spread = Some(0.0);
        let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(bond)];
        for _ in 0..2 {
            apply_instrument_shock(
                &mut instruments,
                time::macros::date!(2025 - 01 - 01),
                InstrumentFilter::Types(&[InstrumentType::Bond]),
                ShockKind::Price,
                -60.0,
            )
            .expect("price shock");
            apply_instrument_shock(
                &mut instruments,
                time::macros::date!(2025 - 01 - 01),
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
            time::macros::date!(2025 - 01 - 01),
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
            time::macros::date!(2025 - 01 - 01),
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
