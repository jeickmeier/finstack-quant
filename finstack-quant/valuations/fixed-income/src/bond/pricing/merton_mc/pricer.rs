use super::MertonMcResult;
use super::calibration::{MertonMcCalibrationOutput, calibrate_parameter_to_market};
use crate::MertonMcConfig;
use crate::bond::Bond;
use crate::bond::pricing::time_basis::{
    BondModelSchedule, bond_cashflow_dfs_on_model_grid, bond_model_schedule,
    implied_flat_discount_rate_from_curve,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;
use indexmap::IndexMap;

// Pricer Registry Adapter

/// Coupon grid and flat discount rate for Merton MC, on consistent time bases.
struct MertonMcTimeBasis {
    schedule: BondModelSchedule,
    discount_rate: f64,
}

fn merton_mc_time_basis(
    bond: &Bond,
    disc: &DiscountCurve,
    as_of: finstack_quant_core::dates::Date,
    ctx: &PricingErrorContext,
) -> std::result::Result<MertonMcTimeBasis, PricingError> {
    let schedule = bond_model_schedule(bond, as_of)
        .map_err(|e| PricingError::model_failure_with_context(e.to_string(), ctx.clone()))?;
    let discount_rate = implied_flat_discount_rate_from_curve(
        disc,
        as_of,
        schedule.horizon,
        schedule.maturity_years,
    )
    .map_err(|e| PricingError::model_failure_with_context(e.to_string(), ctx.clone()))?;
    Ok(MertonMcTimeBasis {
        schedule,
        discount_rate,
    })
}

fn populate_cashflow_dfs_if_needed(
    config: &mut MertonMcConfig,
    disc: &DiscountCurve,
    as_of: finstack_quant_core::dates::Date,
    schedule: &BondModelSchedule,
    ctx: &PricingErrorContext,
) -> std::result::Result<(), PricingError> {
    if config.cashflow_dfs.is_none() && schedule.maturity_years > 0.0 {
        let dfs = bond_cashflow_dfs_on_model_grid(disc, as_of, schedule, config.steps_per_year)
            .map_err(|e| PricingError::model_failure_with_context(e.to_string(), ctx.clone()))?;
        config.cashflow_dfs = Some(dfs);
    }
    Ok(())
}

/// Merton structural Monte Carlo pricer for (PIK) bonds.
///
/// Registered under `PricerKey::new(InstrumentType::Bond, ModelKey::MertonMc)`;
/// see the module-level docs for configuration details and metric outputs.
pub(crate) struct SimpleBondMertonMcPricer;

struct MertonCashValidation {
    pv: f64,
    stderr_currency: f64,
    num_paths: usize,
}

impl SimpleBondMertonMcPricer {
    /// Validate, optionally calibrate, and run the Merton MC simulation.
    ///
    /// Returns the simulation result and, when the bond's Merton MC config
    /// requests calibration, the calibration output and independent cash
    /// validation diagnostics.
    fn run(
        bond: &Bond,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
        ctx: &PricingErrorContext,
    ) -> std::result::Result<
        (
            MertonMcResult,
            Option<(MertonMcCalibrationOutput, MertonCashValidation)>,
        ),
        PricingError,
    > {
        bond.validate_merton_mc_embedded_rights()
            .map_err(|error| PricingError::from_core(error, ctx.clone()))?;

        let base_config = bond.merton_mc_config.as_deref().ok_or_else(|| {
            PricingError::invalid_input_with_context(
                "MertonMc pricer requires bond.merton_mc_config",
                ctx.clone(),
            )
        })?;

        let disc = market
            .get_discount(bond.discount_curve_id.as_str())
            .map_err(|e| PricingError::model_failure_with_context(e.to_string(), ctx.clone()))?;

        let MertonMcTimeBasis {
            schedule,
            discount_rate,
        } = merton_mc_time_basis(bond, &disc, as_of, ctx)?;

        // Fit, validate cash-equivalent claim, and price on the same dated
        // discount knots. Structural drift comes from the model independently.
        let mut effective_config = base_config.clone();
        populate_cashflow_dfs_if_needed(&mut effective_config, &disc, as_of, &schedule, ctx)?;
        let request = finstack_quant_models::capture::path_request();
        let full_run = bond
            .merton_mc_run(request)
            .map_err(|e| PricingError::model_failure_with_context(e.to_string(), ctx.clone()))?;
        let calibration = if let Some(ref cal_spec) = base_config.calibration {
            let cal_output = calibrate_parameter_to_market(
                bond,
                market,
                as_of,
                discount_rate,
                &effective_config,
                cal_spec,
            )
            .map_err(|e| PricingError::model_failure_with_context(e.to_string(), ctx.clone()))?;
            effective_config.merton = cal_output.calibrated_merton.clone();
            effective_config.calibration = None;
            // Independent cash-validation stage (VALUATIONS-BONDS-09 §5, §7–§8):
            // re-price the cash-equivalent buyer claim `J_val(θ)` under the
            // reserved validation stage stream offset (`20_000_000`, strictly
            // disjoint from trial calibration `10_000_000` and contractual
            // pricing `0`) so `calibration_residual_pv = J_val(θ) − F·Q`
            // validates out-of-sample on the exact same claim and discount basis.
            let cash_bond =
                super::calibration::cash_equivalent_bond(bond, market, as_of).map_err(|e| {
                    PricingError::model_failure_with_context(e.to_string(), ctx.clone())
                })?;
            let quote_date = crate::bond::pricing::settlement::settlement_date(&cash_bond, as_of)
                .map_err(|e| {
                PricingError::model_failure_with_context(e.to_string(), ctx.clone())
            })?;
            let buyer_quote_date = (quote_date > as_of).then_some(quote_date);
            let val_run = crate::bond::pricing::merton_mc::MertonMcRun {
                capture: None,
                num_paths: full_run.num_paths,
                seed: full_run.seed,
                antithetic: full_run.antithetic,
            };
            let val_result = super::calibration::mc_cash_buyer_result(
                &cash_bond,
                as_of,
                discount_rate,
                &effective_config,
                &val_run,
                cal_output.calibrated_merton.clone(),
                super::calibration::CashBuyerStage {
                    stream_offset: super::engine::MERTON_VALIDATION_STREAM_OFFSET,
                    buyer_quote_date,
                },
            )
            .map_err(|e| PricingError::model_failure_with_context(e.to_string(), ctx.clone()))?;
            let cash_val_pv = val_result.dirty_price_pct / 100.0 * cash_bond.notional.amount();
            let val_stderr_currency =
                val_result.standard_error / 100.0 * cash_bond.notional.amount();
            let val_residual = cash_val_pv - cal_output.target_pv;
            // Enforce the explicit `calibration_validation_tolerance_pv` gate
            // directly against `|val_residual|` (VALUATIONS-BONDS-09 §7: no
            // `tolerance_pv + 5 * combined_se` fallback).
            let validation_gate = effective_config
                .calibration_validation_tolerance_pv
                .ok_or_else(|| {
                    PricingError::invalid_input_with_context(
                        "Merton MC calibration requires explicit calibration_validation_tolerance_pv",
                        ctx.clone(),
                    )
                })?;
            if !validation_gate.is_finite() || validation_gate <= 0.0 {
                return Err(PricingError::invalid_input_with_context(
                    format!(
                        "Merton MC calibration_validation_tolerance_pv must be finite and positive, got {validation_gate}"
                    ),
                    ctx.clone(),
                ));
            }
            if !val_residual.is_finite() || val_residual.abs() > validation_gate {
                return Err(PricingError::model_failure_with_context(
                    format!(
                        "Merton MC independent cash-validation residual ({val_residual:.6e}) \
                         exceeded calibration_validation_tolerance_pv ({validation_gate:.6e}; \
                         trial_tolerance_pv={}, val_stderr={val_stderr_currency:.6e}) \
                         for calibrated parameter {}",
                        cal_spec.tolerance_pv, cal_output.solved_parameter
                    ),
                    ctx.clone(),
                ));
            }
            if let Some(target_ci) = bond
                .instrument_pricing_overrides
                .model_config
                .mc_target_ci_half_width
            {
                let t_low = finstack_quant_core::math::special_functions::student_t_inv_cdf(
                    0.025,
                    (val_result.num_paths.saturating_sub(1)).max(1) as f64,
                )
                .map_err(|e| {
                    PricingError::model_failure_with_context(e.to_string(), ctx.clone())
                })?;
                let val_ci = (-t_low) * val_stderr_currency;
                if !val_ci.is_finite() || val_ci > target_ci {
                    return Err(PricingError::model_failure_with_context(
                        format!(
                            "Merton MC cash-validation 95% Student-t CI half-width ({val_ci:.6e}) \
                             exceeded mc_target_ci_half_width ({target_ci:.6e})"
                        ),
                        ctx.clone(),
                    ));
                }
            }
            Some((
                cal_output,
                MertonCashValidation {
                    pv: cash_val_pv,
                    stderr_currency: val_stderr_currency,
                    num_paths: val_result.num_paths,
                },
            ))
        } else {
            None
        };

        // ---- Full pricing pass -----------------------------------------
        let mut mc_result = bond
            .price_merton_mc_with_run(&effective_config, &full_run, discount_rate, as_of)
            .map_err(|e| PricingError::model_failure_with_context(e.to_string(), ctx.clone()))?;
        if let Some(captured) = mc_result.capture.take() {
            finstack_quant_models::capture::publish(captured);
        }
        Ok((mc_result, calibration))
    }

    fn error_context(bond: &Bond) -> PricingErrorContext {
        PricingErrorContext::new()
            .instrument_id(bond.id())
            .instrument_type(InstrumentType::Bond)
            .model(ModelKey::MertonMc)
            .curve_id(bond.discount_curve_id.as_str())
    }
}

impl Pricer for SimpleBondMertonMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Bond, ModelKey::MertonMc)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        use finstack_quant_valuations_core::metrics::MetricId;

        let bond = expect_inst::<Bond>(instrument, InstrumentType::Bond)?;
        let ctx = Self::error_context(bond);
        let (mc_result, calibration) = Self::run(bond, market, as_of, &ctx)?;

        let mc_dirty_pct = mc_result.dirty_price_pct;
        let pv_amount = mc_dirty_pct / 100.0 * bond.notional.amount();
        let pv = Money::from_model_value(pv_amount, bond.notional.currency())
            .map_err(|error| PricingError::from_core(error, ctx.clone()))?;

        let mut measures = IndexMap::new();
        if let Some(loss) = mc_result.expected_loss {
            measures.insert(MetricId::ExpectedLoss, loss);
        }
        measures.insert(
            MetricId::custom("default_rate"),
            mc_result.path_statistics.default_rate,
        );
        if let Some(avg_terminal_notional) = mc_result.path_statistics.avg_terminal_notional {
            measures.insert(
                MetricId::custom("avg_terminal_notional"),
                avg_terminal_notional,
            );
        }
        measures.insert(
            MetricId::custom("pik_fraction"),
            mc_result.average_pik_fraction,
        );
        measures.insert(MetricId::custom("mc_stderr"), mc_result.standard_error);
        measures.insert(MetricId::custom("mc_num_paths"), mc_result.num_paths as f64);
        measures.insert(
            MetricId::custom("mc_num_simulated_paths"),
            mc_result.num_simulated_paths as f64,
        );
        measures.insert(
            MetricId::custom("path_pv_dispersion_fraction"),
            mc_result.path_pv_dispersion_fraction,
        );
        if let Some(tail) = mc_result.expected_shortfall_95 {
            measures.insert(MetricId::custom("expected_shortfall_95"), tail);
        }

        if let Some((cal_output, cash_validation)) = calibration {
            let cash_residual_pv = cash_validation.pv - cal_output.target_pv;
            measures.insert(
                MetricId::custom("calibrated_debt_barrier"),
                cal_output.calibrated_merton.debt_barrier(),
            );
            measures.insert(
                MetricId::custom("calibrated_asset_vol"),
                cal_output.calibrated_merton.asset_vol(),
            );
            measures.insert(
                MetricId::custom("calibration_trial_residual_pv"),
                cal_output.residual_pv,
            );
            measures.insert(
                MetricId::custom("calibration_cash_validation_pv"),
                cash_validation.pv,
            );
            measures.insert(
                MetricId::custom("calibration_cash_validation_stderr"),
                cash_validation.stderr_currency,
            );
            measures.insert(
                MetricId::custom("calibration_cash_validation_paths"),
                cash_validation.num_paths as f64,
            );
            measures.insert(
                MetricId::custom("calibration_residual_pv"),
                cash_residual_pv,
            );
            measures.insert(
                MetricId::custom("calibration_iterations"),
                cal_output.iterations as f64,
            );
            measures.insert(
                MetricId::custom("calibration_target_pv"),
                cal_output.target_pv,
            );
            measures.insert(
                MetricId::custom("calibration_solved_parameter"),
                cal_output.solved_parameter,
            );
        }

        let result = ValuationResult::stamped(bond.id(), as_of, pv);
        result
            .with_measures(measures)
            .map_err(|error| PricingError::from_core(error, ctx))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let bond = expect_inst::<Bond>(instrument, InstrumentType::Bond)?;
        let (mc_result, _) = Self::run(bond, market, as_of, &Self::error_context(bond))?;
        Ok((
            mc_result.dirty_price_pct / 100.0 * bond.notional.amount(),
            bond.notional.currency(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::{CallPut, CallPutSchedule, ReturnFloorSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::StubKind;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::types::Rate;
    use finstack_quant_models::credit::MertonModel;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::pricer::PricingError;
    use time::macros::date;

    fn test_bond_and_config() -> (Bond, MertonMcConfig) {
        let config = MertonMcConfig::new(
            MertonModel::new(
                200.0,
                0.20,
                100.0,
                0.03,
                0.0,
                finstack_quant_models::credit::MertonBarrierType::Terminal,
                finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
            )
            .expect("valid Merton model"),
            0.40,
            12,
        )
        .expect("valid Merton MC config");
        let mut bond = {
    let __issue = date!(2024 - 01 - 15);
    let __maturity = date!(2029 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::ShortFront,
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
            .id("MERTON_OPTION_GUARD".into())
            .notional(Money::from((100_i64, Currency::USD)))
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
        .expect("valid bond")
        .with_merton_mc_config(config.clone());
        bond.instrument_pricing_overrides.model_config.mc_paths = Some(5_000);
        bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
        bond.instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("base".to_string());
        (bond, config)
    }

    // Offline terminal Merton valuation per 100 for the cash bond at
    // 2025-01-15. Default probability at the 2029-01-16 payment is
    // 0.0334942824. Five antithetic standard errors at 5,000 pairs.
    const CASH_BOND_PRICE: f64 = 105.526_374_650_762_2;
    const CASH_BOND_TOLERANCE: f64 = 0.49;

    #[test]
    fn merton_seed_comes_from_model_config_scenario() {
        use finstack_quant_models::capture::PathRequest;

        let (bond, config) = test_bond_and_config();
        let mut alternate = bond.clone();
        alternate
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("alt".to_string());
        // Retain one path to inspect run metadata after full pricing. The
        // two seeds are offline FNV-1a vectors for MERTON_OPTION_GUARD,
        // byte 0xff and the respective scenario label ("base" or "alt").
        let capture = PathRequest::sample(1, 7);
        for (instrument, seed) in [
            (bond, 11_558_596_989_893_990_542_u64),
            (alternate, 7_031_158_804_343_954_046_u64),
        ] {
            let result = instrument
                .price_merton_mc(&config, 0.03, date!(2025 - 01 - 15), Some(&capture))
                .expect("scenario price");
            assert_eq!(result.num_paths, 5_000);
            assert_eq!(result.num_simulated_paths, 10_000);
            assert!(
                (result.dirty_price_pct - CASH_BOND_PRICE).abs() < CASH_BOND_TOLERANCE,
                "clean price was {}",
                result.dirty_price_pct
            );
            let paths = result.capture.unwrap().paths.unwrap();
            assert_eq!(paths.run.unwrap().seed, Some(seed));
        }
    }

    fn test_market() -> MarketContext {
        MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(date!(2025 - 01 - 15))
                    .knots([(0.0, 1.0), (10.0, 0.7408182206817179)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("valid discount curve"),
            )
            .expect("insert market curve")
    }

    #[test]
    fn missing_benchmark_omits_loss_measures_and_retains_pv_and_dispersion() {
        use crate::{PikMode, PikSchedule};
        let (bond, config) = test_bond_and_config();
        let config = config
            .pik_schedule(PikSchedule::Uniform(PikMode::Toggle {
                cash_rate: 0.08,
                pik_rate: 0.08,
            }))
            .toggle_model(
                finstack_quant_models::credit::ToggleExerciseModel::threshold(
                    finstack_quant_models::credit::CreditStateVariable::Leverage,
                    0.8,
                    finstack_quant_models::credit::ThresholdDirection::Above,
                )
                .expect("model"),
            );
        let market = test_market();
        let price = |config| {
            SimpleBondMertonMcPricer
                .price_dyn(
                    &bond.clone().with_merton_mc_config(config),
                    &market,
                    date!(2025 - 01 - 15),
                )
                .expect("valuation")
        };
        let missing = price(config.clone());
        let elected = price(
            config
                .benchmark_pik_schedule(PikSchedule::Uniform(PikMode::Cash))
                .expect("cash benchmark"),
        );
        // Offline Gauss–Legendre integration over the eight dated lognormal
        // asset observations, splitting each integral at the leverage and
        // terminal default thresholds. An independent 500,000-pair run
        // estimates a 0.113 USD standard error at the default 5,000 pairs.
        for value in [missing.value, elected.value] {
            assert!(
                (value.amount() - 116.527_289_743_34).abs() < 0.57,
                "toggle PV was {value}"
            );
        }
        assert!(missing.get_metric("path_pv_dispersion_fraction").is_some());
        assert!(missing.get_metric("unexpected_loss").is_none());
        for key in ["expected_loss", "expected_shortfall_95"] {
            assert!(missing.get_metric(key).is_none());
            assert!(elected.get_metric(key).is_some());
        }
    }

    /// Merton config with default risk switched off: asset value far above a
    /// tiny barrier and negligible volatility, so every path survives.
    fn default_free_config() -> MertonMcConfig {
        MertonMcConfig::new(
            MertonModel::new(
                1.0e9,
                1e-8,
                1.0,
                0.04,
                0.0,
                finstack_quant_models::credit::MertonBarrierType::Terminal,
                finstack_quant_models::credit::AssetDynamics::GeometricBrownian,
            )
            .expect("valid Merton model"),
            0.40,
            12,
        )
        .expect("valid Merton MC config")
    }

    fn flat_act365_market(base: finstack_quant_core::dates::Date, rate: f64) -> MarketContext {
        MarketContext::new()
            .insert(
                DiscountCurve::flat(
                    "USD-OIS",
                    base,
                    rate,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("valid discount curve"),
            )
            .expect("insert market curve")
    }

    /// W1.3: a seasoned bond at zero default risk must price at the
    /// discounted DIRTY PV — the full next coupon is paid, not only the
    /// fraction accruing after `as_of`.
    ///
    /// Hand calculation: 5% 30/360 semi-annual bond paying 2.5 per 100 on
    /// Jan 14 / Jul 14 (all weekdays 2025–2028), maturity 2028-07-14,
    /// valued 2025-04-14 (half-way through the Jan–Jul 2025 period) on a
    /// flat 4% continuously compounded ACT/365F curve:
    /// `PV = Σ 2.5·e^{-0.04·d_i/365} + 100·e^{-0.04·d_N/365}`.
    #[test]
    fn seasoned_bond_at_zero_default_risk_prices_at_dirty_pv() {
        let as_of = date!(2025 - 04 - 14);
        let r = 0.04;
        let market = flat_act365_market(as_of, r);
        let bond = {
    let __issue = date!(2024 - 07 - 14);
    let __maturity = date!(2028 - 07 - 14);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("valid rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: StubKind::None,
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
            .id("MERTON_SEASONED".into())
            .notional(Money::from((100_i64, Currency::USD)))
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
        .expect("valid bond")
        .with_merton_mc_config(default_free_config());
        let mut bond = bond;
        bond.instrument_pricing_overrides.model_config.mc_paths = Some(64);
        bond.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
        bond.instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("seasoned_merton".to_string());

        let dirty_pv = 104.13133133161215;
        // Accrued at April 14 is USD 1.25 per 100 under 30/360.
        let clean_pv = 102.88133133161215;

        let pv = crate::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                &bond,
                ModelKey::MertonMc,
                &market,
                as_of,
                &[],
                PricingOptions::default(),
            )
            .expect("Merton pricing of a seasoned bond")
            .value
            .amount();
        assert!(
            (pv - dirty_pv).abs() < 1e-6,
            "Merton PV {pv} must equal hand dirty PV {dirty_pv}"
        );
        let direct = bond
            .price_merton_mc(&default_free_config(), r, as_of, None)
            .expect("direct Merton pricing");
        assert!((direct.dirty_price_pct - dirty_pv).abs() < 1e-9);
        // Under VALUATIONS-BONDS-09 §5, clean_price_pct is only defined when
        // quote_date == as_of (here settlement_days = 1 -> quote_date > as_of).
        assert!(direct.clean_price_pct.is_none());
        let _ = clean_pv;
    }

    /// W1.3: ACT/ACT (ICMA) bonds need the coupon frequency in the day-count
    /// context; the Merton model clock used to pass the default context and
    /// fail with `MissingFrequencyForActActIsma`.
    #[test]
    fn uk_gilt_merton_price_succeeds_and_matches_discount_pv_without_default_risk() {
        let as_of = date!(2025 - 04 - 14);
        let market = flat_act365_market(as_of, 0.04);
        let gilt = {
            let __issue = date!(2024 - 03 - 07);
            let __maturity = date!(2030 - 03 - 07);
            let __conv: crate::BondConvention = crate::BondConvention::UkGilt;
            let __rate: finstack_quant_core::types::Rate =
                Rate::from_decimal(0.04).expect("valid rate");
            finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(
                |__dec_rate| {
                    let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                        finstack_quant_cashflows::builder::ScheduleParamsInput {
                            frequency: __conv.frequency(),
                            day_count: __conv.day_count(),
                            business_day_convention: __conv.business_day_convention(),
                            calendar_id: Some(
                                __conv
                                    .calendar_id()
                                    .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                                    .into(),
                            ),
                            stub: __conv.stub_convention(),
                            grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue)
                                == __issue
                                && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                                    == __maturity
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
                        .id("UKT_MERTON".into())
                        .notional(Money::from((100_i64, Currency::GBP)))
                        .issue_date(__issue)
                        .maturity(__maturity)
                        .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                            finstack_quant_cashflows::builder::FixedCouponSpec {
                                coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                                rate: __dec_rate,
                                schedule: __schedule,
                            },
                        ))
                        .quote_compounding(__conv.quote_compounding())
                        .discount_curve_id("USD-OIS".into())
                        .settlement_convention(crate::bond::BondSettlementConvention {
                            settlement_days: __conv.settlement_days(),
                            settlement_calendar_id: match __conv {
                                crate::BondConvention::UsTreasury
                                | crate::BondConvention::UsAgency => Some("ficc_gsd".into()),
                                _ => __conv
                                    .calendar_id()
                                    .map(Into::into)
                                    .or_else(|| Some("weekends_only".into())),
                            },
                            ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                            ex_coupon_after_record: __conv == crate::BondConvention::UkGilt,
                            ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                        })
                        .build()
                },
            )
        }
        .expect("valid gilt")
        .with_merton_mc_config(default_free_config());
        let mut gilt = gilt;
        gilt.instrument_pricing_overrides.model_config.mc_paths = Some(64);
        gilt.instrument_pricing_overrides.model_config.mc_antithetic = Some(true);
        gilt.instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("gilt_merton".to_string());

        let merton = crate::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                &gilt,
                ModelKey::MertonMc,
                &market,
                as_of,
                &[],
                PricingOptions::default(),
            )
            .expect("ICMA gilt must price under Merton MC")
            .value
            .amount();
        let discount = crate::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                &gilt,
                ModelKey::Discounting,
                &market,
                as_of,
                &[],
                PricingOptions::default(),
            )
            .expect("discount PV")
            .value
            .amount();
        // Ten GBP 2 ICMA coupons and par at maturity. Independent QuantLib
        // UK settlement dates, ACT/365F discounting at a continuous 4%.
        let dirty_pv = 100.223_602_756_941_92;
        assert!((merton - dirty_pv).abs() < 1e-6, "{merton}");
        assert!((discount - dirty_pv).abs() < 1e-6, "{discount}");
    }

    fn assert_option_guidance(message: &str) {
        assert!(message.contains("does not support embedded call, put, or return-floor rights"));
        assert!(message.contains("'tree'"));
        assert!(message.contains("'rates_credit'"));
    }

    #[test]
    fn public_and_registered_merton_paths_reject_embedded_rights() {
        let as_of = date!(2025 - 01 - 15);
        let market = test_market();
        let (straight, config) = test_bond_and_config();

        let direct = straight
            .price_merton_mc(&config, 0.03, as_of, None)
            .expect("straight Merton pricing remains supported");
        assert!((direct.dirty_price_pct - CASH_BOND_PRICE).abs() < CASH_BOND_TOLERANCE);
        let registered_straight = crate::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                &straight,
                ModelKey::MertonMc,
                &market,
                as_of,
                &[],
                PricingOptions::default(),
            )
            .expect("registered straight Merton pricing remains supported");
        assert!((registered_straight.value.amount() - CASH_BOND_PRICE).abs() < CASH_BOND_TOLERANCE);

        let mut callable = straight.clone();
        callable.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2027 - 01 - 15),
                end: date!(2027 - 01 - 15),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        let direct_error = callable
            .price_merton_mc(&config, 0.03, as_of, None)
            .expect_err("typed Merton pricing must reject callable bonds");
        assert_option_guidance(&direct_error.to_string());

        let money_error = crate::FIXED_INCOME
            .pricers()
            .price_with_metrics(
                &callable,
                ModelKey::MertonMc,
                &market,
                as_of,
                &[],
                PricingOptions::default(),
            )
            .expect_err("registered Merton pricing must reject callable bonds");
        assert!(matches!(money_error, PricingError::InvalidInput { .. }));
        assert_option_guidance(&money_error.to_string());

        let mut puttable = straight.clone();
        puttable.call_put = Some(CallPutSchedule {
            calls: Vec::new(),
            puts: vec![CallPut {
                start: date!(2027 - 01 - 15),
                end: date!(2027 - 01 - 15),
                price_pct_of_par: 110.0,
                make_whole: None,
            }],
        });
        let put_error = puttable
            .price_merton_mc(&config, 0.03, as_of, None)
            .expect_err("typed Merton pricing must reject puttable bonds");
        assert_option_guidance(&put_error.to_string());

        let mut floored = straight;
        floored.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2027 - 01 - 15),
                end: date!(2027 - 01 - 15),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        floored.return_floor = Some(ReturnFloorSpec::moic(
            1.10,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ));
        let floor_error = floored
            .price_merton_mc(&config, 0.03, as_of, None)
            .expect_err("typed Merton pricing must reject return floors");
        assert_option_guidance(&floor_error.to_string());

        let raw_error = crate::FIXED_INCOME
            .pricers()
            .price_raw(&floored, ModelKey::MertonMc, &market, as_of)
            .expect_err("registered raw Merton pricing must reject return floors");
        assert!(matches!(raw_error, PricingError::InvalidInput { .. }));
        assert_option_guidance(&raw_error.to_string());
    }

    #[test]
    fn registered_merton_capture_streams_its_own_pricing_population() {
        use finstack_quant_models::capture::{
            CaptureRequest, PathRequest, with_capture, with_path_chunks,
        };
        use std::{cell::Cell, rc::Rc};
        let (mut bond, config) = test_bond_and_config();
        // Check exactly 32 single-leg trajectories on both capture routes.
        bond.instrument_pricing_overrides = bond
            .instrument_pricing_overrides
            .with_mc_paths(32)
            .with_mc_antithetic(false);
        let as_of = date!(2025 - 01 - 15);
        let market = test_market();
        let request = CaptureRequest {
            paths: Some(PathRequest::all()),
            tree: None,
        };
        let observed = Rc::new(Cell::new(0));
        let count = Rc::clone(&observed);
        let mut value = with_path_chunks(
            move |data| {
                count.set(count.get() + data.paths.len());
                Ok(())
            },
            || {
                bond.price_with_metrics(
                    &market,
                    as_of,
                    &[],
                    PricingOptions::default()
                        .with_model(ModelKey::MertonMc)
                        .with_capture(request.clone()),
                )
            },
        )
        .expect("registered price");
        assert_eq!(observed.get(), 32);
        assert_eq!(value.capture.as_ref().unwrap().streamed_paths, 32);
        assert!(serde_json::to_value(&value).is_ok());
        value.capture.as_mut().unwrap().streamed_paths = 1;
        assert!(serde_json::to_value(&value).is_err());

        let (direct, outer) = with_path_chunks(
            |_| panic!("direct price must not deliver to its caller"),
            || {
                with_capture(Some(&request), || {
                    bond.price_merton_mc(&config, 0.03, as_of, request.paths.as_ref())
                })
            },
        )
        .expect("nested direct price");
        assert_eq!(direct.capture.unwrap().paths.unwrap().paths.len(), 32);
        assert_eq!(outer.unwrap().streamed_paths, 0);
    }

    #[test]
    fn capture_preserves_merton_legs_and_ordered_economics() {
        use finstack_quant_models::capture::PathRequest;
        let (mut bond, config) = test_bond_and_config();
        // The same estimator count with paired legs must capture 64 paths.
        bond.instrument_pricing_overrides = bond
            .instrument_pricing_overrides
            .with_mc_paths(32)
            .with_mc_antithetic(true);
        let as_of = date!(2025 - 01 - 15);
        let price = |capture| {
            bond.price_merton_mc(&config, 0.03, as_of, capture)
                .expect("price")
        };
        let plain = price(None);
        let result = price(Some(&PathRequest::all().with_payoffs()));
        assert_eq!(
            plain.dirty_price_pct.to_bits(),
            result.dirty_price_pct.to_bits()
        );
        assert_eq!(
            plain.standard_error.to_bits(),
            result.standard_error.to_bits()
        );
        assert_eq!(plain.path_statistics, result.path_statistics);
        let paths = result.capture.unwrap().paths.unwrap();
        paths
            .validate()
            .expect("consistent price and cashflow capture");
        assert!(paths.is_complete());
        assert_eq!(paths.as_of, Some(as_of));
        assert_eq!(paths.paths.len(), 64);
        for path in &paths.paths {
            assert_eq!(path.partner, Some(path.path_id ^ 1));
            assert_eq!(path.times.first(), Some(&0.0));
            assert_eq!(path.dates.first(), Some(&Some(as_of)));
            assert_eq!(path.dates.len(), path.times.len());
            assert_eq!(path.states.len(), 3 * path.times.len());
            assert_eq!(path.payoffs.last(), Some(&Some(path.pv)));
            let factors = path
                .bank_discounts
                .as_ref()
                .expect("dated discount factors");
            assert!(!factors.is_empty());
            for &(day, df) in factors {
                let t = finstack_quant_core::dates::DayCount::Act365F
                    .year_fraction(as_of, day, Default::default())
                    .expect("valid day count");
                assert!(
                    (df - (-0.03 * t).exp()).abs() < 1e-12,
                    "bank discount on {day} = {df} vs exp(-0.03 * {t})"
                );
            }
            let mut summed_pv = 0.0;
            for flow in &path.cashflows {
                let date = flow.payment_date.expect("payment date");
                assert_eq!(Some(date), path.dates[flow.step]);
                let expected_df = (-0.03 * flow.time).exp();
                assert!(
                    (flow.discount_factor.expect("df") - expected_df).abs() < 1e-12,
                    "flow df {:?} vs {expected_df}",
                    flow.discount_factor
                );
                let (_, df) = factors
                    .iter()
                    .find(|(day, _)| *day == date)
                    .expect("payment factor");
                assert_eq!(flow.discount_factor, Some(*df));
                summed_pv += flow.amount.amount() * expected_df;
            }
            assert!(
                (summed_pv - path.pv).abs() < 1e-9,
                "sum(flow * df) = {summed_pv} vs path.pv = {}",
                path.pv
            );
        }
    }
}
