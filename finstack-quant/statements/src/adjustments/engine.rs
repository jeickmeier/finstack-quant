//! Normalization bridge engine.

use crate::adjustments::types::{
    AdjustmentBasketCap, AdjustmentCap, AdjustmentValue, AppliedAdjustment, AppliedBasketCap,
    BasketSelector, CapBaseMode, NormalizationConfig, NormalizationResult,
};
use crate::error::{Error, Result};
use crate::evaluator::cell::Cell;
use crate::evaluator::{ResultCell, StatementResult, UnavailableReason};
use crate::types::{AmountOrScalar, NodeValueType};
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;

/// Build the ordered bridge from a reported node to its adjusted value for
/// every period of the result's plan.
///
/// The whole configuration is validated before any period is calculated:
/// identifiers, the output node, every referenced node, units and
/// currencies, the period keys of fixed amounts and every number. Each
/// period then starts from the reported target value and applies the
/// adjustments in declaration order. A fixed adjustment that does not list
/// the period adjusts by zero. A percentage adjustment multiplies its
/// reference node's reported value in the same period. Each cap limits its
/// own adjustment's magnitude and keeps its sign; a reference cap is
/// `fraction` times the positive part of its base, where a base equal to the
/// target is the reported value, or the reported value plus the earlier
/// applied adjustments under [`CapBaseMode::Progressive`]. Money is added
/// and scaled exactly with checked arithmetic and scalars with a compensated
/// sum; every row's raw amount, cap base, limit, applied amount and running
/// value is checked. There is no currency conversion.
///
/// A period whose target, percentage reference or cap base is missing,
/// masked or unavailable has no adjusted value: its result carries the
/// reason and no rows. Nothing is written to `results`; use
/// [`merge_into_results`] to publish the adjusted node.
///
/// # Arguments
///
/// * `results` - Evaluated or rolled-up statement results with their period
///   plan and typed cells. They are only read.
/// * `config` - The reported node, the new output node and the ordered
///   adjustments with their caps.
///
/// # Returns
///
/// One [`NormalizationResult`] per period of the plan, in timeline order.
///
/// # Errors
///
/// Returns an invalid-input error when the results carry no period plan,
/// the output node is empty or equals the target, an adjustment id repeats,
/// the target or a referenced node is absent or has no recorded units,
/// units or currencies differ, a fixed amount names a period outside the
/// plan, or a number is non-finite or a cap negative. Returns an evaluation
/// error when a consumed value is not finite or any row's arithmetic cannot
/// be represented; no partial bridge is returned.
pub fn normalize(
    results: &StatementResult,
    config: &NormalizationConfig,
) -> Result<Vec<NormalizationResult>> {
    let _span = tracing::info_span!(
        "statements.normalize",
        target_node = config.target_node.as_str(),
        adjustments = config.adjustments.len(),
    )
    .entered();

    let value_type = validate(results, config)?;
    let periods = results.get_periods();
    periods
        .iter()
        .map(|period| bridge(results, config, value_type, period.id))
        .collect()
}

/// Publish the adjusted metric of `config` as the new node
/// `config.output_node`.
///
/// The bridge is calculated from `config` by [`normalize`], so the published
/// values always agree with the configuration recorded for them in
/// [`StatementResult::normalizations`]. A period without an adjusted value
/// is published as an unavailable cell with its reason. The reported target,
/// every other node and the check report are left as they are: source checks
/// describe the reported figures, and a ratio or covenant on the adjusted
/// basis must reference the output node explicitly.
///
/// # Arguments
///
/// * `results` - Result of an evaluation run, or a rollup of one, that
///   receives the new node, its units and the configuration.
/// * `config` - The bridge to calculate and publish.
///
/// # Returns
///
/// The bridge that was published, one [`NormalizationResult`] per period.
///
/// # Errors
///
/// Returns an invalid-input error when `results` record no source run, or
/// already hold a node named `config.output_node` (including one published
/// earlier), and every error of [`normalize`]. On error nothing is
/// published.
pub fn merge_into_results(
    results: &mut StatementResult,
    config: &NormalizationConfig,
) -> Result<Vec<NormalizationResult>> {
    if results.provenance.is_none() && results.rollup_provenance.is_none() {
        return Err(Error::invalid_input(format!(
            "Cannot publish '{}': the results record no source run to link it to",
            config.output_node
        )));
    }
    if results.cells.contains_key(&config.output_node) {
        return Err(Error::invalid_input(format!(
            "Cannot publish '{}': the results already hold a node with that id. An adjusted \
             metric is published under a new id and never overwrites a node",
            config.output_node
        )));
    }
    let rows = normalize(results, config)?;
    let value_type = validate(results, config)?;
    for row in &rows {
        let cell = match (row.final_value, row.unavailable) {
            (Some(AmountOrScalar::Amount(money)), _) => ResultCell::money(money),
            (Some(AmountOrScalar::Scalar(value)), _) => ResultCell::scalar(value)?,
            (None, reason) => {
                ResultCell::unavailable(reason.unwrap_or(UnavailableReason::MissingInput))
            }
        };
        results.set_cell(&config.output_node, row.period, cell);
    }
    results
        .node_value_types
        .insert(config.output_node.clone(), value_type);
    results
        .normalizations
        .insert(config.output_node.clone(), config.clone());
    Ok(rows)
}

/// Validate the whole configuration against the result before any period is
/// calculated, and return the target's units.
fn validate(results: &StatementResult, config: &NormalizationConfig) -> Result<NodeValueType> {
    config.validate()?;
    let plan = results.periods.as_ref().ok_or_else(|| {
        Error::invalid_input("Normalization needs results that carry their period plan")
    })?;
    let units = |node: &str, role: &str| -> Result<NodeValueType> {
        if !results.cells.contains_key(node) {
            return Err(Error::invalid_input(format!(
                "Normalization {role} '{node}' is not a node of the results"
            )));
        }
        results.node_value_types.get(node).copied().ok_or_else(|| {
            Error::invalid_input(format!(
                "Normalization {role} '{node}' has no recorded units in the results"
            ))
        })
    };
    let value_type = units(&config.target_node, "target")?;
    let same_units = |node: &str, role: &str| -> Result<()> {
        let other = units(node, role)?;
        if other == value_type {
            Ok(())
        } else {
            Err(Error::invalid_input(format!(
                "Normalization target '{}' ({value_type:?}) and {role} '{node}' ({other:?}) \
                 have different units; there is no currency conversion",
                config.target_node
            )))
        }
    };
    let typed = |amount: AmountOrScalar, what: &str| -> Result<()> {
        let matches = match (amount, value_type) {
            (AmountOrScalar::Scalar(value), NodeValueType::Scalar) => value.is_finite(),
            (AmountOrScalar::Amount(money), NodeValueType::Monetary { currency }) => {
                money.currency() == currency
            }
            _ => false,
        };
        if matches {
            Ok(())
        } else {
            Err(Error::invalid_input(format!(
                "{what} must be a finite amount in the units of target '{}' ({value_type:?})",
                config.target_node
            )))
        }
    };

    for adjustment in &config.adjustments {
        let id = &adjustment.id;
        match &adjustment.value {
            AdjustmentValue::Fixed { amounts } => {
                for (period, amount) in amounts {
                    if !plan.iter().any(|known| known.id == *period) {
                        return Err(Error::invalid_input(format!(
                            "Adjustment '{id}' has an amount for {period}, which is not a \
                             period of the results"
                        )));
                    }
                    typed(*amount, &format!("Adjustment '{id}' amount for {period}"))?;
                }
            }
            AdjustmentValue::PercentageOfNode {
                node_id,
                percentage,
            } => {
                same_units(node_id, "reference")?;
                if !percentage.is_finite() {
                    return Err(Error::invalid_input(format!(
                        "Adjustment '{id}' percentage must be finite"
                    )));
                }
            }
        }
        validate_cap(
            &format!("Adjustment '{id}'"),
            adjustment.cap.as_ref(),
            &typed,
            &same_units,
        )?;
    }
    for basket in &config.basket_caps {
        validate_cap(
            &format!("Basket cap '{}'", basket.id),
            Some(&basket.cap),
            &typed,
            &same_units,
        )?;
    }
    Ok(value_type)
}

fn validate_cap(
    owner: &str,
    cap: Option<&AdjustmentCap>,
    typed: &impl Fn(AmountOrScalar, &str) -> Result<()>,
    same_units: &impl Fn(&str, &str) -> Result<()>,
) -> Result<()> {
    match cap {
        None => Ok(()),
        Some(AdjustmentCap::Absolute { amount }) => {
            typed(*amount, &format!("{owner} absolute cap"))?;
            if is_negative(*amount) {
                return Err(Error::invalid_input(format!(
                    "{owner} absolute cap must be non-negative: a cap limits \
                     magnitude and the adjustment keeps its sign"
                )));
            }
            Ok(())
        }
        Some(AdjustmentCap::Reference {
            base_node,
            fraction,
            ..
        }) => {
            same_units(base_node, "cap base")?;
            if !fraction.is_finite() || *fraction < 0.0 {
                return Err(Error::invalid_input(format!(
                    "{owner} cap fraction must be finite and non-negative: a \
                     cap limits magnitude and the adjustment keeps its sign"
                )));
            }
            Ok(())
        }
    }
}

/// Shared per-period inputs for resolving individual and basket caps.
struct PeriodCapContext<'a> {
    results: &'a StatementResult,
    target_node: &'a str,
    value_type: NodeValueType,
    period: PeriodId,
    base: AmountOrScalar,
}

/// Resolve the cap base and limit for one cap specification in `period`.
fn resolve_cap(
    ctx: &PeriodCapContext<'_>,
    cap: &AdjustmentCap,
    running_value: AmountOrScalar,
    what: &str,
) -> Result<std::result::Result<(Option<AmountOrScalar>, AmountOrScalar), UnavailableReason>> {
    match cap {
        AdjustmentCap::Absolute { amount } => Ok(Ok((None, *amount))),
        AdjustmentCap::Reference {
            base_node,
            fraction,
            base_mode,
        } => {
            let cap_base = if base_node != ctx.target_node {
                match read(ctx.results, base_node, ctx.period)? {
                    Ok(value) => value,
                    Err(reason) => return Ok(Err(reason)),
                }
            } else if *base_mode == CapBaseMode::Progressive {
                running_value
            } else {
                ctx.base
            };
            let room = if is_negative(cap_base) {
                zero(ctx.value_type)
            } else {
                cap_base
            };
            Ok(Ok((Some(cap_base), scale(room, *fraction, what)?)))
        }
    }
}

/// Find the index of the shared basket (if any) containing `adjustment`.
fn basket_index_for(
    baskets: &[AdjustmentBasketCap],
    adjustment: &crate::adjustments::types::Adjustment,
) -> Option<usize> {
    baskets.iter().position(|basket| match &basket.selector {
        BasketSelector::AdjustmentIds { ids } => ids.iter().any(|id| id == &adjustment.id),
        BasketSelector::Categories { categories } => adjustment
            .category
            .as_deref()
            .is_some_and(|cat| categories.iter().any(|c| c == cat)),
    })
}

/// Per-basket working accumulator for one period.
struct BasketState {
    basket_id: String,
    name: String,
    raw_total: Accumulator,
    applied_total: Accumulator,
    consumed_magnitude: Accumulator,
    haircut: Accumulator,
    cap_base: Option<AmountOrScalar>,
    cap_limit: AmountOrScalar,
    progressive_latched: bool,
    is_capped: bool,
}

/// The bridge of one period.
fn bridge(
    results: &StatementResult,
    config: &NormalizationConfig,
    value_type: NodeValueType,
    period: PeriodId,
) -> Result<NormalizationResult> {
    let unavailable = |base_value, reason| NormalizationResult {
        value_type,
        period,
        base_value,
        adjustments: Vec::new(),
        final_value: None,
        unavailable: Some(reason),
        total_raw_adjustments: None,
        total_applied_adjustments: None,
        total_cap_haircut: None,
        addbacks_pct_of_adjusted: None,
        baskets: Vec::new(),
    };
    let base = match read(results, &config.target_node, period)? {
        Ok(base) => base,
        Err(reason) => return Ok(unavailable(None, reason)),
    };

    let cap_ctx = PeriodCapContext {
        results,
        target_node: &config.target_node,
        value_type,
        period,
        base,
    };

    // Initialize shared basket states and resolve initial cap limits up front so
    // an unavailable basket cap base cleanly marks the period unavailable.
    let mut basket_states: Vec<BasketState> = Vec::with_capacity(config.basket_caps.len());
    for basket in &config.basket_caps {
        let what = format!("basket '{}' cap limit in {period}", basket.id);
        let (cap_base, cap_limit) = match resolve_cap(&cap_ctx, &basket.cap, base, &what)? {
            Ok(pair) => pair,
            Err(reason) => return Ok(unavailable(Some(base), reason)),
        };
        basket_states.push(BasketState {
            basket_id: basket.id.clone(),
            name: basket.name.clone(),
            raw_total: Accumulator::new(value_type),
            applied_total: Accumulator::new(value_type),
            consumed_magnitude: Accumulator::new(value_type),
            haircut: Accumulator::new(value_type),
            cap_base,
            cap_limit,
            progressive_latched: false,
            is_capped: false,
        });
    }

    let mut rows = Vec::with_capacity(config.adjustments.len());
    let mut running = Running::new(base);
    let mut total_raw = Accumulator::new(value_type);
    let mut total_applied = Accumulator::new(value_type);
    let mut total_haircut = Accumulator::new(value_type);

    for adjustment in &config.adjustments {
        let at = |what: &str| format!("adjustment '{}' {what} in {period}", adjustment.id);
        let raw = match &adjustment.value {
            AdjustmentValue::Fixed { amounts } => {
                amounts.get(&period).copied().unwrap_or(zero(value_type))
            }
            AdjustmentValue::PercentageOfNode {
                node_id,
                percentage,
            } => match read(results, node_id, period)? {
                Ok(reference) => scale(reference, *percentage, &at("amount"))?,
                Err(reason) => return Ok(unavailable(Some(base), reason)),
            },
        };
        let (cap_base, cap_limit) = match &adjustment.cap {
            None => (None, None),
            Some(cap) => match resolve_cap(&cap_ctx, cap, running.value(), &at("cap limit"))? {
                Ok((b, l)) => (b, Some(l)),
                Err(reason) => return Ok(unavailable(Some(base), reason)),
            },
        };
        let (after_individual, mut is_capped) = match cap_limit {
            Some(limit) if exceeds(raw, limit)? => {
                let signed = if is_negative(raw) {
                    negate(limit)
                } else {
                    limit
                };
                (signed, true)
            }
            _ => (raw, false),
        };

        // Apply shared basket headroom (FIFO in declaration order) after per-adjustment cap.
        let applied = if let Some(b_idx) = basket_index_for(&config.basket_caps, adjustment) {
            let basket_spec = &config.basket_caps[b_idx];
            let state = &mut basket_states[b_idx];
            // Latch a progressive self-referential basket cap once upon entering
            // the basket's first member (after earlier add-backs, before any
            // member of this basket can bootstrap its own cap base).
            if !state.progressive_latched
                && matches!(
                    &basket_spec.cap,
                    AdjustmentCap::Reference {
                        base_node,
                        base_mode: CapBaseMode::Progressive,
                        ..
                    } if base_node == &config.target_node
                )
            {
                let what = format!("basket '{}' cap limit in {period}", basket_spec.id);
                if let Ok((b, l)) = resolve_cap(&cap_ctx, &basket_spec.cap, running.value(), &what)?
                {
                    state.cap_base = b;
                    state.cap_limit = l;
                }
                state.progressive_latched = true;
            }
            let consumed = state.consumed_magnitude.value(&at("basket consumed"))?;
            let remaining_headroom = clamp_sub_nonneg(state.cap_limit, consumed, value_type)?;
            let after_basket = if exceeds(after_individual, remaining_headroom)? {
                state.is_capped = true;
                is_capped = true;
                if is_negative(after_individual) {
                    negate(remaining_headroom)
                } else {
                    remaining_headroom
                }
            } else {
                after_individual
            };
            let basket_cut = sub_magnitudes(after_individual, after_basket, &at("basket haircut"))?;
            state.raw_total.add(raw, &at("basket raw total"))?;
            state
                .applied_total
                .add(after_basket, &at("basket applied total"))?;
            state
                .consumed_magnitude
                .add(abs_amount(after_basket), &at("basket consumed"))?;
            state.haircut.add(basket_cut, &at("basket haircut"))?;
            after_basket
        } else {
            after_individual
        };

        let row_haircut = sub_magnitudes(raw, applied, &at("cap haircut"))?;
        total_raw.add(raw, &at("total raw adjustments"))?;
        total_applied.add(applied, &at("total applied adjustments"))?;
        total_haircut.add(row_haircut, &at("total cap haircut"))?;

        running.add(applied, &at("running value"))?;
        rows.push(AppliedAdjustment {
            adjustment_id: adjustment.id.clone(),
            name: adjustment.name.clone(),
            raw_amount: raw,
            cap_base,
            cap_limit,
            capped_amount: applied,
            is_capped,
            adjusted_value: running.value(),
        });
    }

    let final_value = running.value();
    let total_raw_val = total_raw.value(&format!("total raw adjustments in {period}"))?;
    let total_applied_val =
        total_applied.value(&format!("total applied adjustments in {period}"))?;
    let total_haircut_val = total_haircut.value(&format!("total cap haircut in {period}"))?;
    let addbacks_pct_of_adjusted = if final_value.value() > 0.0 {
        let ratio = total_applied_val.value() / final_value.value();
        ratio.is_finite().then_some(ratio)
    } else {
        None
    };
    let mut baskets = Vec::with_capacity(basket_states.len());
    for state in basket_states {
        let what = format!("basket '{}' summary in {period}", state.basket_id);
        baskets.push(AppliedBasketCap {
            basket_id: state.basket_id,
            name: state.name,
            raw_total: state.raw_total.value(&what)?,
            cap_base: state.cap_base,
            cap_limit: state.cap_limit,
            applied_total: state.applied_total.value(&what)?,
            haircut: state.haircut.value(&what)?,
            is_capped: state.is_capped,
        });
    }

    Ok(NormalizationResult {
        value_type,
        period,
        base_value: Some(base),
        adjustments: rows,
        final_value: Some(final_value),
        unavailable: None,
        total_raw_adjustments: Some(total_raw_val),
        total_applied_adjustments: Some(total_applied_val),
        total_cap_haircut: Some(total_haircut_val),
        addbacks_pct_of_adjusted,
        baskets,
    })
}

/// Checked exact money / compensated scalar accumulator.
enum Accumulator {
    Money(Money),
    Scalar(NeumaierAccumulator),
}

impl Accumulator {
    fn new(value_type: NodeValueType) -> Self {
        match value_type {
            NodeValueType::Monetary { currency } => Self::Money(Money::zero(currency)),
            NodeValueType::Scalar => Self::Scalar(NeumaierAccumulator::new()),
        }
    }

    fn add(&mut self, amount: AmountOrScalar, what: &str) -> Result<()> {
        match (self, amount) {
            (Self::Money(acc), AmountOrScalar::Amount(money)) => {
                *acc = acc.checked_add(money)?;
                Ok(())
            }
            (Self::Scalar(acc), AmountOrScalar::Scalar(val)) => {
                acc.add(val)?;
                Ok(())
            }
            _ => Err(Error::eval(format!("The {what} mixes money and scalars"))),
        }
    }

    fn value(&self, what: &str) -> Result<AmountOrScalar> {
        match self {
            Self::Money(money) => Ok(AmountOrScalar::Amount(*money)),
            Self::Scalar(acc) => Ok(AmountOrScalar::Scalar(finite(acc.get_total()?, what)?)),
        }
    }
}

fn abs_amount(amount: AmountOrScalar) -> AmountOrScalar {
    match amount {
        AmountOrScalar::Amount(money) => AmountOrScalar::Amount(money.abs()),
        AmountOrScalar::Scalar(val) => AmountOrScalar::Scalar(val.abs()),
    }
}

/// `max(limit - consumed, 0)` in exact money or scalar arithmetic.
fn clamp_sub_nonneg(
    limit: AmountOrScalar,
    consumed: AmountOrScalar,
    value_type: NodeValueType,
) -> Result<AmountOrScalar> {
    Ok(match (limit, consumed) {
        (AmountOrScalar::Amount(limit), AmountOrScalar::Amount(consumed)) => {
            if limit.amount_decimal() > consumed.amount_decimal() {
                AmountOrScalar::Amount(limit.checked_sub(consumed)?)
            } else {
                zero(value_type)
            }
        }
        (AmountOrScalar::Scalar(limit), AmountOrScalar::Scalar(consumed)) => {
            AmountOrScalar::Scalar((limit - consumed).max(0.0))
        }
        _ => {
            return Err(Error::eval(
                "A basket cap limit and its consumed amount mix money and scalars",
            ));
        }
    })
}

/// `max(|before| - |after|, 0)` in exact money or scalar arithmetic.
fn sub_magnitudes(
    before: AmountOrScalar,
    after: AmountOrScalar,
    what: &str,
) -> Result<AmountOrScalar> {
    Ok(match (before, after) {
        (AmountOrScalar::Amount(before), AmountOrScalar::Amount(after)) => {
            let diff = before.abs().checked_sub(after.abs())?;
            if diff.amount_decimal().is_sign_negative() {
                AmountOrScalar::Amount(Money::zero(before.currency()))
            } else {
                AmountOrScalar::Amount(diff)
            }
        }
        (AmountOrScalar::Scalar(before), AmountOrScalar::Scalar(after)) => {
            AmountOrScalar::Scalar(finite((before.abs() - after.abs()).max(0.0), what)?)
        }
        _ => {
            return Err(Error::eval(format!("The {what} mixes money and scalars")));
        }
    })
}

/// The reported value plus the applied adjustments so far: exact for money,
/// a compensated sum for scalars.
struct Running {
    base: AmountOrScalar,
    value: AmountOrScalar,
    scalar_total: NeumaierAccumulator,
}

impl Running {
    fn new(base: AmountOrScalar) -> Self {
        Self {
            base,
            value: base,
            scalar_total: NeumaierAccumulator::new(),
        }
    }

    fn value(&self) -> AmountOrScalar {
        self.value
    }

    fn add(&mut self, applied: AmountOrScalar, what: &str) -> Result<()> {
        self.value = match (self.value, self.base, applied) {
            (AmountOrScalar::Amount(value), _, AmountOrScalar::Amount(applied)) => {
                AmountOrScalar::Amount(value.checked_add(applied)?)
            }
            (_, AmountOrScalar::Scalar(base), AmountOrScalar::Scalar(applied)) => {
                self.scalar_total.add(applied)?;
                AmountOrScalar::Scalar(finite(base + self.scalar_total.get_total()?, what)?)
            }
            _ => return Err(Error::eval(format!("The {what} mixes money and scalars"))),
        };
        Ok(())
    }
}

/// The value of a node in a period, or why it has none. A value cell that
/// holds a non-finite number is an error.
fn read(
    results: &StatementResult,
    node: &str,
    period: PeriodId,
) -> Result<std::result::Result<AmountOrScalar, UnavailableReason>> {
    let cell = results
        .get_cell(node, &period)
        .map_or(Cell::Missing, |cell| cell.to_cell());
    Ok(match cell {
        Cell::Scalar(value) => Ok(AmountOrScalar::Scalar(finite(
            value,
            &format!("value of '{node}' in {period}"),
        )?)),
        Cell::Money(money) => Ok(AmountOrScalar::Amount(money)),
        Cell::Missing | Cell::Masked => Err(UnavailableReason::MissingInput),
        Cell::Unavailable(reason) => Err(reason),
    })
}

fn finite(value: f64, what: &str) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::eval(format!(
            "The {what} is not finite or cannot be represented"
        )))
    }
}

fn zero(value_type: NodeValueType) -> AmountOrScalar {
    match value_type {
        NodeValueType::Monetary { currency } => AmountOrScalar::Amount(Money::zero(currency)),
        NodeValueType::Scalar => AmountOrScalar::Scalar(0.0),
    }
}

fn scale(amount: AmountOrScalar, factor: f64, what: &str) -> Result<AmountOrScalar> {
    Ok(match amount {
        AmountOrScalar::Amount(money) => AmountOrScalar::Amount(money.checked_mul_f64(factor)?),
        AmountOrScalar::Scalar(value) => AmountOrScalar::Scalar(finite(value * factor, what)?),
    })
}

fn is_negative(amount: AmountOrScalar) -> bool {
    match amount {
        AmountOrScalar::Amount(money) => {
            money.amount_decimal().is_sign_negative() && !money.amount_decimal().is_zero()
        }
        AmountOrScalar::Scalar(value) => value < 0.0,
    }
}

fn negate(amount: AmountOrScalar) -> AmountOrScalar {
    match amount {
        AmountOrScalar::Amount(money) => AmountOrScalar::Amount(money.checked_neg()),
        AmountOrScalar::Scalar(value) => AmountOrScalar::Scalar(-value),
    }
}

/// Whether the magnitude of `raw` is above the non-negative `limit`.
fn exceeds(raw: AmountOrScalar, limit: AmountOrScalar) -> Result<bool> {
    Ok(match (raw, limit) {
        (AmountOrScalar::Amount(raw), AmountOrScalar::Amount(limit)) => {
            raw.abs().checked_cmp(limit)? == std::cmp::Ordering::Greater
        }
        (AmountOrScalar::Scalar(raw), AmountOrScalar::Scalar(limit)) => raw.abs() > limit,
        _ => {
            return Err(Error::eval(
                "A cap limit and its adjustment mix money and scalars",
            ));
        }
    })
}
