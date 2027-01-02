//! Checked transformations of existing typed forecast inputs.

use crate::adapters::curves::map_curve_lookup_err;
use crate::error::{Error, Result};
use crate::spec::RateBindingSpec;
use crate::{RateSource, StatementEffect};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::units::checked_scale_pct;
use finstack_quant_core::math::{Compounding, stable_positive_log_ratio};
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec, NodeValueType};

#[derive(Clone, Copy)]
pub(crate) enum ForecastEdit {
    Scale(f64),
    Assign(AmountOrScalar),
}

impl ForecastEdit {
    pub(crate) fn apply(self, before: AmountOrScalar) -> Result<AmountOrScalar> {
        match (self, before) {
            (Self::Scale(pct), AmountOrScalar::Scalar(base)) => checked_scale_pct(base, pct)
                .map(AmountOrScalar::Scalar)
                .map_err(|_| {
                    Error::Validation(format!(
                        "Statement forecast value {base} cannot be represented after a {pct}% shock"
                    ))
                }),
            (Self::Scale(pct), AmountOrScalar::Amount(money)) => {
                Ok(AmountOrScalar::Amount(money.checked_scale_pct(pct)?))
            }
            (Self::Assign(value), _) if value.currency() == before.currency() => Ok(value),
            (Self::Assign(_), _) => Err(Error::Validation(
                "Statement forecast assignment must match the stored type and currency".into(),
            )),
        }
    }
}

/// Stage one edit in timeline order before touching the series. Never
/// materialize a missing cell or evaluate a forecast to obtain an input.
fn edit_forecast_values(
    model: &mut FinancialModelSpec,
    node_id: &str,
    edit: ForecastEdit,
) -> Result<Vec<StatementEffect>> {
    let node = model
        .nodes
        .get_mut(node_id)
        .ok_or_else(|| Error::NodeNotFound {
            node_id: node_id.to_string(),
        })?;
    let mut effects = Vec::new();
    if let Some(values) = node.values.as_mut() {
        for period in model.periods.iter().filter(|p| !p.is_actual()) {
            let id = period.get_id();
            if let Some(&before) = values.get(&id) {
                effects.push(StatementEffect {
                    period: id,
                    before,
                    after: edit.apply(before)?,
                });
            }
        }
        for effect in &effects {
            values.insert(effect.period, effect.after);
        }
    }
    if effects.is_empty() {
        return Err(Error::Validation(format!(
            "Statement node '{node_id}' has no forecast period with a stored input"
        )));
    }
    Ok(effects)
}

pub(crate) fn apply_forecast_percent(
    model: &mut FinancialModelSpec,
    node_id: &str,
    pct: f64,
) -> Result<Vec<StatementEffect>> {
    edit_forecast_values(model, node_id, ForecastEdit::Scale(pct))
}

pub(crate) fn apply_forecast_assign(
    model: &mut FinancialModelSpec,
    node_id: &str,
    value: AmountOrScalar,
) -> Result<Vec<StatementEffect>> {
    edit_forecast_values(model, node_id, ForecastEdit::Assign(value))
}

/// Use the complete source evaluator separately at both resolved endpoints.
/// The output quote's year fraction must never change either source date.
fn binding_rate(binding: &RateBindingSpec, market: &MarketContext) -> Result<f64> {
    let id = binding.source.get_curve_id();
    let lookup_error = |err| map_curve_lookup_err(id.as_str(), err);
    let (start, end) = (binding.start, binding.end);
    let (first, last) = match &binding.source {
        RateSource::Discount { .. } => {
            let curve = market.get_discounting(id.as_str()).map_err(|mut error| {
                // The binding elects one discount role. Core lists both
                // concrete evaluators that can supply it in its diagnostic.
                if let finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::WrongCurveType { expected, .. },
                ) = &mut error
                {
                    *expected = "Discount".into();
                }
                lookup_error(error)
            })?;
            (curve.df_on_date(start)?, curve.df_on_date(end)?)
        }
        RateSource::Projection { index_id, .. } => {
            market.validate_projection_index(id, index_id)?;
            if let Some(source) = market.get_overnight_projection_source(id) {
                let curve = market.get_discount(source.as_str()).map_err(lookup_error)?;
                (curve.df_on_date(start)?, curve.df_on_date(end)?)
            } else {
                let curve = market.get_forward(id.as_str()).map_err(lookup_error)?;
                (curve.df_on_date(start)?, curve.df_on_date(end)?)
            }
        }
    };
    let accrual = binding.accrual()?;
    let growth = stable_positive_log_ratio(first, last)?;
    let continuous = growth / accrual;
    if growth != 0.0 && continuous == 0.0 {
        return Err(Error::Validation("Statement rate underflow".into()));
    }
    Compounding::Continuous
        .convert_rate(continuous, accrual, &binding.compounding)
        .map_err(|source| Error::RateBinding {
            node_id: binding.node_id.to_string(),
            curve_id: id.to_string(),
            source,
        })
}

pub(crate) fn update_rate_from_binding(
    binding: &RateBindingSpec,
    model: &mut FinancialModelSpec,
    market: &MarketContext,
) -> Result<Vec<StatementEffect>> {
    let node_id = binding.node_id.as_str();
    let node = model.get_node(node_id).ok_or_else(|| Error::NodeNotFound {
        node_id: node_id.to_string(),
    })?;
    if matches!(node.value_type, Some(NodeValueType::Monetary { .. }))
        || node
            .values
            .as_ref()
            .is_some_and(|values| values.values().any(AmountOrScalar::is_amount))
    {
        return Err(Error::Validation(format!(
            "Rate binding node '{node_id}' on '{}' must contain dimensionless scalar rates; monetary targets are not supported",
            binding.source.get_curve_id()
        )));
    }
    let rate = binding_rate(binding, market)?;
    apply_forecast_assign(model, node_id, AmountOrScalar::Scalar(rate))
}
#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::{Tenor, build_periods};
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
        let shocked = apply_forecast_percent(&mut model, "rate", -10.0).expect("shock");
        assert_eq!(shocked.len(), 1);
        assert_eq!(values(&model), [100.0, 180.0]);
        assert_eq!(
            apply_forecast_assign(&mut model, "rate", 300.0.into())
                .expect("assign")
                .len(),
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
            source: crate::RateSource::Discount {
                curve_id: "DISC".into(),
            },
            start: time::macros::date!(2025 - 01 - 01),
            end: time::macros::date!(2026 - 01 - 01),
            compounding: Compounding::Simple,
            day_count: DayCount::Act360,
            context: Default::default(),
        };
        update_rate_from_binding(&binding, &mut model, &market).expect("discount binding");
        let output = values(&model);
        assert_eq!(output[0], 100.0);
        assert!((output[1] - 0.050568752590051114).abs() < 1e-12);
        binding.source = RateSource::Projection {
            curve_id: "FWD".into(),
            index_id: "FWD".into(),
        };
        binding.start = date!(2026 - 01 - 01);
        binding.end = date!(2026 - 04 - 01);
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
            update_rate_from_binding(&binding, &mut model, &market).expect("forward binding");
            assert!((values(&model)[1] - expected).abs() < 1e-12);
            assert_eq!(values(&model)[0], 100.0);
        }
        // Neither role may be silently substituted for the other.
        for (source, expected_kind, actual_kind) in [
            (
                RateSource::Discount {
                    curve_id: "FWD".into(),
                },
                "Discount",
                "Forward",
            ),
            (
                RateSource::Projection {
                    curve_id: "DISC".into(),
                    index_id: "FWD".into(),
                },
                "Forward",
                "Discount",
            ),
        ] {
            binding.source = source;
            let error = update_rate_from_binding(&binding, &mut model, &market)
                .expect_err("source role mismatch");
            assert!(
                matches!(&error, Error::Core(finstack_quant_core::Error::Input(
                    finstack_quant_core::InputError::WrongCurveType { id, expected, actual }
                )) if id == binding.source.get_curve_id().as_str()
                    && expected == expected_kind && actual == actual_kind),
                "{error:?}"
            );
            assert!((values(&model)[1] - 0.07810565668599984).abs() < 1e-12);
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
            source: crate::RateSource::Discount {
                curve_id: "DISC".into(),
            },
            start: time::macros::date!(2025 - 01 - 01),
            end: time::macros::date!(2026 - 01 - 01),
            compounding: Compounding::Continuous,
            day_count: finstack_quant_core::dates::DayCount::Act365F,
            context: Default::default(),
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
        update_rate_from_binding(&binding, &mut model, &market).expect("continuous rate");
        // 310 ln(10), from the factor 1e-310 over one ACT/365F year.
        assert!((rate(&model) - 713.8013788281542).abs() < 1e-9);

        // The simple rate over that year is about 1e310, which f64 cannot hold.
        binding.compounding = Compounding::Simple;
        update_rate_from_binding(&binding, &mut model, &market).expect_err("simple rate overflows");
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
            source: crate::RateSource::Discount {
                curve_id: "HZD".into(),
            },
            start: time::macros::date!(2025 - 01 - 01),
            end: time::macros::date!(2026 - 01 - 01),
            compounding: Compounding::Continuous,
            day_count: finstack_quant_core::dates::DayCount::Act365F,
            context: Default::default(),
        };
        let err = update_rate_from_binding(&binding, &mut model, &market)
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
        let err = apply_forecast_percent(&mut model, "huge_scalar", 100.0)
            .expect_err("scalar overflow must fail");
        assert!(matches!(err, Error::Validation(_)));

        // The smallest positive f64, read as a percentage, has no f64 fraction.
        let err = apply_forecast_percent(&mut model, "huge_scalar", f64::from_bits(1))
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
        apply_forecast_percent(&mut model, "big_money", 1e-15)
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
            apply_forecast_percent(&mut model, "tiny_money", pct)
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
