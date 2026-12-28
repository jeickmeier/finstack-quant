//! Statement shock and rate binding adapters.

use crate::error::{Error, Result};
use crate::spec::RateBindingSpec;
use finstack_quant_core::dates::{BusinessDayConvention, HolidayCalendar, Tenor};
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::elementary;
use finstack_quant_core::math::units::checked_scale_pct;
use finstack_quant_statements::evaluator::{Evaluator, ObservationCutoff};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_statements::types::{AmountOrScalar, NodeSpec, NodeValueType};
use indexmap::IndexMap;

/// How a forecast shock rewrites one forecast-period value.
#[derive(Clone, Copy)]
enum ForecastEdit<'a> {
    /// Scale by percentage `pct` (`10.0` is +10%). A spec-driven period starts
    /// from its value evaluated against `market` at `as_of`.
    Scale {
        pct: f64,
        market: &'a MarketContext,
        as_of: Date,
    },
    /// Replace with this value, in the node's units.
    Assign(f64),
}

/// Scale a scalar forecast value, naming the statement shock on failure.
fn scale_scalar(base: f64, pct: f64) -> Result<f64> {
    checked_scale_pct(base, pct).map_err(|_| {
        Error::Validation(format!(
            "Statement forecast value {base} cannot be represented after a {pct}% shock"
        ))
    })
}

/// Forecast periods of `node` a forecast shock rewrites: every forecast period
/// holding an explicit value and, when the node carries a `ForecastSpec`, every
/// other forecast period too. An explicit value outranks the spec
/// (Value > Forecast), so writing one is how a shock reaches a period the spec
/// would otherwise produce.
fn forecast_targets(model: &FinancialModelSpec, node: &NodeSpec) -> Vec<(PeriodId, bool)> {
    model
        .periods
        .iter()
        .filter(|period| !period.is_actual())
        .filter_map(|period| {
            let explicit = node
                .values
                .as_ref()
                .is_some_and(|values| values.contains_key(&period.get_id()));
            (explicit || node.forecast.is_some()).then_some((period.get_id(), explicit))
        })
        .collect()
}

/// Whether a forecast shock on `node_id` has any forecast period to change.
///
/// # Arguments
/// * `model` - Statement model holding the node and its period plan.
/// * `node_id` - Exact node identifier; a missing node returns `NodeNotFound`.
pub(crate) fn has_forecast_targets(model: &FinancialModelSpec, node_id: &str) -> Result<bool> {
    let node = model.get_node(node_id).ok_or_else(|| Error::NodeNotFound {
        node_id: node_id.to_string(),
    })?;
    Ok(!forecast_targets(model, node).is_empty())
}

/// Apply `edit` to the forecast periods of `node_id` and return how many
/// values changed. An error in any period leaves the node unchanged.
fn edit_forecast_values(
    model: &mut FinancialModelSpec,
    node_id: &str,
    edit: ForecastEdit<'_>,
) -> Result<usize> {
    let node = model.get_node(node_id).ok_or_else(|| Error::NodeNotFound {
        node_id: node_id.to_string(),
    })?;
    let targets = forecast_targets(model, node);
    let currency = match node.value_type {
        Some(NodeValueType::Monetary { currency }) => Some(currency),
        _ => node.values.as_ref().and_then(|values| {
            values.values().find_map(|value| match value {
                AmountOrScalar::Amount(money) => Some(money.currency()),
                AmountOrScalar::Scalar(_) => None,
            })
        }),
    };
    let evaluated = match edit {
        ForecastEdit::Scale { market, as_of, .. }
            if targets.iter().any(|(_, explicit)| !explicit) =>
        {
            Some(Evaluator::new().evaluate_with_market(
                model,
                market,
                as_of,
                ObservationCutoff::FullSnapshot,
            )?)
        }
        _ => None,
    };
    let order: IndexMap<PeriodId, usize> = model
        .periods
        .iter()
        .enumerate()
        .map(|(index, period)| (period.get_id(), index))
        .collect();

    let node = model
        .get_node_mut(node_id)
        .ok_or_else(|| Error::NodeNotFound {
            node_id: node_id.to_string(),
        })?;
    let mut values = node.values.clone().unwrap_or_default();
    for &(period_id, explicit) in &targets {
        if explicit {
            let value = values.get_mut(&period_id).ok_or_else(|| {
                Error::Internal(format!("forecast period {period_id} lost its value"))
            })?;
            *value = match (edit, &*value) {
                (ForecastEdit::Scale { pct, .. }, AmountOrScalar::Scalar(s)) => {
                    AmountOrScalar::Scalar(scale_scalar(*s, pct)?)
                }
                (ForecastEdit::Scale { pct, .. }, AmountOrScalar::Amount(money)) => {
                    AmountOrScalar::Amount(money.checked_scale_pct(pct)?)
                }
                (ForecastEdit::Assign(v), AmountOrScalar::Scalar(_)) => AmountOrScalar::Scalar(v),
                (ForecastEdit::Assign(v), AmountOrScalar::Amount(money)) => {
                    AmountOrScalar::amount(v, money.currency())?
                }
            };
        } else {
            let value = match (edit, currency) {
                (ForecastEdit::Assign(v), Some(ccy)) => AmountOrScalar::amount(v, ccy)?,
                (ForecastEdit::Assign(v), None) => AmountOrScalar::Scalar(v),
                (ForecastEdit::Scale { pct, .. }, currency) => {
                    let base = evaluated
                        .as_ref()
                        .and_then(|results| results.get(node_id, &period_id))
                        .ok_or_else(|| {
                            Error::Validation(format!(
                                "Statement node '{node_id}' has no evaluated forecast value in \
                                 period {period_id} to shock"
                            ))
                        })?;
                    match currency {
                        Some(ccy) => AmountOrScalar::Amount(
                            finstack_quant_core::money::Money::new(base, ccy)?
                                .checked_scale_pct(pct)?,
                        ),
                        None => AmountOrScalar::Scalar(scale_scalar(base, pct)?),
                    }
                }
            };
            values.insert(period_id, value);
        }
    }
    values.sort_by_cached_key(|period_id, _| order.get(period_id).copied().unwrap_or(usize::MAX));
    node.values = Some(values);
    Ok(targets.len())
}

/// Apply a percentage change to a statement node's forecast periods and
/// return how many values changed. Actual periods are preserved.
///
/// Explicit forecast-period values are scaled in place. When the node carries
/// a `ForecastSpec`, each forecast period without an explicit value receives
/// its evaluated value times the factor as an explicit value, which outranks
/// the spec (Value > Forecast); the spec no longer drives those periods.
///
/// # Arguments
/// * `model` - Statement model containing period classifications and node values.
/// * `node_id` - Exact node identifier; missing nodes return `NodeNotFound`.
/// * `pct` - Multiplicative shock in percent (`-10.0` reduces forecasts by 10%).
/// * `market` - Market the model is evaluated against for spec-driven periods
///   (capital-structure pricing).
/// * `as_of` - Valuation date of that evaluation.
pub(crate) fn apply_forecast_percent(
    model: &mut FinancialModelSpec,
    node_id: &str,
    pct: f64,
    market: &MarketContext,
    as_of: Date,
) -> Result<usize> {
    edit_forecast_values(model, node_id, ForecastEdit::Scale { pct, market, as_of })
}

/// Assign a value to every forecast period of a node and return how many
/// values changed. Actual periods, monetary currency, and monetary versus
/// scalar value types are preserved; when the node carries a `ForecastSpec`
/// every forecast period receives the value as an explicit override.
///
/// # Arguments
/// * `model` - Statement model containing period classifications and node values.
/// * `node_id` - Exact node identifier; missing nodes return `NodeNotFound`.
/// * `value` - Finite numeric value replacing the forecasts, in the node's
///   existing units; monetary values retain their currency and use major units.
pub(crate) fn apply_forecast_assign(
    model: &mut FinancialModelSpec,
    node_id: &str,
    value: f64,
) -> Result<usize> {
    edit_forecast_values(model, node_id, ForecastEdit::Assign(value))
}

/// Update a statement rate node using a full [`RateBindingSpec`] and return
/// how many forecast values were assigned.
///
/// # Curve lookup order
///
/// The binding's `curve_id` is resolved against the **discount** collection
/// first, then the **forward** collection. If the same identifier exists in
/// both, the discount curve wins and the forward curve is never consulted —
/// use distinct identifiers per collection when both must be addressable.
///
/// # Arguments
/// * `binding` - Node, curve, maturity tenor, output compounding and day count.
///   Output day count changes quoting units while retaining the native curve's
///   accumulation factor at the same dates.
/// * `model` - Statement model whose scalar forecast rates are replaced; actuals stay fixed.
///   Monetary target nodes are rejected because annualized rates are dimensionless.
/// * `market` - Discount and forward curves used to obtain annualized decimal rates.
///   A discount curve yields the zero rate to `tenor`; a forward curve yields
///   the forward over `[base + tenor, base + tenor + index_tenor]` from its
///   projection-factor growth and must carry `index_tenor` metadata.
/// * `calendar` - Optional calendar for Modified Following tenor date adjustments;
///   without one, tenor dates are unadjusted.
pub(crate) fn update_rate_from_binding(
    binding: &RateBindingSpec,
    model: &mut FinancialModelSpec,
    market: &MarketContext,
    calendar: Option<&dyn HolidayCalendar>,
) -> Result<usize> {
    let node = model
        .get_node(binding.node_id.as_str())
        .ok_or_else(|| Error::NodeNotFound {
            node_id: binding.node_id.as_str().to_string(),
        })?;
    if matches!(node.value_type, Some(NodeValueType::Monetary { .. }))
        || node.values.as_ref().is_some_and(|values| {
            values
                .values()
                .any(|value| matches!(value, AmountOrScalar::Amount(_)))
        })
    {
        return Err(Error::Validation(format!(
            "Rate binding node '{}' must contain dimensionless scalar rates; monetary targets are not supported",
            binding.node_id
        )));
    }

    let curve_id = binding.curve_id.as_str();
    // Tenor dates roll Modified Following on the supplied calendar; without
    // one they stay unadjusted, which is the only convention a calendar-free
    // roll admits (CORE-CONVENTIONS-007 #5).
    let roll = if calendar.is_some() {
        BusinessDayConvention::ModifiedFollowing
    } else {
        BusinessDayConvention::Unadjusted
    };

    let disc_err = match market.get_discount(curve_id) {
        Ok(curve) => {
            let effective_day_count = binding.day_count.unwrap_or(curve.day_count());
            let (tenor, tenor_years) = resolve_binding_tenor(
                binding,
                "discount",
                curve.base_date(),
                curve.day_count(),
                curve.knots().last().copied(),
                calendar,
                roll,
            )?;
            let zero = curve.zero_rate(
                tenor_years,
                finstack_quant_core::math::Compounding::Continuous,
            )?;
            let output_years = tenor.to_years_with_context(
                curve.base_date(),
                calendar,
                roll,
                effective_day_count,
                finstack_quant_core::dates::DayCountContext::default(),
            )?;
            if !output_years.is_finite() || output_years <= 0.0 {
                return Err(Error::Validation(format!(
                    "Discount curve '{curve_id}' has non-positive accrual period \
                     ({output_years:.6}y); cannot convert zero rate"
                )));
            }
            let converted = Compounding::Continuous.convert_rate(
                zero * tenor_years / output_years,
                output_years,
                &binding.compounding,
            )?;
            return apply_forecast_assign(model, binding.node_id.as_str(), converted);
        }
        Err(err) => err,
    };

    let fwd_err = match market.get_forward(curve_id) {
        Ok(curve) => {
            let effective_day_count = binding.day_count.unwrap_or(curve.day_count());
            let (tenor, _) = resolve_binding_tenor(
                binding,
                "forward",
                curve.base_date(),
                curve.day_count(),
                curve.knots().last().copied(),
                calendar,
                roll,
            )?;
            let index_tenor = curve.index_tenor().ok_or_else(|| {
                Error::Validation(format!(
                    "Forward curve '{curve_id}' requires index_tenor metadata for rate binding"
                ))
            })?;
            let forward_start = tenor.add_to_date(curve.base_date(), calendar, roll)?;
            let forward_end = index_tenor.add_to_date(forward_start, calendar, roll)?;
            let output_accrual = index_tenor.to_years_with_context(
                forward_start,
                calendar,
                roll,
                effective_day_count,
                finstack_quant_core::dates::DayCountContext::default(),
            )?;
            if !output_accrual.is_finite() || output_accrual <= 0.0 {
                return Err(Error::Validation(format!(
                    "Forward curve '{curve_id}' has non-positive accrual period \
                     ({output_accrual:.6}y); cannot convert projected forward rate"
                )));
            }

            // The projection-factor growth over the index period is the
            // convention-free accumulation; only the output quote basis annualizes it.
            let log_growth = -elementary::log(curve.df_between_dates(forward_start, forward_end)?);
            let converted = Compounding::Continuous.convert_rate(
                log_growth / output_accrual,
                output_accrual,
                &binding.compounding,
            )?;
            return apply_forecast_assign(model, binding.node_id.as_str(), converted);
        }
        Err(err) => err,
    };

    let mapped = crate::adapters::curves::map_curve_lookup_err(curve_id, disc_err);
    if matches!(mapped, Error::Core(_)) {
        return Err(mapped);
    }
    Err(crate::adapters::curves::map_curve_lookup_err(
        curve_id, fwd_err,
    ))
}

fn resolve_binding_tenor(
    binding: &RateBindingSpec,
    curve_kind: &str,
    base_date: Date,
    day_count: finstack_quant_core::dates::DayCount,
    max_t: Option<f64>,
    calendar: Option<&dyn HolidayCalendar>,
    roll: BusinessDayConvention,
) -> Result<(Tenor, f64)> {
    let tenor = Tenor::parse(&binding.tenor).map_err(|e| Error::InvalidTenor(e.to_string()))?;
    let years = tenor.to_years_with_context(
        base_date,
        calendar,
        roll,
        day_count,
        finstack_quant_core::dates::DayCountContext::default(),
    )?;
    if let Some(max_t) = max_t
        && years > max_t + 1e-8
    {
        return Err(Error::Validation(format!(
            "Tenor {} ({years:.4}y) is out of range for {curve_kind} curve {} (max {max_t:.4}y)",
            binding.tenor, binding.curve_id
        )));
    }
    Ok((tenor, years))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::build_periods;
    use finstack_quant_statements::types::{NodeSpec, NodeType};
    use indexmap::IndexMap;

    #[test]
    fn forecast_shocks_and_bindings_preserve_actuals_and_rate_economics() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
        use time::macros::date;
        let periods = build_periods("2025Q1..Q2", Some("2025Q1"))
            .expect("periods")
            .into_periods();
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                periods.clone(),
            )
            .expect("valid period plan"),
        );
        model.nodes.insert(
            "rate".into(),
            NodeSpec::new("rate", NodeType::Value).with_values(IndexMap::from([
                (periods[0].get_id(), AmountOrScalar::Scalar(100.0)),
                (periods[1].get_id(), AmountOrScalar::Scalar(200.0)),
            ])),
        );
        let values = |m: &FinancialModelSpec| {
            m.get_node("rate")
                .expect("node")
                .values
                .as_ref()
                .expect("values")
                .values()
                .map(|v| match v {
                    AmountOrScalar::Scalar(s) => *s,
                    AmountOrScalar::Amount(_) => unreachable!(),
                })
                .collect::<Vec<_>>()
        };
        let base = date!(2025 - 01 - 01);
        let shocked =
            apply_forecast_percent(&mut model, "rate", -10.0, &MarketContext::new(), base)
                .expect("shock");
        assert_eq!(shocked, 1);
        assert_eq!(values(&model), [100.0, 180.0]);
        assert_eq!(
            apply_forecast_assign(&mut model, "rate", 300.0).expect("assign"),
            1
        );
        assert_eq!(values(&model), [100.0, 300.0]);
        let discount = DiscountCurve::builder("DISC")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, 0.951229424500714),
                (5.0, 0.7788007830714049),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount");
        let forward = ForwardCurve::builder("FWD")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .index_tenor(Tenor::quarterly())
            .knots([
                (0.0, 1.0),
                (1.0, 0.9559974818331),
                (5.0, 0.7046880897187134),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward");
        let market = MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(forward)
            .expect("insert market curve");
        let mut binding = RateBindingSpec {
            node_id: "rate".into(),
            curve_id: "DISC".into(),
            tenor: "1Y".into(),
            compounding: Compounding::Simple,
            day_count: Some(DayCount::Act360),
        };
        update_rate_from_binding(&binding, &mut model, &market, None).expect("discount binding");
        let output = values(&model);
        assert_eq!(output[0], 100.0);
        assert!((output[1] - 0.050568752590051114).abs() < 1e-12);
        binding.curve_id = "FWD".into();
        // Jan 1 to Apr 1 2026, 90 ACT/360 days. Offline log-linear
        // interpolation of the 4.5% and 7% continuously compounded zeros.
        for (compounding, expected) in [
            (Compounding::Simple, 0.07591691412383793),
            (Compounding::Continuous, 0.07520547945205479),
            (
                Compounding::Periodic(std::num::NonZeroU32::MIN),
                0.07810565668599984,
            ),
        ] {
            binding.compounding = compounding;
            update_rate_from_binding(&binding, &mut model, &market, None).expect("forward binding");
            assert!((values(&model)[1] - expected).abs() < 1e-12);
            assert_eq!(values(&model)[0], 100.0);
        }
    }

    #[test]
    fn rate_binding_accepts_a_factor_whose_reciprocal_overflows() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use time::macros::date;

        let base = date!(2025 - 01 - 01);
        let periods = build_periods("2025Q1..Q1", None)
            .expect("periods")
            .into_periods();
        let period = periods[0].get_id();
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                periods,
            )
            .expect("valid period plan"),
        );
        model.nodes.insert(
            "rate".into(),
            NodeSpec::new("rate", NodeType::Value)
                .with_values(IndexMap::from([(period, AmountOrScalar::Scalar(0.05))])),
        );
        let discount = DiscountCurve::builder("DISC")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 1e-310)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount");
        let market = MarketContext::new().insert(discount).expect("insert curve");
        let mut binding = RateBindingSpec {
            node_id: "rate".into(),
            curve_id: "DISC".into(),
            tenor: "1Y".into(),
            compounding: Compounding::Continuous,
            day_count: None,
        };
        let rate = |model: &FinancialModelSpec| match model
            .get_node("rate")
            .expect("node")
            .values
            .as_ref()
            .expect("values")[&period]
        {
            AmountOrScalar::Scalar(value) => value,
            AmountOrScalar::Amount(_) => unreachable!(),
        };
        update_rate_from_binding(&binding, &mut model, &market, None).expect("continuous rate");
        // 310 ln(10), from the factor 1e-310 over one ACT/365F year.
        assert!((rate(&model) - 713.8013788281542).abs() < 1e-9);

        // The simple rate over that year is about 1e310, which f64 cannot hold.
        binding.compounding = Compounding::Simple;
        update_rate_from_binding(&binding, &mut model, &market, None)
            .expect_err("simple rate overflows");
        assert!((rate(&model) - 713.8013788281542).abs() < 1e-9);
    }

    #[test]
    fn rate_binding_preserves_wrong_curve_type_for_hazard_curve() {
        use finstack_quant_core::InputError;
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        use time::macros::date;

        let base = date!(2025 - 01 - 01);
        let periods = build_periods("2025Q1..Q2", None)
            .expect("periods")
            .into_periods();
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                periods,
            )
            .expect("valid period plan"),
        );
        model
            .nodes
            .insert("rate".into(), NodeSpec::new("rate", NodeType::Value));
        let hazard = HazardCurve::builder("HZD")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(1.0, 0.01), (5.0, 0.02)])
            .build()
            .expect("hazard");
        let market = MarketContext::new().insert(hazard).expect("insert hazard");
        let binding = RateBindingSpec {
            node_id: "rate".into(),
            curve_id: "HZD".into(),
            tenor: "1Y".into(),
            compounding: Compounding::Continuous,
            day_count: None,
        };
        let err = update_rate_from_binding(&binding, &mut model, &market, None)
            .expect_err("hazard curve cannot serve a rate binding");
        assert!(matches!(
            err,
            Error::Core(finstack_quant_core::Error::Input(
                InputError::WrongCurveType {
                    ref id,
                    ref expected,
                    ref actual,
                }
            )) if id == "HZD" && expected == "Discount" && actual == "Hazard"
        ));
    }

    #[test]
    fn forecast_percent_rejects_scalar_overflow_and_scales_money_in_decimal() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::money::Money;
        use time::macros::date;

        let periods = build_periods("2025Q1..Q2", None)
            .expect("periods")
            .into_periods();
        let mut model = FinancialModelSpec::new(
            "test",
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                periods.clone(),
            )
            .expect("valid period plan"),
        );
        model.nodes.insert(
            "huge_scalar".into(),
            NodeSpec::new("huge_scalar", NodeType::Value).with_values(IndexMap::from([(
                periods[0].get_id(),
                AmountOrScalar::Scalar(1e308),
            )])),
        );
        let err = apply_forecast_percent(
            &mut model,
            "huge_scalar",
            100.0,
            &MarketContext::new(),
            date!(2025 - 01 - 01),
        )
        .expect_err("scalar overflow must fail");
        assert!(matches!(err, Error::Validation(_)));

        // The smallest positive f64, read as a percentage, has no f64 fraction.
        let err = apply_forecast_percent(
            &mut model,
            "huge_scalar",
            f64::from_bits(1),
            &MarketContext::new(),
            date!(2025 - 01 - 01),
        )
        .expect_err("a percentage without a fraction must fail");
        assert!(matches!(
            err,
            Error::Validation(ref message)
                if message.starts_with("Statement forecast value 1") && message.contains("after a 0.0")
        ));
        assert!(matches!(
            model
                .get_node("huge_scalar")
                .expect("node")
                .values
                .as_ref()
                .expect("values")[&periods[0].get_id()],
            AmountOrScalar::Scalar(1e308)
        ));

        let base_money =
            Money::from_decimal_str("100000000000000000000", Currency::USD).expect("base money");
        let expected_money = Money::from_decimal_str("100000000000000001000", Currency::USD)
            .expect("expected money");
        model.nodes.insert(
            "big_money".into(),
            NodeSpec::new("big_money", NodeType::Value).with_values(IndexMap::from([(
                periods[0].get_id(),
                AmountOrScalar::Amount(base_money),
            )])),
        );
        apply_forecast_percent(
            &mut model,
            "big_money",
            1e-15,
            &MarketContext::new(),
            date!(2025 - 01 - 01),
        )
        .expect("tiny shock on large Money succeeds");
        let updated = model
            .get_node("big_money")
            .expect("node")
            .values
            .as_ref()
            .expect("values")[&periods[0].get_id()];
        assert_eq!(updated, AmountOrScalar::Amount(expected_money));

        for (base_str, pct, expected_str) in [
            (
                "0.0000000000000000000000000005",
                30.0,
                "0.0000000000000000000000000006",
            ),
            (
                "0.0000000000000000000000000001",
                10.0,
                "0.0000000000000000000000000001",
            ),
        ] {
            let base = Money::from_decimal_str(base_str, Currency::USD).expect("base");
            let expected = Money::from_decimal_str(expected_str, Currency::USD).expect("expected");
            model.nodes.insert(
                "tiny_money".into(),
                NodeSpec::new("tiny_money", NodeType::Value).with_values(IndexMap::from([(
                    periods[0].get_id(),
                    AmountOrScalar::Amount(base),
                )])),
            );
            apply_forecast_percent(
                &mut model,
                "tiny_money",
                pct,
                &MarketContext::new(),
                date!(2025 - 01 - 01),
            )
            .expect("single-rounding scale succeeds");
            let got = model
                .get_node("tiny_money")
                .expect("node")
                .values
                .as_ref()
                .expect("values")[&periods[0].get_id()];
            assert_eq!(got, AmountOrScalar::Amount(expected));
        }
    }
}
