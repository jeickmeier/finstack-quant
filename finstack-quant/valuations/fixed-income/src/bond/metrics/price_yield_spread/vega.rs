//! Signed holder cash sensitivity of embedded exercise rights per +0.01 model sigma.

use super::embedded_option_value::{held_at_oas, holder_option_value_paired};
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
    }
}

fn holder_option_value_at_vol(
    bond: &Bond,
    context: &MetricContext,
    model: ModelKey,
    channel: ShortRateSigma,
    volatility: f64,
) -> finstack_quant_core::Result<(f64, Option<Vec<f64>>)> {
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
    holder_option_value_paired(context, bumped, model)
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
            && (base_vol == 0.0 || down_vol == 0.0)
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
        let held = held_at_oas(bond.clone(), context)?;
        let (up, up_est) = holder_option_value_at_vol(&held, context, model, channel, up_vol)?;
        let (down, down_est) =
            holder_option_value_at_vol(&held, context, model, channel, down_vol)?;
        // E is the matched holder difference in whole native currency on each
        // side. For RatesCredit LSMC, pair per-estimator logical draws (including
        // against a deterministic boundary leg when `base_vol == 0.0 && hazard_sigma == 0.0`)
        // and enforce Student-t 95% CI half-width if requested (VALUATIONS-BONDS-18 §6).
        let scale = 0.01 / (up_vol - down_vol);
        let target_ci = held
            .instrument_pricing_overrides
            .model_config
            .mc_target_ci_half_width;
        let cash_vega = match (up_est, down_est) {
            (Some(u), Some(d)) => {
                let diff = crate::bond::pricing::tree::lsmc::paired_difference(
                    &u,
                    &d,
                    scale,
                    target_ci,
                    "embedded_option_vega",
                )?;
                context.insert_computed(
                    finstack_quant_valuations_core::metrics::MetricId::custom(
                        "embedded_option_vega_ci_half_width",
                    ),
                    diff.ci_half_width,
                )?;
                diff.mean
            }
            (Some(u), None) => {
                let d = vec![down; u.len()];
                let diff = crate::bond::pricing::tree::lsmc::paired_difference(
                    &u,
                    &d,
                    scale,
                    target_ci,
                    "embedded_option_vega",
                )?;
                context.insert_computed(
                    finstack_quant_valuations_core::metrics::MetricId::custom(
                        "embedded_option_vega_ci_half_width",
                    ),
                    diff.ci_half_width,
                )?;
                diff.mean
            }
            (None, Some(d)) => {
                let u = vec![up; d.len()];
                let diff = crate::bond::pricing::tree::lsmc::paired_difference(
                    &u,
                    &d,
                    scale,
                    target_ci,
                    "embedded_option_vega",
                )?;
                context.insert_computed(
                    finstack_quant_valuations_core::metrics::MetricId::custom(
                        "embedded_option_vega_ci_half_width",
                    ),
                    diff.ci_half_width,
                )?;
                diff.mean
            }
            (None, None) => (up - down) * scale,
        };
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
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use finstack_quant_valuations_core::metrics::MetricId;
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
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn rates_credit_vega_preserves_model_configuration_on_straight_leg() {
        let as_of = date!(2025 - 01 - 01);
        let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("RATES-CREDIT-VEGA".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond should build");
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
            .with_hazard_sigma(0.005);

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
        floor_only.return_floor = Some(
            ReturnFloorSpec::moic(
                1.0,
                crate::bond::IssuePrice::Par,
                crate::bond::ProtectionWindow::Full,
            )
            .window(ProtectionWindow::Between {
                start: date!(2028 - 01 - 01),
                end: date!(2028 - 01 - 02),
            }),
        );

        // An OAS of 0 discounts the promised cash at the risk-free rate, with
        // a spread that moves by 60% of the 0.5% hazard volatility. Neither
        // factor reverts, so their sum is one normal factor of volatility
        // sqrt(rate^2 + 0.3%^2), integrated independently on a Gaussian grid.
        // At 0.5% and 2.5% rate volatility the Jan 1 call costs USD 33.833
        // and 49.889. Allowing exercise on Jan 2 as well gives USD 33.833 and
        // 49.899 for the floor. USD 0.75 is five Monte Carlo standard errors
        // at the default 20,000 independent estimators.
        for (label, instrument, expected) in
            [("call", bond, -8.028), ("return floor", floor_only, -8.033)]
        {
            let result = instrument
                .price_with_metrics(
                    &market,
                    as_of,
                    &[MetricId::EmbeddedOptionVega],
                    Default::default(),
                )
                .unwrap_or_else(|error| panic!("{label} vega failed: {error}"));
            let vega = result.get_measures()[&MetricId::EmbeddedOptionVega];
            assert!((vega - expected).abs() < 0.75, "{label} vega {vega}");
        }
    }

    fn saturated_rate_case() -> (Bond, MarketContext, finstack_quant_core::dates::Date) {
        let as_of = date!(2024 - 07 - 15);
        let mut bond = {
    let __issue = date!(2024 - 01 - 15);
    let __maturity = date!(2029 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.0425).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("RATES-CREDIT-VEGA-SATURATED".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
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
            .with_hazard_sigma(0.01);
        let model_config = &mut bond.instrument_pricing_overrides.model_config;
        model_config.hazard_mean_reversion = Some(0.02);
        model_config.rate_credit_correlation = Some(0.1);
        model_config.mc_paths = Some(64);
        model_config.mc_antithetic = Some(true);
        model_config.mc_seed_scenario = Some("vega_test".to_string());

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
        (bond, market, as_of)
    }

    #[test]
    fn rates_credit_vega_rejects_a_default_bump_that_removes_the_rate_factor() {
        let (bond, market, as_of) = saturated_rate_case();
        let error = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::EmbeddedOptionVega],
                Default::default(),
            )
            .expect_err("the default -1 point endpoint has zero rate volatility");
        assert!(error.to_string().contains("stochastic axes"), "{error}");
    }

    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn rates_credit_vega_survives_a_saturated_rate_marginal() {
        let (mut bond, market, as_of) = saturated_rate_case();
        // The requested 0.999999 point step leaves a positive 1e-8
        // rate volatility at the lower endpoint. Both factors stay active.
        bond.metric_pricing_overrides = bond
            .metric_pricing_overrides
            .with_vol_bump_decimal(0.009_999_99);
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::EmbeddedOptionVega],
                Default::default(),
            )
            .expect("vega at the requested step");
        // Independent 160-point Gauss-Hermite integration on each factor
        // at the 102 call, with 3%/2% reversion and 10% correlation.
        // The Gaussian benchmark gives -1,760 and -17,786 USD at the
        // endpoints. Allow USD 700 (about five standard errors) for the
        // production simulation with a nonnegative hazard process.
        let vega = result.get_measures()[&MetricId::EmbeddedOptionVega];
        assert!((vega - (-8_013.0)).abs() < 700.0, "vega {vega}");
    }

    #[test]
    fn standalone_vega_normalizes_equivalent_clean_and_dirty_quotes() {
        let as_of = date!(2025 - 01 - 01);
        let mut bond = {
    let __issue = date!(2024 - 01 - 15);
    let __maturity = date!(2030 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.06).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("QUOTE-NORMALIZED-VEGA".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond should build");
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2028 - 01 - 15),
                end: date!(2028 - 01 - 15),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: vec![],
        });
        let mut model = InstrumentPricingOverrides::default()
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03);
        model.model_config.tree_model =
            Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
        model.model_config.tree_steps = Some(100);
        model.model_config.oas_quote_compounding =
            Some(finstack_quant_core::math::Compounding::Continuous);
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
        // US corporate T+1 settles Jan 2. From Jul 15 the US 30/360
        // accrual is 167 days on USD 1,000 at 6%.
        let quote_context =
            crate::bond::pricing::settlement::QuoteDateContext::new(&bond, &market, as_of)
                .expect("quote context");
        assert_eq!(quote_context.quote_date, date!(2025 - 01 - 02));
        assert!(
            (quote_context
                .accrued_at_quote_date()
                .expect("supported coupon quotation")
                - 27.833_333_333_333_332)
                .abs()
                < 1e-10
        );

        // Under VALUATIONS-BONDS-02 §5 & -12 §7, OAS solves at valuation date
        // `as_of` on `J(s) - F*Q = 0`; equivalent clean and dirty quotes must
        // produce the identical standalone vega.
        let mut vegas = Vec::new();
        for quote in [
            model.clone().with_quoted_clean_price_pct(100.0),
            model.with_quoted_dirty_price_currency(1_027.833_333_333_333_3),
        ] {
            let mut quoted = bond.clone();
            quoted.instrument_pricing_overrides = quote;
            let result = quoted
                .price_with_metrics(
                    &market,
                    as_of,
                    &[MetricId::EmbeddedOptionVega],
                    Default::default(),
                )
                .expect("standalone vega");
            let vega = result.get_measures()[&MetricId::EmbeddedOptionVega];
            assert!(vega < -5.0 && vega > -20.0, "vega {vega}");
            vegas.push(vega);
        }
        assert!(
            (vegas[0] - vegas[1]).abs() < 1e-9,
            "clean vs dirty vega mismatch: {} vs {}",
            vegas[0],
            vegas[1]
        );
    }
}
