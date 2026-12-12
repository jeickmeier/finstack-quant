//! Signed holder cash sensitivity of embedded exercise rights per +0.01 model sigma.

use super::embedded_option_value::{holder_option_value, resolve_oas_decimal};
use crate::bond::Bond;
use crate::bond::pricing::tree::{TreeModelChoice, bond_tree_config};
use finstack_quant_core::Error;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use finstack_quant_valuations_core::pricer::ModelKey;

#[derive(Debug, Clone, Default)]
pub(crate) struct EmbeddedOptionVegaCalculator;

/// The short-rate volatility input the selected bond model reads.
#[derive(Debug, Clone, Copy)]
enum ShortRateSigma {
    /// Rates-credit lattice with a scalar short-rate sigma.
    RatesCredit,
    /// Rates-only Hull-White tree with the resolved mean reversion, pinned on
    /// every bumped clone so the bump moves σ alone.
    HullWhite { kappa: f64 },
    /// Rates-only Black-Derman-Toy tree: `model_config.bdt_sigma`.
    BlackDermanToy,
    /// Rates-only Black-Karasinski tree: `model_config.bk_sigma`. The mean
    /// reversion is an explicit override, so the bumped clone keeps it.
    BlackKarasinski,
}

/// Resolve which volatility input the model reads, and its base value.
fn short_rate_sigma(
    bond: &Bond,
    context: &MetricContext,
    model: ModelKey,
) -> finstack_quant_core::Result<(ShortRateSigma, f64)> {
    if model == ModelKey::RatesCredit {
        let sigma = bond
            .instrument_pricing_overrides
            .model_config
            .hw1f_sigma
            .ok_or_else(|| {
                Error::Validation(
                    "embedded_option_vega requires explicit rates-credit hw1f_sigma".into(),
                )
            })?;
        return Ok((ShortRateSigma::RatesCredit, sigma));
    }
    match bond_tree_config(bond, context.curves.as_ref())?.tree_model {
        TreeModelChoice::HullWhite { kappa, sigma } => {
            Ok((ShortRateSigma::HullWhite { kappa }, sigma))
        }
        TreeModelChoice::BlackDermanToy { sigma } => Ok((ShortRateSigma::BlackDermanToy, sigma)),
        TreeModelChoice::BlackKarasinski { sigma, .. } => {
            Ok((ShortRateSigma::BlackKarasinski, sigma))
        }
        TreeModelChoice::HoLee { .. } => Err(finstack_quant_core::Error::Validation(format!(
            "bond '{}' embedded_option_vega: the tree selected no short-rate volatility input",
            bond.id
        ))),
    }
}

fn holder_option_value_at_vol(
    bond: &Bond,
    context: &MetricContext,
    model: ModelKey,
    channel: ShortRateSigma,
    oas_decimal: f64,
    volatility: f64,
) -> finstack_quant_core::Result<f64> {
    let mut bumped = bond.clone();
    let model_config = &mut bumped.instrument_pricing_overrides.model_config;
    match channel {
        ShortRateSigma::RatesCredit => model_config.hw1f_sigma = Some(volatility),
        ShortRateSigma::HullWhite { kappa } => {
            model_config.hw1f_mean_reversion = Some(kappa);
            model_config.hw1f_sigma = Some(volatility);
        }
        ShortRateSigma::BlackDermanToy => model_config.bdt_sigma = Some(volatility),
        ShortRateSigma::BlackKarasinski => model_config.bk_sigma = Some(volatility),
    }
    // The straight leg keeps the bumped rate volatility and every credit-model
    // input, so it is valued under the same stochastic rates-credit process.
    holder_option_value(
        context,
        crate::bond::metrics::oas_pinned(bumped, oas_decimal),
        model,
    )
}

/// A one-sided move is admissible only when the full lower side crosses zero.
fn sigma_endpoints(sigma: f64, step: f64) -> finstack_quant_core::Result<(f64, f64)> {
    let upper = sigma + step;
    let lower = if step > sigma { sigma } else { sigma - step };
    if !sigma.is_finite()
        || sigma < 0.0
        || !upper.is_finite()
        || upper <= sigma
        || (step <= sigma && lower >= sigma)
    {
        return Err(Error::Validation(
            "embedded_option_vega requires a nonnegative model sigma and finite, represented positive bump".into()
        ));
    }
    Ok((lower, upper))
}

impl MetricCalculator for EmbeddedOptionVegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = context.instrument_as()?;
        if !bond.has_exercise_rights() {
            return Ok(0.0);
        }

        let model = crate::bond::metrics::active_model(context, bond);
        if !matches!(model, ModelKey::Tree | ModelKey::RatesCredit) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "embedded_option_vega requires model 'tree' or 'rates_credit'; selected '{}'",
                model.as_str()
            )));
        }

        let defaults = bump_config::resolve(context)?;
        let bump = defaults.vol_bump_decimal;
        let (channel, base_vol) = short_rate_sigma(bond, context, model)?;
        let (down_vol, up_vol) = sigma_endpoints(base_vol, bump)?;
        if matches!(channel, ShortRateSigma::RatesCredit)
            && down_vol == 0.0
            && bond
                .instrument_pricing_overrides
                .model_config
                .hazard_sigma
                .is_some_and(|sigma| sigma > 0.0)
        {
            return Err(Error::Validation(
                "embedded_option_vega cannot change the rates-credit stochastic axes".into(),
            ));
        }
        let oas_decimal = resolve_oas_decimal(bond, context)?;
        let up = holder_option_value_at_vol(bond, context, model, channel, oas_decimal, up_vol)?;
        let down =
            holder_option_value_at_vol(bond, context, model, channel, oas_decimal, down_vol)?;
        // E is the matched holder difference in whole native currency on each
        // side. The reporting increment is independent of the calculation step.
        let cash_vega = (up - down) / (up_vol - down_vol) * 0.01;
        if !cash_vega.is_finite() {
            return Err(Error::Validation(
                "embedded_option_vega returned non-finite cash sensitivity".into(),
            ));
        }
        Ok(cash_vega)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::{CallPut, CallPutSchedule, ProtectionWindow, ReturnFloorSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn represented_sigma_endpoints_keep_zero_and_only_use_the_center_at_the_boundary() {
        assert_eq!(sigma_endpoints(0.01, 0.01).unwrap(), (0.0, 0.02));
        assert_eq!(sigma_endpoints(0.0, 0.01).unwrap(), (0.0, 0.01));
        assert_eq!(sigma_endpoints(0.005, 0.01).unwrap(), (0.005, 0.015));
        for bump in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::MIN_POSITIVE] {
            assert!(sigma_endpoints(0.01, bump).is_err());
        }
        assert!(sigma_endpoints(f64::MAX, f64::MAX).is_err());
    }

    #[test]
    fn rates_credit_vega_preserves_model_configuration_on_straight_leg() {
        let as_of = date!(2025 - 01 - 01);
        let mut bond = Bond::fixed(
            "RATES-CREDIT-VEGA",
            Money::from((1_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture"),
            as_of,
            date!(2030 - 01 - 01),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("bond should build");
        bond.settlement_convention = None;
        bond.credit_curve_id = Some(CurveId::new("USD-CREDIT"));
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2028 - 01 - 01),
                end: date!(2028 - 01 - 01),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: vec![],
        });
        bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
            .with_quoted_oas(0.0)
            .with_hw1f_sigma(0.015)
            .with_hazard_sigma(0.005)
            .with_tree_steps(16)
            .with_mc_paths(128);

        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (5.0, 0.82)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve should build"),
            )
            .expect("insert market curve")
            .insert(
                HazardCurve::builder("USD-CREDIT")
                    .base_date(as_of)
                    .recovery_rate(0.4)
                    .knots([(5.0, 0.02)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .build()
                    .expect("hazard curve should build"),
            )
            .expect("insert market curve");
        let mut floor_only = bond.clone();
        floor_only.call_put = None;
        floor_only.return_floor = Some(ReturnFloorSpec::moic(1.0).window(
            ProtectionWindow::Between {
                start: date!(2028 - 01 - 01),
                end: date!(2028 - 01 - 02),
            },
        ));

        for (label, instrument) in [("call", bond), ("return floor", floor_only)] {
            let mut context = MetricContext::new(
                Arc::new(instrument),
                Arc::new(market.clone()),
                as_of,
                Money::from((1_000_i64, Currency::USD)),
                MetricContext::default_config(),
            );
            let vega = EmbeddedOptionVegaCalculator
                .calculate(&mut context)
                .unwrap_or_else(|error| panic!("{label} vega failed: {error}"));
            assert!(
                vega.is_finite(),
                "rates-credit {label} vega must be finite, got {vega}"
            );
            if label == "return floor" {
                assert!(
                    vega.abs() > 1.0e-8,
                    "floor-only bond must retain optionality in vega, got {vega}"
                );
            }
        }
    }

    /// With positive hazard sigma a zero rate sigma changes the joint
    /// process. A smaller authorized bump keeps both axes active, even
    /// when the rate marginal is numerically saturated.
    #[test]
    fn rates_credit_vega_survives_a_saturated_rate_marginal() {
        let as_of = date!(2024 - 07 - 15);
        let mut bond = Bond::fixed(
            "RATES-CREDIT-VEGA-SATURATED",
            Money::from((1_000_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.0425).expect("valid rate fixture"),
            date!(2024 - 01 - 15),
            date!(2029 - 01 - 15),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("bond should build");
        bond.credit_curve_id = Some(CurveId::new("ACME-HAZARD"));
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2026 - 01 - 15),
                end: date!(2026 - 01 - 15),
                price_pct_of_par: 102.0,
                make_whole: None,
            }],
            puts: vec![],
        });
        bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03)
            .with_hazard_sigma(0.01)
            .with_mc_paths(64);
        let model_config = &mut bond.instrument_pricing_overrides.model_config;
        model_config.hazard_mean_reversion = Some(0.02);
        model_config.rate_credit_correlation = Some(0.1);

        let base = date!(2023 - 12 - 28);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(base)
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .knots([(0.0, 1.0), (1.0, 0.97), (40.0, 0.3)])
                    .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve should build"),
            )
            .expect("insert market curve")
            .insert(
                HazardCurve::flat(
                    "ACME-HAZARD",
                    base,
                    0.02,
                    0.4,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("hazard curve"),
            )
            .expect("insert market curve");
        let mut context = MetricContext::new(
            Arc::new(bond),
            Arc::new(market),
            as_of,
            Money::from((1_000_000_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        let error = EmbeddedOptionVegaCalculator
            .calculate(&mut context)
            .expect_err("axis change");
        assert!(error.to_string().contains("stochastic axes"));
        context.set_metric_pricing_overrides(Some(
            finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::default()
                .with_vol_bump_decimal(0.01 - 1e-8),
        ));
        let vega = EmbeddedOptionVegaCalculator
            .calculate(&mut context)
            .expect("vega should price");
        assert!(vega.is_finite(), "vega must be finite, got {vega}");
    }

    #[test]
    fn standalone_vega_normalizes_equivalent_clean_and_dirty_quotes() {
        let as_of = date!(2025 - 01 - 01);
        let mut clean_bond = Bond::fixed(
            "QUOTE-NORMALIZED-VEGA",
            Money::from((1_000_i64, Currency::USD)),
            finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture"),
            date!(2024 - 01 - 15),
            date!(2030 - 01 - 15),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("bond should build");
        clean_bond.settlement_convention = None;
        clean_bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2028 - 01 - 15),
                end: date!(2028 - 01 - 15),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: vec![],
        });
        clean_bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
            .with_quoted_clean_price_pct(100.0)
            .with_hw1f_sigma(0.01)
            .with_tree_steps(16);
        clean_bond
            .instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.03);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (5.0, 0.82), (10.0, 0.65)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve should build"),
            )
            .expect("insert market curve");
        let quote_context =
            crate::bond::pricing::settlement::QuoteDateContext::new(&clean_bond, &market, as_of)
                .expect("quote context");
        let dirty_amount = quote_context.dirty_from_clean_pct(100.0, clean_bond.notional.amount());
        let mut dirty_bond = clean_bond.clone();
        dirty_bond
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = None;
        dirty_bond
            .instrument_pricing_overrides
            .market_quotes
            .quoted_dirty_price_currency = Some(dirty_amount);

        let calculate = |bond: Bond| {
            let mut context = MetricContext::new(
                Arc::new(bond),
                Arc::new(market.clone()),
                as_of,
                Money::from((1_000_i64, Currency::USD)),
                MetricContext::default_config(),
            );
            EmbeddedOptionVegaCalculator
                .calculate(&mut context)
                .expect("standalone vega")
        };
        let from_clean = calculate(clean_bond);
        let from_dirty = calculate(dirty_bond);
        assert!(
            (from_clean - from_dirty).abs() < 1.0e-8,
            "equivalent settlement clean and dirty quotes must resolve the same OAS: clean={from_clean}, dirty={from_dirty}"
        );
    }
}
