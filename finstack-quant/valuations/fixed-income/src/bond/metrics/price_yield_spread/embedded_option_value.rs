//! Embedded option value calculator for callable, putable, and return-floor bonds.
//!
//! Computes the theoretical value of embedded exercise rights by pricing:
//! 1. With call, put, and return-floor constraints → P_embedded
//! 2. Without those constraints under the same caller-selected model → P_straight
//!
//! The embedded option value is the difference between these prices.
//!
//! # Option Value Decomposition
//!
//! ## Callable Bonds (Issuer Owns the Call)
//!
//! ```text
//! V_call_holder = P_callable - P_straight  (negative)
//! ```
//!
//! The call option has positive value to the issuer, reducing the price
//! the investor pays.
//!
//! ## Putable Bonds (Investor Owns the Put)
//!
//! ```text
//! P_putable = P_straight + V_put
//! V_put = P_putable - P_straight  (positive)
//! ```
//!
//! The put option has positive value to the investor, increasing the price.
//!
//! ## Bonds with Both Options
//!
//! For bonds with both calls and puts, the metric returns the **net** option
//! value from the investor's perspective:
//!
//! ```text
//! V_net = P_embedded - P_straight
//! ```
//!
//! - Positive: Put value dominates (benefits investor)
//! - Negative: Call value dominates (benefits issuer)
//!
//! # Examples
//!
//! ```text
//! use finstack_quant_valuations_fixed_income::bond::Bond;
//! use finstack_quant_valuations_core::metrics::{MetricRegistry, MetricId};
//!
//! # let bond = Bond::example().unwrap();
//! // Register metrics and compute
//! // V_call_holder will be negative for callable bonds
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use crate::bond::Bond;
use crate::bond::metrics::reprice_selected;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::ModelKey;

/// The bond that the option-value measures reprice: a quoted bond held at its
/// OAS, and a bond without a quote as its curves value it.
pub(super) fn held_at_oas(
    bond: Bond,
    context: &MetricContext,
) -> finstack_quant_core::Result<Bond> {
    let oas = match context.computed.get(&MetricId::Oas) {
        Some(oas) => Some(*oas),
        None => super::oas::oas_decimal_from_quote_overrides(&bond, context)?,
    };
    Ok(match oas {
        Some(oas) => crate::bond::metrics::oas_pinned(bond, oas),
        None => bond,
    })
}

/// Remove only the exercise rights, preserving the spread and model inputs.
pub(super) fn straight_bond(mut bond: Bond) -> Bond {
    bond.call_put = None;
    bond.return_floor = None;
    bond
}

/// Holder value of the exercise rights of a [`held_at_oas`] bond: its price minus
/// the price of the same bond with the call/put schedule and return floor
/// removed, both under `model` at the context date.
///
/// For `ModelKey::RatesCredit`, forms exact per-estimator matched logical-draw
/// differences and validates the Student-t 95% confidence-interval half-width
/// when `mc_target_ci_half_width` is configured (VALUATIONS-BONDS-18 §6).
pub(super) fn holder_option_value_with_ci(
    context: &MetricContext,
    bond: Bond,
    model: ModelKey,
) -> finstack_quant_core::Result<(f64, Option<f64>)> {
    if model == ModelKey::RatesCredit {
        let target_ci = bond
            .instrument_pricing_overrides
            .model_config
            .mc_target_ci_half_width;
        let mut opt_leg = bond;
        opt_leg
            .instrument_pricing_overrides
            .model_config
            .mc_target_ci_half_width = None;
        let straight = straight_bond(opt_leg.clone());
        let (price_with_options, with_est) =
            crate::bond::pricing::tree::lsmc::capture_estimators(|| {
                reprice_selected(context, &opt_leg, model, &context.curves, context.as_of)
            })?;
        let (price_straight, straight_est) =
            crate::bond::pricing::tree::lsmc::capture_estimators(|| {
                reprice_selected(context, &straight, model, &context.curves, context.as_of)
            })?;
        if let (Some(up), Some(down)) = (with_est, straight_est) {
            let diff = crate::bond::pricing::tree::lsmc::paired_difference(
                &up,
                &down,
                1.0,
                target_ci,
                "embedded_option_value",
            )?;
            return Ok((diff.mean, Some(diff.ci_half_width)));
        }
        return Ok((price_with_options - price_straight, None));
    }
    let price_with_options =
        reprice_selected(context, &bond, model, &context.curves, context.as_of)?;
    let price_straight = reprice_selected(
        context,
        &straight_bond(bond),
        model,
        &context.curves,
        context.as_of,
    )?;
    Ok((price_with_options - price_straight, None))
}

pub(super) fn holder_option_value(
    context: &MetricContext,
    bond: Bond,
    model: ModelKey,
) -> finstack_quant_core::Result<f64> {
    Ok(holder_option_value_with_ci(context, bond, model)?.0)
}

/// Paired per-estimator option-value vector `(with_i - straight_i)` for
/// `ModelKey::RatesCredit`, falling back to scalar mean on deterministic paths.
pub(super) fn holder_option_value_paired(
    context: &MetricContext,
    bond: Bond,
    model: ModelKey,
) -> finstack_quant_core::Result<(f64, Option<Vec<f64>>)> {
    if model != ModelKey::RatesCredit {
        return Ok((holder_option_value(context, bond, model)?, None));
    }
    let mut opt_leg = bond;
    opt_leg
        .instrument_pricing_overrides
        .model_config
        .mc_target_ci_half_width = None;
    let straight = straight_bond(opt_leg.clone());
    let (price_with_options, with_est) =
        crate::bond::pricing::tree::lsmc::capture_estimators(|| {
            reprice_selected(context, &opt_leg, model, &context.curves, context.as_of)
        })?;
    let (price_straight, straight_est) =
        crate::bond::pricing::tree::lsmc::capture_estimators(|| {
            reprice_selected(context, &straight, model, &context.curves, context.as_of)
        })?;
    if let (Some(up), Some(down)) = (with_est, straight_est) {
        if up.len() != down.len() || up.len() < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "embedded_option_vega: paired LSMC legs have mismatched estimator counts ({} vs {})",
                up.len(),
                down.len()
            )));
        }
        let diffs: Vec<f64> = up.iter().zip(down.iter()).map(|(&u, &d)| u - d).collect();
        let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
        return Ok((mean, Some(diffs)));
    }
    Ok((price_with_options - price_straight, None))
}

/// Calculates the embedded option value for callable, putable, and
/// return-floor bonds.
///
/// Computes the difference between:
/// - The option-embedded bond price (with call/put/return-floor exercise decisions)
/// - The straight-bond price under the same caller-selected model and OAS
///
/// # Returns
///
/// - For **callable bonds**: Negative holder value (call reduces holder value)
/// - For **putable bonds**: Positive holder value (put increases holder value)
/// - For **bonds with both**: Net option value from investor perspective
/// - For **return-floor bonds**: Holder value of the protected redemption path
/// - For **straight bonds**: Zero (no embedded options)
///
/// The value is returned in **currency units** (same as bond notional).
///
/// # Dependencies
///
/// None. The metric reprices both legs through the caller-selected model and
/// pricer registry.
///
#[derive(Debug, Clone, Default)]
pub(crate) struct EmbeddedOptionValueCalculator;

impl MetricCalculator for EmbeddedOptionValueCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: Bond = context.instrument_as::<Bond>()?.clone();

        // If bond has no embedded options, return 0
        let has_options = bond.has_exercise_rights();

        if !has_options {
            return Ok(0.0);
        }

        let model = crate::bond::metrics::active_model(context, &bond);
        let (eov, ci_half_width) =
            holder_option_value_with_ci(context, held_at_oas(bond, context)?, model)?;
        if let Some(ci) = ci_half_width {
            context.insert_computed(MetricId::custom("embedded_option_value_ci_half_width"), ci)?;
        }
        Ok(eov)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::BondSettlementConvention;
    use crate::bond::CashflowSpec;
    use crate::bond::{CallPut, CallPutSchedule, ProtectionWindow, ReturnFloorSpec};
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
    use std::sync::Arc;
    use time::Month;

    fn create_test_market() -> MarketContext {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
        let discount_curve = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.85), (10.0, 0.70)])
            .interp(InterpStyle::LogLinear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("Valid curve");
        MarketContext::new()
            .insert(discount_curve)
            .expect("insert market curve")
    }

    fn create_callable_bond() -> Bond {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
        let call_date = Date::from_calendar_date(2027, Month::January, 1).expect("Valid date");

        let mut call_put = CallPutSchedule::default();
        call_put.calls.push(CallPut {
            start: call_date,
            end: call_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        });

        Bond::builder()
            .id("CALLABLE_BOND".into())
            .notional(Money::from((
                1000_i64,
                finstack_quant_core::currency::Currency::USD,
            )))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::semi_annual(),
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides {
                model_config:
                    finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig {
                        hw1f_sigma: Some(0.01),
                        hw1f_mean_reversion: Some(0.03),
                        tree_steps: Some(100),
                        tree_model: Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite),
                        oas_quote_compounding: Some(
                            finstack_quant_core::math::Compounding::Continuous,
                        ),
                        ..Default::default()
                    },
                ..Default::default()
            })
            .call_put_opt(Some(call_put))
            .attributes(Default::default())
            .settlement_convention_opt(Some(BondSettlementConvention {
                settlement_days: 2,
                settlement_calendar_id: Some("usny".into()),
        ..Default::default()
            }))
            .build()
            .expect("Valid bond")
    }

    fn create_putable_bond() -> Bond {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
        let put_date = Date::from_calendar_date(2027, Month::January, 1).expect("Valid date");

        let mut call_put = CallPutSchedule::default();
        call_put.puts.push(CallPut {
            start: put_date,
            end: put_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        });

        Bond::builder()
            .id("PUTABLE_BOND".into())
            .notional(Money::from((
                1000_i64,
                finstack_quant_core::currency::Currency::USD,
            )))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::semi_annual(),
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides {
                model_config:
                    finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig {
                        hw1f_sigma: Some(0.01),
                        hw1f_mean_reversion: Some(0.03),
                        tree_steps: Some(100),
                        tree_model: Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite),
                        ..Default::default()
                    },
                ..Default::default()
            })
            .call_put_opt(Some(call_put))
            .attributes(Default::default())
            .settlement_convention_opt(Some(BondSettlementConvention {
                settlement_days: 2,
                settlement_calendar_id: Some("usny".into()),
        ..Default::default()
            }))
            .build()
            .expect("Valid bond")
    }

    fn create_straight_bond() -> Bond {
        let issue = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");

        Bond::builder()
            .id("STRAIGHT_BOND".into())
            .notional(Money::from((
                1000_i64,
                finstack_quant_core::currency::Currency::USD,
            )))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::semi_annual(),
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides {
                model_config:
                    finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig {
                        hw1f_sigma: Some(0.01),
                        hw1f_mean_reversion: Some(0.03),
                        tree_steps: Some(100),
                        tree_model: Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite),
                        ..Default::default()
                    },
                ..Default::default()
            })
            .call_put_opt(None)
            .attributes(Default::default())
            .settlement_convention_opt(Some(BondSettlementConvention {
                settlement_days: 2,
                settlement_calendar_id: Some("usny".into()),
        ..Default::default()
            }))
            .build()
            .expect("Valid bond")
    }

    #[test]
    fn option_free_ytm_uses_the_straight_price_at_the_selected_spread() {
        // At zero rates and zero OAS the straight cash flows have zero yield.
        // The issuer's par call reduces the price of this 5% bond.
        let as_of = time::macros::date!(2025 - 01 - 01);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat(
                    "USD-OIS",
                    as_of,
                    0.0,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .unwrap(),
            )
            .unwrap();
        let mut bond = create_callable_bond();
        bond.instrument_pricing_overrides.market_quotes.quoted_oas = Some(0.0);
        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::OptionFreeYtm, MetricId::Ytm],
                Default::default(),
            )
            .expect("callable yield metrics");
        assert!(result.get_measures()["option_free_ytm"].abs() < 1e-9);
        assert!(result.get_measures()["ytm"] > 0.0);
    }

    fn standalone_eov(bond: Bond, market: MarketContext) -> f64 {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let base = bond.value(&market, as_of).expect("bond value");
        let mut context = MetricContext::new(
            Arc::new(bond),
            Arc::new(market),
            as_of,
            base,
            MetricContext::default_config(),
        );
        EmbeddedOptionValueCalculator
            .calculate(&mut context)
            .expect("standalone EOV")
    }

    #[test]
    fn straight_bond_returns_zero() {
        assert_eq!(
            standalone_eov(create_straight_bond(), create_test_market()),
            0.0
        );
    }

    // (a) Independent closed-form Jamshidian accuracy check (hw_base.py:
    // call -52.45712015714582, put 1.1883125198652351), and (b) segregated
    // 100-step exact-OU Hull–White lattice. The offline reference sums
    // exercise-date state prices against the coupon strip at each state.
    // It solves the three moment equations for the outgoing probabilities
    // and integrates the linearly interpolated kink with the cell correction.
    // This supersedes Euler hw_reference.py (call -52.46502388396085,
    // put 1.1959179352501452). The analytical check is unchanged.
    #[test]
    fn callable_and_putable_holder_values_use_the_configured_rate_model() {
        let call = standalone_eov(create_callable_bond(), create_test_market());
        let put = standalone_eov(create_putable_bond(), create_test_market());
        assert!(
            (call - -52.457_120_157_145_82).abs() < 0.02,
            "Jamshidian call: {call}"
        );
        assert!(
            (put - 1.188_312_519_865_235_1).abs() < 0.02,
            "Jamshidian put: {put}"
        );
        assert!((call - -52.461_494_454_742_49).abs() < 1e-9, "{call}");
        assert!((put - 1.192_380_943_145_414).abs() < 1e-9, "{put}");
    }

    #[test]
    fn floor_only_bond_has_option_value_against_fully_straight_leg() {
        let mut bond = create_straight_bond();
        // Attach the separately authorized contractual call (VALUATIONS-BONDS-05)
        // matching the independent par-call reference window.
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: time::macros::date!(2027 - 01 - 01),
                end: time::macros::date!(2027 - 01 - 02),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        bond.return_floor = Some(
            ReturnFloorSpec::moic(
                1.0,
                crate::bond::IssuePrice::Par,
                crate::bond::ProtectionWindow::Full,
            )
            .window(ProtectionWindow::Between {
                start: time::macros::date!(2027 - 01 - 01),
                end: time::macros::date!(2027 - 01 - 02),
            }),
        );
        // Same state-price calculation with both days of par protection. The
        // Saturday 2027-01-02 date settles Monday 2027-01-04 (WeekendsOnly)
        // with one day of coupon accrued to the contractual date
        // (USD 1,000 + 50/365). Condition the later exercise on the first
        // before integrating. Euler hw_settle_reference.py gave -52.562256880877555.
        let actual = standalone_eov(bond, create_test_market());
        assert!((actual - -52.558_691_457_884_49).abs() < 1e-8, "{actual}");
    }

    #[test]
    fn standalone_eov_normalizes_equivalent_clean_and_dirty_quotes() {
        let mut clean = create_callable_bond();
        clean
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(100.0);
        let mut dirty = create_callable_bond();
        // Jan 3 settlement, two days of ACT/365F accrued on USD 1,000.
        dirty
            .instrument_pricing_overrides
            .market_quotes
            .quoted_dirty_price_currency = Some(1_000.273_972_602_739_7);

        // Under VALUATIONS-BONDS-02 §5 & -12 §7, OAS solves at valuation date
        // `as_of` (Jan 1) on `J(s) - F*Q = 0`; equivalent clean and dirty
        // quotes must produce the identical option value.
        let clean_eov = standalone_eov(clean, create_test_market());
        let dirty_eov = standalone_eov(dirty, create_test_market());
        assert!(
            (clean_eov - dirty_eov).abs() < 1e-10,
            "{clean_eov} vs {dirty_eov}"
        );
        assert!(clean_eov < -20.0 && clean_eov > -35.0, "{clean_eov}");
    }

    #[test]
    fn credit_option_value_uses_same_rates_credit_model_for_straight_leg() {
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let mut bond = create_callable_bond();
        bond.credit_curve_id = Some("USD-CREDIT".into());
        bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
            .with_quoted_oas(0.0025)
            .with_hw1f_sigma(0.0)
            .with_hazard_sigma(0.0);
        bond.instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.0);
        bond.instrument_pricing_overrides
            .model_config
            .hazard_mean_reversion = Some(0.0);
        bond.instrument_pricing_overrides
            .model_config
            .oas_quote_compounding = Some(finstack_quant_core::math::Compounding::Continuous);
        let market = create_test_market()
            .insert(
                HazardCurve::builder("USD-CREDIT")
                    .base_date(as_of)
                    .recovery_rate(0.4)
                    .knots([(5.0, 0.02)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .build()
                    .expect("valid hazard curve"),
            )
            .expect("insert market curve");
        // Deterministic limit. Independent pricing of the promised cash, to the
        // par call and to maturity, at a 25 bp spread on the log-linear OIS
        // factors. The spread is the whole OAS, so the hazard curve adds nothing.
        let actual = standalone_eov(bond, market);
        assert!((actual - -44.118_932_419_208_704).abs() < 1e-8, "{actual}");
    }
}
