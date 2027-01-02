//! Shared runtime types and solver contracts for market calibration.
//!
use crate::CalibrationReport;
use crate::api::schema::{
    CalibrationStep, CapFloorHullWhiteStepParams, HullWhiteVolatilityMode, StepParams,
};
use crate::config::CalibrationConfig;
use crate::hull_white::{
    CapFloorCalibrationConfig, CapFloorQuote, CapFloorSchedule, CapletSchedule,
    PiecewiseSigmaCalibrationConfig, SwapFrequency, SwaptionFloatingPeriod, SwaptionQuote,
    SwaptionSchedule, bootstrap_hull_white_sigma_schedule_to_cap_floors_with_fn,
    calibrate_hull_white_to_cap_floors_with_fn, calibrate_hull_white_to_swaptions_with_fn,
};
use crate::quotes::MarketQuote;
use crate::quotes::VolQuote;
use crate::targets::base_correlation::BaseCorrelationTarget;
use crate::targets::discount::DiscountCurveTarget;
use crate::targets::forward::ForwardCurveTarget;
use crate::targets::hazard::HazardCurveTarget;
use crate::targets::inflation::InflationCurveTarget;
use crate::targets::parametric::ParametricCurveTarget;
use crate::targets::student_t::StudentTTarget;
use crate::targets::svi;
use crate::targets::swaption;
use crate::targets::vol;
use crate::targets::xccy_basis::XccyBasisTarget;
use crate::validation::CurveValidator;
use crate::validation::attach_validation_result;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, DayCountContext};
use finstack_quant_core::market_data::context::{
    CapFloorHullWhiteModel, CapFloorHullWhiteVolatility, CurveStorage, MarketContext,
};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{VolCube, VolQuoteType, VolSurface};
use finstack_quant_core::market_data::term_structures::{CreditIndexData, HazardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::rates::clock::model_time_on_curve;
use finstack_quant_models::rates::hull_white::{HullWhiteCalibrationParams, hw1f_scalar_keys};
use std::sync::Arc;

/// Normalized output payload for a step.
pub(crate) enum StepOutput {
    Curve(CurveStorage),
    Surface(Arc<VolSurface>),
    VolCube(Arc<VolCube>),
    Scalars(Vec<(String, MarketScalar)>),
    CapFloorHw1f(CapFloorHullWhiteModel),
    StudentTFit(finstack_quant_core::market_data::context::StudentTFit),
}

/// Aggregated outcome of a single calibration step.
pub(crate) struct StepOutcome {
    pub output: StepOutput,
    pub credit_index_update: Option<(String, CreditIndexData)>,
    pub report: CalibrationReport,
}

/// Gate a solved curve with its curve validator and wrap it as a step outcome.
fn validated_curve_outcome<C>(
    curve: C,
    report: CalibrationReport,
    global_config: &CalibrationConfig,
) -> StepOutcome
where
    C: CurveValidator + Into<CurveStorage>,
{
    let report = attach_validation_result(
        report,
        curve.validate(&global_config.validation),
        global_config,
    );
    StepOutcome {
        output: StepOutput::Curve(curve.into()),
        credit_index_update: None,
        report,
    }
}

/// Hull-White quote structs carry a normal/Black flag but no displacement.
/// Reject shifted coordinates before a quote can be reinterpreted as Black.
fn hw_quote_is_normal(quote_type: VolQuoteType) -> Result<bool> {
    match quote_type {
        VolQuoteType::Normal => Ok(true),
        VolQuoteType::BlackLognormal => Ok(false),
        VolQuoteType::ShiftedBlackLognormal => Err(finstack_quant_core::Error::Validation(
            "Hull-White calibration does not accept shifted Black quotes: its quote contract has no displacement; supply normal or unshifted Black quotes".to_string(),
        )),
    }
}

fn prepare_hw_swaption_input(
    vol_quote: &VolQuote,
    disc_curve: &dyn Discounting,
    expected_currency: Currency,
    base_date: finstack_quant_core::dates::Date,
) -> Result<(SwaptionQuote, SwaptionSchedule)> {
    let VolQuote::SwaptionVol {
        expiry,
        maturity,
        strike,
        vol,
        quote_type,
        ..
    } = vol_quote
    else {
        return Err(finstack_quant_core::Error::Validation(
            "Hull-White calibration expected a swaption volatility quote".to_string(),
        ));
    };
    vol_quote.validate()?;
    let is_normal_vol = hw_quote_is_normal(*quote_type)?;
    let conventions = swaption::resolve_quote_leg_conventions(vol_quote)?;
    if conventions.currency != expected_currency {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Hull-White step currency {expected_currency} conflicts with swaption convention currency {}",
            conventions.currency
        )));
    }

    let (swap_start, swap_end) = swaption::resolve_underlying_dates(vol_quote, &conventions)?;
    let periods = swaption::build_fixed_leg_periods(swap_start, swap_end, &conventions)?;
    let floating_periods = swaption::build_float_leg_periods(swap_start, swap_end, &conventions)?;
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    let floating_is_compounded = match conventions.float_compounding {
        FloatingLegCompounding::Simple => false,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
        | FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 0 }
        | FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 0 } => true,
        _ => {
            return Err(finstack_quant_core::Error::Validation(
                "Hull-White swaption calibration requires simple coupons or unshifted compounded overnight coupons".into(),
            ));
        }
    };
    if periods.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "swaption quote {expiry} to {maturity} produced an empty fixed-leg schedule"
        )));
    }

    // The schedule ends on the adjusted accrual boundary. The quote's raw
    // maturity can fall on a holiday, and the final payment can have a lag.
    let accrual_end = floating_periods
        .last()
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "swaption quote {expiry} to {maturity} produced an empty floating-leg schedule"
            ))
        })?
        .get_accrual_end();
    let model_curve =
        finstack_quant_models::rates::clock::ModelDiscountCurve::new(disc_curve, base_date)?;
    let time_from_base = |date| finstack_quant_models::rates::clock::model_time(base_date, date);
    let expiry_time = time_from_base(*expiry);
    let swap_start_time = time_from_base(swap_start);
    let maturity_time = time_from_base(accrual_end);
    let tenor = finstack_quant_models::rates::clock::model_time(swap_start, accrual_end);
    if expiry_time <= 0.0 || tenor <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "swaption quote must expire after the calibration date and have positive tenor; expiry={expiry}, maturity={maturity}"
        )));
    }

    let payment_times: Vec<f64> = periods
        .iter()
        .map(|period| time_from_base(period.get_payment_date()))
        .collect();
    let accruals: Vec<f64> = periods
        .iter()
        .map(|period| period.get_accrual_year_fraction())
        .collect();
    let floating_periods: Vec<SwaptionFloatingPeriod> = floating_periods
        .iter()
        .map(|period| SwaptionFloatingPeriod {
            fixing_time: time_from_base(if floating_is_compounded {
                period.get_accrual_start()
            } else {
                period
                    .get_reset_date()
                    .unwrap_or(period.get_accrual_start())
            }),
            start_time: time_from_base(period.get_accrual_start()),
            end_time: time_from_base(period.get_accrual_end()),
            payment_time: time_from_base(period.get_payment_date()),
            accrual: period.get_accrual_year_fraction(),
        })
        .collect();

    let schedule = SwaptionSchedule {
        swap_start_time,
        payment_times,
        accruals,
        maturity_time,
        floating_periods,
        floating_is_compounded,
    };
    let df = |time: f64| model_curve.get_df(time).unwrap_or(f64::NAN);
    let (_annuity, forward) =
        crate::hull_white::contractual_swap_annuity_and_forward(&df, &schedule);
    // SwaptionQuote is an ATM-only contract. Never reinterpret an explicit
    // off-ATM strike as the forward rate. Tolerance is 0.0001 basis points.
    if !forward.is_finite() || (*strike - forward).abs() > 1e-8 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Hull-White calibration requires ATM swaption quotes: strike {strike:.12} differs from contractual forward {forward:.12} (tolerance 1e-8 in decimal rate units)"
        )));
    }

    Ok((
        SwaptionQuote {
            expiry: expiry_time,
            tenor,
            volatility: *vol,
            is_normal_vol,
        },
        schedule,
    ))
}

fn prepare_hw_cap_schedule(
    params: &CapFloorHullWhiteStepParams,
    maturity: finstack_quant_core::dates::Date,
) -> Result<(CapFloorSchedule, finstack_quant_core::dates::Date)> {
    use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};
    use finstack_quant_core::dates::StubKind;
    use finstack_quant_models::rates::clock::model_time;
    use finstack_quant_valuations_core::market::conventions::{ConventionRegistry, RateIndexKind};
    let convention = ConventionRegistry::try_global()?.require_rate_index(&params.index_id)?;
    if convention.currency != params.currency {
        return Err(finstack_quant_core::Error::Validation(format!(
            "cap/floor HW currency {} conflicts with index '{}' currency {}",
            params.currency, params.index_id, convention.currency
        )));
    }
    if convention.kind != RateIndexKind::Term {
        return Err(finstack_quant_core::Error::Validation(
            "cap/floor HW calibration requires a term index; compounded overnight quote calibration is not supported".into(),
        ));
    }
    let start = crate::build::spot_date::resolve_spot_date(
        params.base_date,
        &convention.market_calendar_id,
        convention.market_settlement_days,
        convention.market_business_day_convention,
    )?;
    let periods = build_periods(BuildPeriodsParams {
        start,
        end: maturity,
        frequency: convention.default_payment_frequency,
        stub: StubKind::ShortBack,
        business_day_convention: convention.market_business_day_convention,
        calendar_id: Some(&convention.market_calendar_id),
        grid: finstack_quant_core::dates::GridMode::Natural,
        day_count: convention.day_count,
        payment_lag_days: convention.default_payment_lag_days,
        end_is_termination_date: Some(true),
        fixing_calendar_id: None,
        reset_lag_days: None,
        adjust_accrual_dates: false,
    })?;
    let calendar =
        finstack_quant_core::dates::calendar_by_id_strict(&convention.market_calendar_id)?;
    let to_time = |date| model_time(params.base_date, date);
    let mut final_fixing = None;
    let periods = periods
        .iter()
        .map(|period| {
            let fixing = finstack_quant_cashflows::builder::term_reset_date(
                params.index_id.as_str(),
                period.get_accrual_start(),
                convention.default_reset_lag_days,
                Some(convention.market_business_day_convention),
                Some(&convention.market_calendar_id),
            )?;
            let (index_start, index_end, index_accrual) =
                finstack_quant_cashflows::builder::term_index_interval(
                    params.index_id.as_str(),
                    None,
                    None,
                    fixing,
                    (
                        period.get_accrual_start(),
                        period.get_accrual_end(),
                        period.get_accrual_year_fraction(),
                    ),
                    calendar,
                )?;
            final_fixing = Some(fixing);
            Ok(CapletSchedule {
                fixing_time: to_time(fixing),
                start_time: to_time(period.get_accrual_start()),
                end_time: to_time(period.get_accrual_end()),
                payment_time: to_time(period.get_payment_date()),
                index_start_time: to_time(index_start),
                index_end_time: to_time(index_end),
                index_accrual,
                accrual: period.get_accrual_year_fraction(),
            })
        })
        .collect::<Result<_>>()?;
    let horizon = final_fixing.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "cap/floor calibration requires a nonempty schedule".into(),
        )
    })?;
    Ok((CapFloorSchedule { periods }, horizon))
}

/// Apply a normalized step output into the mutable market context.
pub(crate) fn apply_output(
    context: &mut MarketContext,
    output: StepOutput,
    credit_index_update: Option<(String, CreditIndexData)>,
) -> Result<()> {
    match output {
        StepOutput::Curve(curve) => {
            if let Some((id, data)) = credit_index_update {
                // Publish the new fit and its binding atomically. A refit may
                // change the quote set or replace a prior numeric selection.
                let old = context.get_credit_index(&id)?;
                let mut remaining = old.correlation_bindings().to_vec();
                remaining.retain(|binding| &binding.curve_id != curve.id());
                let detached = old.to_builder().correlation_bindings(remaining).build()?;
                let mut next = context.clone();
                next.insert_credit_index_mut(&id, detached)?;
                next.insert_mut(curve)?;
                next.insert_credit_index_mut(id, data)?;
                *context = next;
            } else {
                context.insert_mut(curve)?;
            }
        }
        StepOutput::Surface(surface) => {
            context.insert_surface_mut(surface);
        }
        StepOutput::VolCube(cube) => {
            context.insert_vol_cube_mut(cube);
        }
        StepOutput::Scalars(values) => {
            for (key, value) in values {
                context.insert_price_mut(&key, value);
            }
        }
        StepOutput::StudentTFit(fit) => context.insert_student_t_fit_mut(fit)?,
        StepOutput::CapFloorHw1f(model) => context.insert_cap_floor_hw1f_mut(model)?,
    }

    Ok(())
}

/// Execute calibration logic for the provided [`StepParams`].
fn execute_params(
    params: &StepParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
    global_config: &CalibrationConfig,
) -> Result<StepOutcome> {
    execute_with_par_center(params, quotes, context, global_config, None)
}

fn execute_with_par_center(
    params: &StepParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
    global_config: &CalibrationConfig,
    par_center: Option<&HazardCurve>,
) -> Result<StepOutcome> {
    for quote in quotes {
        quote.validate()?;
    }
    match params {
        StepParams::Discount(p) => {
            let (curve, report) = DiscountCurveTarget::solve(p, quotes, context, global_config)?;
            Ok(validated_curve_outcome(curve, report, global_config))
        }
        StepParams::Forward(p) => {
            let (curve, report) = ForwardCurveTarget::solve(p, quotes, context, global_config)?;
            Ok(validated_curve_outcome(curve, report, global_config))
        }
        StepParams::Hazard(p) => {
            let (curve, report) =
                HazardCurveTarget::solve(p, quotes, context, global_config, par_center)?;
            Ok(validated_curve_outcome(curve, report, global_config))
        }
        StepParams::Inflation(p) => {
            let (curve, report) = InflationCurveTarget::solve(p, quotes, context, global_config)?;
            Ok(validated_curve_outcome(curve, report, global_config))
        }
        StepParams::BaseCorrelation(p) => {
            let (curve, index_update, report) =
                BaseCorrelationTarget::solve(p, quotes, context, global_config)?;
            Ok(StepOutcome {
                credit_index_update: Some((p.index_id.clone(), index_update)),
                ..validated_curve_outcome(curve, report, global_config)
            })
        }
        StepParams::VolSurface(p) => {
            let (surface, report) = vol::solve(p, quotes, context, global_config)?;
            Ok(StepOutcome {
                output: StepOutput::Surface(surface.into()),
                credit_index_update: None,
                report,
            })
        }
        StepParams::SwaptionVol(p) => {
            let (cube, report) = swaption::solve(p, quotes, context, global_config)?;
            Ok(StepOutcome {
                output: StepOutput::VolCube(cube.into()),
                credit_index_update: None,
                report,
            })
        }
        StepParams::StudentT(p) => {
            let (fit, report) = StudentTTarget::solve(p, quotes, context, global_config)?;
            Ok(StepOutcome {
                output: StepOutput::StudentTFit(fit),
                credit_index_update: None,
                report,
            })
        }
        StepParams::HullWhite(p) => {
            let disc_curve = context.get_discounting(&p.curve_id)?;
            let model_curve = finstack_quant_models::rates::clock::ModelDiscountCurve::new(
                disc_curve.as_ref(),
                p.base_date,
            )?;
            let df = |t| model_curve.get_df(t).unwrap_or(f64::NAN);

            let mut hw_quotes = Vec::new();
            let mut hw_schedules = Vec::new();
            for quote in quotes {
                let MarketQuote::Vol(vol_quote @ VolQuote::SwaptionVol { .. }) = quote else {
                    continue;
                };
                let (prepared_quote, schedule) = prepare_hw_swaption_input(
                    vol_quote,
                    disc_curve.as_ref(),
                    p.currency,
                    p.base_date,
                )?;
                hw_quotes.push(prepared_quote);
                hw_schedules.push(schedule);
            }

            let initial_guess = match (p.initial_kappa, p.initial_sigma) {
                (Some(kappa), Some(sigma)) => Some(HullWhiteCalibrationParams::new(kappa, sigma)?),
                (None, None) => None,
                _ => {
                    return Err(finstack_quant_core::Error::Validation(
                        "Hull-White calibration requires both `initial_kappa` and `initial_sigma` when overriding defaults"
                            .to_string(),
                    ))
                }
            };
            let (hw_params, report) = calibrate_hull_white_to_swaptions_with_fn(
                &df,
                &hw_quotes,
                SwapFrequency::Annual,
                Some(&hw_schedules),
                initial_guess,
                p.fit_tolerance,
            )?;

            let (kappa_key, sigma_key) = hw1f_scalar_keys(p.curve_id.as_str());
            Ok(StepOutcome {
                output: StepOutput::Scalars(vec![
                    (kappa_key, MarketScalar::unitless(hw_params.kappa)?),
                    (sigma_key, MarketScalar::unitless(hw_params.sigma)?),
                ]),
                credit_index_update: None,
                report,
            })
        }
        StepParams::CapFloorHullWhite(p) => {
            context.validate_term_projection(&p.forward_curve_id)?;
            let disc_curve = context.get_discounting(&p.discount_curve_id)?;
            let model_curve = finstack_quant_models::rates::clock::ModelDiscountCurve::new(
                disc_curve.as_ref(),
                p.base_date,
            )?;
            let discount_df = |t| model_curve.get_df(t).unwrap_or(f64::NAN);
            let forward_curve = if p.forward_curve_id == p.discount_curve_id {
                None
            } else {
                let curve = context.get_forward(&p.forward_curve_id)?;
                finstack_quant_cashflows::builder::validate_projection_tenor(
                    p.index_id.as_str(),
                    None,
                    &curve,
                )?;
                Some(curve)
            };
            let forward_base_df = match &forward_curve {
                Some(curve) => curve.df(model_time_on_curve(
                    p.base_date,
                    0.0,
                    curve.base_date(),
                    curve.day_count(),
                )?)?,
                None => 1.0,
            };
            let forward_df = |t: f64| -> f64 {
                let Some(curve) = forward_curve.as_ref() else {
                    return discount_df(t);
                };
                model_time_on_curve(p.base_date, t, curve.base_date(), curve.day_count())
                    .and_then(|time| curve.df(time))
                    .map(|df| df / forward_base_df)
                    .unwrap_or(f64::NAN)
            };
            let day_count = DayCount::Act365F;

            let mut cap_floor_quotes = Vec::new();
            let mut cap_floor_schedules = Vec::new();
            let mut fixing_dates = vec![p.base_date];
            for quote in quotes {
                let MarketQuote::Vol(VolQuote::CapFloorVol {
                    expiry,
                    strike,
                    vol,
                    quote_type,
                    is_cap,
                    include_first_coupon,
                    ..
                }) = quote
                else {
                    continue;
                };
                let is_normal_vol = hw_quote_is_normal(*quote_type)?;
                let maturity =
                    day_count.year_fraction(p.base_date, *expiry, DayCountContext::default())?;
                if maturity <= 0.0 {
                    continue;
                }
                cap_floor_quotes.push(CapFloorQuote {
                    maturity,
                    strike: *strike,
                    volatility: *vol,
                    is_cap: *is_cap,
                    include_first_coupon: *include_first_coupon,
                    is_normal_vol,
                });
                let (schedule, final_fixing) = prepare_hw_cap_schedule(p, *expiry)?;
                cap_floor_schedules.push(schedule);
                fixing_dates.push(final_fixing);
            }

            let initial_guess = match (p.initial_kappa, p.initial_sigma) {
                (Some(kappa), Some(sigma)) => Some(HullWhiteCalibrationParams::new(kappa, sigma)?),
                (None, None) => None,
                _ => {
                    return Err(finstack_quant_core::Error::Validation(
                        "Cap/floor Hull-White calibration requires both `initial_kappa` and `initial_sigma` when overriding defaults"
                            .to_string(),
                    ))
                }
            };
            let (kappa, volatility, report) = match p.volatility_mode {
                HullWhiteVolatilityMode::Scalar => {
                    let (hw_params, report) = calibrate_hull_white_to_cap_floors_with_fn(
                        &discount_df,
                        &forward_df,
                        &cap_floor_quotes,
                        Some(&cap_floor_schedules),
                        CapFloorCalibrationConfig {
                            fit_tolerance: p.fit_tolerance,
                            frequency: SwapFrequency::Annual,
                            fixed_kappa: p.fixed_kappa,
                            initial_guess,
                        },
                    )?;
                    (
                        hw_params.kappa,
                        CapFloorHullWhiteVolatility::Scalar(hw_params.sigma),
                        report,
                    )
                }
                HullWhiteVolatilityMode::Piecewise => {
                    let fixed_kappa = p.fixed_kappa.ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "piecewise cap/floor HW1F calibration requires fixed_kappa".into(),
                        )
                    })?;
                    let (model, report) =
                        bootstrap_hull_white_sigma_schedule_to_cap_floors_with_fn(
                            &discount_df,
                            &forward_df,
                            &cap_floor_quotes,
                            Some(&cap_floor_schedules),
                            PiecewiseSigmaCalibrationConfig {
                                fit_tolerance: p.fit_tolerance,
                                fixed_kappa,
                                sigma_min: 1.0e-5,
                                sigma_max: 2.0,
                                frequency: SwapFrequency::Annual,
                            },
                        )?;
                    // Each segment starts at the preceding quote's final live
                    // fixing. Keep the actual contractual dates for later rolls.
                    fixing_dates.sort_unstable();
                    fixing_dates.pop();
                    if fixing_dates.len() != model.get_times().len()
                        || fixing_dates
                            .iter()
                            .zip(model.get_times())
                            .any(|(&date, &time)| {
                                finstack_quant_models::rates::clock::model_time(p.base_date, date)
                                    .to_bits()
                                    != time.to_bits()
                            })
                    {
                        return Err(finstack_quant_core::Error::Validation(
                            "fitted Hull-White knots disagree with contractual fixing dates".into(),
                        ));
                    }
                    (
                        model.kappa(),
                        CapFloorHullWhiteVolatility::Dated {
                            dates: fixing_dates,
                            values: model.get_values().to_vec(),
                        },
                        report,
                    )
                }
            };
            Ok(StepOutcome {
                output: StepOutput::CapFloorHw1f(CapFloorHullWhiteModel {
                    key: p.model_key(),
                    base_date: p.base_date,
                    kappa,
                    volatility,
                }),
                credit_index_update: None,
                report,
            })
        }
        StepParams::SviSurface(p) => {
            let (surface, report) = svi::solve(p, quotes, context, global_config)?;
            Ok(StepOutcome {
                output: StepOutput::Surface(surface.into()),
                credit_index_update: None,
                report,
            })
        }
        StepParams::XccyBasis(p) => {
            let (curve, report) = XccyBasisTarget::solve(p, quotes, context, global_config)?;
            Ok(validated_curve_outcome(curve, report, global_config))
        }
        StepParams::Parametric(p) => {
            let (curve, report) = ParametricCurveTarget::solve(p, quotes, context, global_config)?;
            let output = StepOutput::Curve(curve.into());
            Ok(StepOutcome {
                output,
                credit_index_update: None,
                report,
            })
        }
    }
}

/// Execute a calibration step and normalize its output/result.
pub(crate) fn execute(
    step: &CalibrationStep,
    quotes: &[MarketQuote],
    context: &MarketContext,
    global_config: &CalibrationConfig,
) -> Result<StepOutcome> {
    let _span = tracing::info_span!("calibration_step", step_id = %step.id).entered();
    let outcome = execute_params(&step.params, quotes, context, global_config)?;
    tracing::info!(
        success = %outcome.report.success,
        max_residual = %outcome.report.max_residual,
        iterations = %outcome.report.iterations,
        "calibration step completed"
    );
    Ok(outcome)
}

/// Execute [`StepParams`] directly and apply the output to a cloned context.
pub(crate) fn execute_params_and_apply(
    params: &StepParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
    global_config: &CalibrationConfig,
) -> Result<(MarketContext, CalibrationReport)> {
    execute_replay(params, quotes, context, global_config, None)
}

pub(crate) fn execute_replay(
    params: &StepParams,
    quotes: &[MarketQuote],
    context: &MarketContext,
    global_config: &CalibrationConfig,
    par_center: Option<&HazardCurve>,
) -> Result<(MarketContext, CalibrationReport)> {
    let outcome = execute_with_par_center(params, quotes, context, global_config, par_center)?;
    let StepOutcome {
        output,
        credit_index_update,
        report,
    } = outcome;

    let mut new_context = context.clone();
    apply_output(&mut new_context, output, credit_index_update)?;
    Ok((new_context, report))
}

#[cfg(test)]
#[path = "tests/step_runtime.rs"]
mod tests;
