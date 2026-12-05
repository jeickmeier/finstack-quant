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
use finstack_quant_core::explain::TraceEntry;
use finstack_quant_core::market_data::context::{
    CapFloorHullWhiteModel, CapFloorHullWhiteVolatility, CurveStorage, MarketContext,
};
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{VolCube, VolQuoteType, VolSurface};
use finstack_quant_core::market_data::term_structures::CreditIndexData;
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

    let model_curve =
        finstack_quant_models::rates::clock::ModelDiscountCurve::new(disc_curve, base_date)?;
    let time_from_base = |date| finstack_quant_models::rates::clock::model_time(base_date, date);
    let expiry_time = time_from_base(*expiry);
    let swap_start_time = time_from_base(swap_start);
    let maturity_time = time_from_base(swap_end);
    let tenor = finstack_quant_models::rates::clock::model_time(swap_start, swap_end);
    if expiry_time <= 0.0 || tenor <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "swaption quote must expire after the calibration date and have positive tenor; expiry={expiry}, maturity={maturity}"
        )));
    }

    let payment_times: Vec<f64> = periods
        .iter()
        .map(|period| time_from_base(period.payment_date))
        .collect();
    let accruals: Vec<f64> = periods
        .iter()
        .map(|period| period.accrual_year_fraction)
        .collect();
    let floating_periods: Vec<SwaptionFloatingPeriod> = floating_periods
        .iter()
        .map(|period| SwaptionFloatingPeriod {
            fixing_time: time_from_base(if floating_is_compounded {
                period.accrual_start
            } else {
                period.reset_date.unwrap_or(period.accrual_start)
            }),
            start_time: time_from_base(period.accrual_start),
            end_time: time_from_base(period.accrual_end),
            payment_time: time_from_base(period.payment_date),
            accrual: period.accrual_year_fraction,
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
) -> Result<CapFloorSchedule> {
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
        calendar_id: &convention.market_calendar_id,
        end_of_month: false,
        day_count: convention.day_count,
        payment_lag_days: convention.default_payment_lag_days,
        reset_lag_days: None,
        adjust_accrual_dates: false,
        roll_rule: finstack_quant_cashflows::builder::RollRule::None,
    })?;
    let calendar =
        finstack_quant_core::dates::calendar_by_id_strict(&convention.market_calendar_id)?;
    let to_time = |date| model_time(params.base_date, date);
    let periods = periods
        .iter()
        // Standard term cap quotes exclude the first spot-start coupon.
        .skip(1)
        .map(|period| {
            let fixing = finstack_quant_cashflows::builder::term_reset_date(
                params.index_id.as_str(),
                period.accrual_start,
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
                        period.accrual_start,
                        period.accrual_end,
                        period.accrual_year_fraction,
                    ),
                    calendar,
                )?;
            Ok(CapletSchedule {
                fixing_time: to_time(fixing),
                start_time: to_time(period.accrual_start),
                end_time: to_time(period.accrual_end),
                payment_time: to_time(period.payment_date),
                index_start_time: to_time(index_start),
                index_end_time: to_time(index_end),
                index_accrual,
                accrual: period.accrual_year_fraction,
            })
        })
        .collect::<Result<_>>()?;
    Ok(CapFloorSchedule { periods })
}

/// Apply a normalized step output into the mutable market context.
pub(crate) fn apply_output(
    context: &mut MarketContext,
    output: StepOutput,
    credit_index_update: Option<(String, CreditIndexData)>,
) -> Result<()> {
    match output {
        StepOutput::Curve(curve) => {
            context.insert_mut(curve)?;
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

    if let Some((id, data)) = credit_index_update {
        context.insert_credit_index_mut(id, data)?;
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
            let (curve, report) = HazardCurveTarget::solve(p, quotes, context, global_config)?;
            Ok(validated_curve_outcome(curve, report, global_config))
        }
        StepParams::Inflation(p) => {
            let (curve, report) = InflationCurveTarget::solve(p, quotes, context, global_config)?;
            Ok(validated_curve_outcome(curve, report, global_config))
        }
        StepParams::BaseCorrelation(p) => {
            let (curve, index_update, report) =
                BaseCorrelationTarget::solve(p, quotes, context, global_config)?;
            let report = attach_validation_result(
                report,
                curve.validate(&global_config.validation),
                global_config,
            );
            let output = StepOutput::Curve(curve.into());
            let credit_index_update = Some((p.index_id.clone(), index_update));
            Ok(StepOutcome {
                output,
                credit_index_update,
                report,
            })
        }
        StepParams::VolSurface(p) => {
            let (surface, report) = vol::solve(p, quotes, context, global_config)?;
            let mut new_report = report;
            if global_config.explain.enabled {
                new_report
                    .explanation
                    .get_or_insert_with(|| {
                        finstack_quant_core::explain::ExplanationTrace::new("vol_surface")
                    })
                    .push(
                        TraceEntry::ComputationStep {
                            name: "surface_built".to_string(),
                            description: "Vol surface constructed".to_string(),
                            metadata: None,
                        },
                        global_config.explain.max_entries,
                    );
            }
            Ok(StepOutcome {
                output: StepOutput::Surface(surface.into()),
                credit_index_update: None,
                report: new_report,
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
            for quote in quotes {
                let MarketQuote::Vol(VolQuote::CapFloorVol {
                    expiry,
                    strike,
                    vol,
                    quote_type,
                    is_cap,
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
                    is_normal_vol,
                });
                cap_floor_schedules.push(prepare_hw_cap_schedule(p, *expiry)?);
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
                    let kappa = model.kappa;
                    (
                        kappa,
                        CapFloorHullWhiteVolatility::Piecewise(model.into_volatility()),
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
            let report = attach_validation_result(
                report,
                curve.validate(&global_config.validation),
                global_config,
            );
            Ok(StepOutcome {
                output: StepOutput::Curve(curve.into()),
                credit_index_update: None,
                report,
            })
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
    let outcome = execute_params(params, quotes, context, global_config)?;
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
mod tests {
    use super::*;
    use crate::api::schema::{
        CapFloorHullWhiteStepParams, HullWhiteStepParams, StudentTParams, SviSurfaceParams,
    };
    use crate::hull_white::{
        contractual_swaption_price, scheduled_cap_floor_implied_normal_vol,
        scheduled_cap_floor_price,
    };
    use crate::quotes::CdsTrancheQuote;
    use crate::quotes::QuoteId;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
    use finstack_quant_core::market_data::term_structures::{
        BaseCorrelationCurve, CreditIndexData, DiscountCurve, HazardCurve,
    };
    use finstack_quant_core::market_data::traits::Discounting;
    use finstack_quant_core::types::{CurveId, UnderlyingId};
    use finstack_quant_models::correlation::CopulaSpec;
    use finstack_quant_models::rates::hull_white::HullWhiteParams;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::market::conventions::ids::{
        CdsConventionKey, CdsDocClause, SwaptionConventionId,
    };
    use finstack_quant_valuations_credit::cds_tranche::CdsTranchePricer;
    use std::sync::Arc;
    use time::Month;

    fn build_flat_discount_curve(
        rate: f64,
        base_date: finstack_quant_core::dates::Date,
        curve_id: &str,
    ) -> DiscountCurve {
        DiscountCurve::builder(curve_id)
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (1.0, (-rate).exp()),
                (5.0, (-rate * 5.0).exp()),
                (10.0, (-rate * 10.0).exp()),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("flat discount curve should build")
    }

    fn build_student_t_market(
        base_date: finstack_quant_core::dates::Date,
        correlation: f64,
    ) -> MarketContext {
        let discount = DiscountCurve::flat("USD-OIS", base_date, 0.03, DayCount::Act365F)
            .expect("flat discount curve");
        let hazard = HazardCurve::builder("CDX_HAZARD")
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.40)
            .knots([(1.0, 0.5), (5.0, 0.5)])
            .build()
            .expect("hazard curve");
        let base_corr = BaseCorrelationCurve::builder("CDX_CORR")
            .knots([(3.0, correlation), (7.0, correlation)])
            .build()
            .expect("base correlation curve");
        let credit_index = CreditIndexData::builder()
            .num_constituents(2)
            .recovery_rate(0.40)
            .index_credit_curve(Arc::new(hazard.clone()))
            .base_correlation_curve(Arc::new(base_corr.clone()))
            .build()
            .expect("credit index");

        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(hazard)
            .expect("insert market curve")
            .insert(base_corr)
            .expect("insert market curve")
            .insert_credit_index("CDX.NA.IG", credit_index)
            .expect("credit index dependencies")
    }

    /// Independent two-name, one-quarter quote at ν = 32 and ρ = 0.3.
    /// One default wipes the tranche. Integrating the univariate t density times the
    /// conditional t(33) CDF gives P(both) = 0.02922936488690154, hence P(any) =
    /// 0.2075892485473611. Discount protection on day 45 and the 500bp premium on
    /// day 92, with default-time accrual fraction 0.4895004959567775. Convert
    /// the resulting PV to the day-5 cash upfront using the flat 3% discount curve.
    const STUDENT_T_FIXTURE_UPFRONT_PCT: f64 = 0.195_565_616_769_322_66;

    fn build_student_t_quote(upfront_pct: f64) -> CdsTrancheQuote {
        let maturity = Date::from_calendar_date(2025, Month::June, 20).expect("valid maturity");
        CdsTrancheQuote {
            fit_tolerance: 1e-3,
            upfront_basis: crate::quotes::CdsUpfrontBasis::ActualCash,
            settlement_date: time::macros::date!(2025 - 03 - 25),
            credit_events: Vec::new(),
            id: QuoteId::new("TRANCHE-1"),
            index: "CDX.NA.IG".to_string(),
            series: 42,
            index_version: 1,
            attachment: 0.03,
            detachment: 0.07,
            maturity,
            upfront_pct,
            coupon_bp: 500.0,
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }
    }

    fn set_atm_strike(quote: &mut VolQuote, discount: &DiscountCurve) {
        let conventions = swaption::resolve_quote_leg_conventions(quote).expect("conventions");
        let (start, end) = swaption::resolve_underlying_dates(quote, &conventions).expect("dates");
        let periods =
            swaption::build_fixed_leg_periods(start, end, &conventions).expect("schedule");
        let floating_periods =
            swaption::build_float_leg_periods(start, end, &conventions).expect("floating schedule");
        let annuity: f64 = periods
            .iter()
            .map(|period| {
                period.accrual_year_fraction
                    * discount
                        .df_on_date(period.payment_date)
                        .expect("payment DF")
            })
            .sum();
        let floating_pv: f64 = floating_periods
            .iter()
            .map(|period| {
                (discount.df_on_date(period.accrual_start).expect("start DF")
                    / discount.df_on_date(period.accrual_end).expect("end DF")
                    - 1.0)
                    * discount
                        .df_on_date(period.payment_date)
                        .expect("payment DF")
            })
            .sum();
        if let VolQuote::SwaptionVol { strike, .. } = quote {
            *strike = floating_pv / annuity;
        }
    }

    fn cap_quote_vol(params: &StepParams, maturity: Date, strike: f64, sigma: f64) -> f64 {
        let StepParams::CapFloorHullWhite(params) = params else {
            unreachable!("cap quote helper requires cap calibration parameters");
        };
        let schedule =
            prepare_hw_cap_schedule(params, maturity).expect("contractual term schedule");
        let model = HullWhiteParams::constant(params.fixed_kappa.expect("fixed kappa"), sigma)
            .expect("fixture model");
        let df = |time: f64| (-0.03 * time).exp();
        let price = scheduled_cap_floor_price(&model, &df, &df, &schedule, strike, true)
            .expect("contractual cap price");
        scheduled_cap_floor_implied_normal_vol(price, &df, &df, &schedule, strike, true)
            .expect("contractual normal cap quote")
    }

    #[test]
    fn student_t_step_calibrates_and_returns_scalar_output() {
        let base_date = Date::from_calendar_date(2025, Month::March, 20).expect("valid date");
        let params = StepParams::StudentT(StudentTParams {
            base_date,
            notional: 1_000_000.0,
            date_regime: finstack_quant_valuations_credit::CdsDateRegime::Standard,
            fit_id: "TRANCHE-1_STUDENT_T_DF".into(),
            tranche_instrument_id: "TRANCHE-1".to_string(),
            discount_curve_id: "USD-OIS".into(),
            initial_df: 32.0,
            df_bounds: (16.0, 48.0),
            correlation: 0.3,
        });
        let quotes = vec![MarketQuote::CdsTranche(build_student_t_quote(
            STUDENT_T_FIXTURE_UPFRONT_PCT,
        ))];
        let context = build_student_t_market(base_date, 0.25);

        let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
            .expect("Student-t step should calibrate");

        let StepOutput::StudentTFit(fit) = outcome.output else {
            unreachable!("expected a complete Student-t fit");
        };
        assert_eq!(fit.id, "TRANCHE-1_STUDENT_T_DF");
        let calibrated_df = fit.degrees_of_freedom;
        assert!(
            (calibrated_df - 32.0).abs() < 0.01,
            "expected calibrated df near 32.0, got {calibrated_df}"
        );
    }

    #[test]
    fn student_t_fixture_upfront_matches_default_pricer() {
        let base_date = Date::from_calendar_date(2025, Month::March, 20).expect("valid date");
        let market = build_student_t_market(base_date, 0.3);
        let quote = build_student_t_quote(STUDENT_T_FIXTURE_UPFRONT_PCT);
        let mut curve_ids = finstack_quant_core::FxHashMap::default();
        curve_ids.insert("discount".to_string(), "USD-OIS".to_string());
        curve_ids.insert("credit".to_string(), "CDX.NA.IG".to_string());
        let build_context = crate::build::BuildCtx::new(base_date, 1.0 / (0.07 - 0.03), curve_ids);
        let instrument = crate::build::cds_tranche::build_cds_tranche_instrument(
            &quote,
            &build_context,
            &crate::build::cds_tranche::CdsTrancheBuildOverrides::for_regime(
                finstack_quant_valuations_credit::CdsDateRegime::Standard,
            ),
        )
        .expect("shared tranche builder");
        let tranche = instrument;
        let (settlement, _) = tranche.upfront.expect("settlement-dated upfront");
        assert_eq!(
            settlement,
            Date::from_calendar_date(2025, Month::March, 25).expect("cash settlement date")
        );
        let settlement_df = market
            .get_discount("USD-OIS")
            .expect("discount curve")
            .df_between_dates(base_date, settlement)
            .expect("cash settlement discount factor");
        let mut without_upfront = tranche.clone();
        without_upfront.upfront = None;
        let pricer =
            CdsTranchePricer::with_copula(CopulaSpec::student_t(32.0).expect("valid fixture df"))
                .expect("valid pricer");
        let live = pricer
            .price_tranche(&without_upfront, &market, base_date)
            .expect("premium/protection leg PV")
            .amount()
            / (tranche.notional.amount() * settlement_df);
        assert!(
            (live - STUDENT_T_FIXTURE_UPFRONT_PCT).abs() < 1e-10,
            "update STUDENT_T_FIXTURE_UPFRONT_PCT to {live:.12}"
        );
        let full_trade_residual = pricer
            .price_tranche(&tranche, &market, base_date)
            .expect("complete settled quote")
            .amount()
            / tranche.notional.amount();
        assert!(full_trade_residual.abs() < 1e-10);
    }

    #[test]
    fn hull_white_quote_inputs_reject_shifted_black_without_a_displacement() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("base date");
        let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("expiry");
        let maturity = Date::from_calendar_date(2031, Month::January, 1).expect("maturity");
        let discount = build_flat_discount_curve(0.03, base_date, "USD-OIS");
        let swaption = VolQuote::SwaptionVol {
            id: QuoteId::new("SHIFTED-SWAPTION"),
            expiry,
            maturity,
            strike: 0.03,
            vol: 0.2,
            quote_type: VolQuoteType::ShiftedBlackLognormal,
            convention: SwaptionConventionId::new("USD"),
        };
        let error = prepare_hw_swaption_input(&swaption, &discount, Currency::USD, base_date)
            .expect_err("shifted swaption must be rejected before premium conversion");
        assert!(error.to_string().contains("no displacement"));

        let params = StepParams::CapFloorHullWhite(CapFloorHullWhiteStepParams {
            fit_tolerance: 1e-6,
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            base_date,
            fixed_kappa: Some(0.0342),
            initial_kappa: None,
            initial_sigma: None,
            index_id: "USD-SOFR-3M".into(),
            volatility_mode: HullWhiteVolatilityMode::Scalar,
        });
        let quotes = vec![MarketQuote::Vol(VolQuote::CapFloorVol {
            id: QuoteId::new("SHIFTED-CAP"),
            expiry: maturity,
            strike: 0.03,
            vol: 0.2,
            quote_type: VolQuoteType::ShiftedBlackLognormal,
            is_cap: true,
        })];
        let context = MarketContext::new()
            .insert(discount)
            .expect("insert market curve");
        let error = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
            .err()
            .expect("shifted cap must be rejected before premium conversion");
        assert!(error.to_string().contains("no displacement"));
    }

    #[test]
    fn hull_white_step_builds_convention_driven_timing_roles() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("base date");
        let expiry = Date::from_calendar_date(2026, Month::January, 1).expect("expiry");
        let swap_start = Date::from_calendar_date(2026, Month::January, 5).expect("swap start");
        let maturity = Date::from_calendar_date(2027, Month::January, 5).expect("maturity");
        let payment = Date::from_calendar_date(2027, Month::January, 7).expect("payment");
        let discount = build_flat_discount_curve(0.03, base_date, "USD-OIS");
        let mut quote = VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-T2-LAG2"),
            expiry,
            maturity,
            strike: 0.03,
            vol: 0.01,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        };

        for strike in [0.01, 0.10] {
            if let VolQuote::SwaptionVol { strike: value, .. } = &mut quote {
                *value = strike;
            }
            let error =
                prepare_hw_swaption_input(&quote, &discount, Currency::USD, discount.base_date())
                    .expect_err("off-ATM quote");
            assert!(error.to_string().contains("requires ATM"));
        }
        set_atm_strike(&mut quote, &discount);
        let (prepared_quote, schedule) =
            prepare_hw_swaption_input(&quote, &discount, Currency::USD, discount.base_date())
                .expect("convention-driven HW input");
        let expected_expiry = DayCount::Act365F
            .year_fraction(base_date, expiry, DayCountContext::default())
            .expect("expiry time");
        let expected_start = DayCount::Act365F
            .year_fraction(base_date, swap_start, DayCountContext::default())
            .expect("start time");
        let expected_maturity = DayCount::Act365F
            .year_fraction(base_date, maturity, DayCountContext::default())
            .expect("maturity time");
        let expected_payment = DayCount::Act365F
            .year_fraction(base_date, payment, DayCountContext::default())
            .expect("payment time");

        assert!((prepared_quote.expiry - expected_expiry).abs() < 1.0e-15);
        assert!((schedule.swap_start_time - expected_start).abs() < 1.0e-15);
        assert!((schedule.maturity_time - expected_maturity).abs() < 1.0e-15);
        assert_eq!(schedule.payment_times.len(), 1);
        assert!((schedule.payment_times[0] - expected_payment).abs() < 1.0e-15);
        assert!(schedule.swap_start_time > prepared_quote.expiry);
        assert!(schedule.payment_times[0] > schedule.maturity_time);
        assert!((prepared_quote.tenor - (expected_maturity - expected_start)).abs() < 1.0e-15);
        for day_count in [DayCount::Act365F, DayCount::Act360] {
            for days_before in [0, 365] {
                let scale = if day_count == DayCount::Act360 {
                    365.0 / 360.0
                } else {
                    1.0
                };
                let equivalent = DiscountCurve::builder("USD-OIS")
                    .base_date(base_date - time::Duration::days(days_before))
                    .day_count(day_count)
                    .knots([(0.0, 1.0), (10.0 * scale, (-0.3_f64).exp())])
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("equivalent curve");
                let (other_quote, other_schedule) =
                    prepare_hw_swaption_input(&quote, &equivalent, Currency::USD, base_date)
                        .expect("same dated quote on another curve clock");
                assert_eq!(other_quote.expiry, prepared_quote.expiry);
                assert_eq!(other_quote.tenor, prepared_quote.tenor);
                assert_eq!(other_schedule.payment_times, schedule.payment_times);
                assert_eq!(other_schedule.accruals, schedule.accruals);
                assert_eq!(other_schedule.swap_start_time, schedule.swap_start_time);
                assert_eq!(other_schedule.maturity_time, schedule.maturity_time);
            }
        }
    }

    #[test]
    fn hull_white_step_persists_both_kappa_and_sigma_scalars() {
        // Generate internally-consistent HW1F quotes from (κ*, σ*) = (0.05, 0.01)
        // on a 3-swaption grid so the calibrator's κ-bounds
        // check sees a realistic target, not a degenerate fit. The test's
        // purpose is about output-key persistence (it checks that both
        // `*_KAPPA` and `*_SIGMA` scalars are emitted), so the specific
        // calibrated values don't matter as long as calibration succeeds.
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let params = StepParams::HullWhite(HullWhiteStepParams {
            fit_tolerance: 1e-6,
            curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            base_date,
            initial_kappa: Some(0.04),
            initial_sigma: Some(0.008),
        });

        // Convert model premiums on the actual convention-driven schedules
        // to the flat normal quotes consumed by the engine.
        let df_fn = |t: f64| (-0.03 * t).exp();

        let mut quotes = vec![
            MarketQuote::Vol(VolQuote::SwaptionVol {
                id: QuoteId::new("USD-SWPTN-VOL-1Yx5Y-ATM"),
                expiry: Date::from_calendar_date(2026, Month::January, 1).expect("expiry"),
                maturity: Date::from_calendar_date(2031, Month::January, 1).expect("maturity"),
                strike: 0.03,
                vol: 0.01,
                quote_type: VolQuoteType::Normal,
                convention: SwaptionConventionId::new("USD"),
            }),
            MarketQuote::Vol(VolQuote::SwaptionVol {
                id: QuoteId::new("USD-SWPTN-VOL-2Yx5Y-ATM"),
                expiry: Date::from_calendar_date(2027, Month::January, 1).expect("expiry"),
                maturity: Date::from_calendar_date(2032, Month::January, 1).expect("maturity"),
                strike: 0.03,
                vol: 0.01,
                quote_type: VolQuoteType::Normal,
                convention: SwaptionConventionId::new("USD"),
            }),
            MarketQuote::Vol(VolQuote::SwaptionVol {
                id: QuoteId::new("USD-SWPTN-VOL-5Yx5Y-ATM"),
                expiry: Date::from_calendar_date(2030, Month::January, 1).expect("expiry"),
                maturity: Date::from_calendar_date(2035, Month::January, 1).expect("maturity"),
                strike: 0.03,
                vol: 0.01,
                quote_type: VolQuoteType::Normal,
                convention: SwaptionConventionId::new("USD"),
            }),
        ];
        let context = MarketContext::new()
            .insert(build_flat_discount_curve(0.03, base_date, "USD-OIS"))
            .expect("insert market curve");

        for quote in &mut quotes {
            if let MarketQuote::Vol(vol) = quote {
                let discount = context.get_discount("USD-OIS").expect("curve");
                set_atm_strike(vol, discount.as_ref());
                let (prepared, schedule) =
                    prepare_hw_swaption_input(vol, discount.as_ref(), Currency::USD, base_date)
                        .expect("contractual swaption input");
                let VolQuote::SwaptionVol {
                    strike,
                    vol: quoted_vol,
                    ..
                } = vol
                else {
                    unreachable!("swaption fixture");
                };
                let premium = contractual_swaption_price(
                    HullWhiteCalibrationParams::new(0.05, 0.01).expect("fixture parameters"),
                    &df_fn,
                    prepared.expiry,
                    *strike,
                    &schedule,
                )
                .expect("contractual swaption premium");
                let annuity: f64 = schedule
                    .payment_times
                    .iter()
                    .zip(&schedule.accruals)
                    .map(|(payment, accrual)| df_fn(*payment) * accrual)
                    .sum();
                *quoted_vol =
                    premium / (annuity * (prepared.expiry / (2.0 * std::f64::consts::PI)).sqrt());
            }
        }

        let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
            .expect("Hull-White step should calibrate");

        let StepOutput::Scalars(values) = outcome.output else {
            unreachable!("Hull-White calibration should return multiple scalar outputs");
        };
        assert!(
            values
                .iter()
                .any(|(key, _)| key.starts_with("USD-OIS_") && key.ends_with("KAPPA")),
            "expected calibrated kappa scalar output"
        );
        assert!(
            values
                .iter()
                .any(|(key, _)| key.starts_with("USD-OIS_") && key.ends_with("SIGMA")),
            "expected calibrated sigma scalar output"
        );
    }

    #[test]
    fn cap_floor_hull_white_step_publishes_one_scalar_model() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let params = StepParams::CapFloorHullWhite(CapFloorHullWhiteStepParams {
            fit_tolerance: 1e-6,
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            base_date,
            fixed_kappa: Some(0.0342),
            initial_kappa: None,
            initial_sigma: None,
            index_id: "USD-SOFR-3M".into(),
            volatility_mode: HullWhiteVolatilityMode::Scalar,
        });

        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("expiry");
        let vol = cap_quote_vol(&params, maturity, 0.0365, 0.0095);
        let quotes = vec![MarketQuote::Vol(VolQuote::CapFloorVol {
            id: QuoteId::new("USD-CAP-VOL-20300101-0.0365"),
            expiry: Date::from_calendar_date(2030, Month::January, 1).expect("expiry"),
            strike: 0.0365,
            vol,
            quote_type: VolQuoteType::Normal,
            is_cap: true,
        })];
        let context = MarketContext::new()
            .insert(build_flat_discount_curve(0.03, base_date, "USD-OIS"))
            .expect("insert market curve");

        let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
            .expect("cap/floor Hull-White step should calibrate");
        assert_eq!(
            outcome.report.metadata.get("frequency").map(String::as_str),
            Some("contractual")
        );

        let StepOutput::CapFloorHw1f(model) = outcome.output else {
            unreachable!("cap/floor Hull-White calibration must publish the fitted model");
        };
        assert!((model.kappa - 0.0342).abs() < 1e-12);
        let CapFloorHullWhiteVolatility::Scalar(sigma) = model.volatility else {
            unreachable!("expected constant sigma");
        };
        assert!((sigma - 0.0095).abs() < 1e-9);
    }

    #[test]
    fn cap_floor_hull_white_preserves_modified_following_month_end_payment() {
        // T+2 starts this term cap on 31 January. Its final 31 January 2026
        // accrual end is a Saturday, so modified following pays on 30 January.
        let base_date = Date::from_calendar_date(2025, Month::January, 29).expect("base date");
        let maturity = Date::from_calendar_date(2026, Month::January, 31).expect("maturity");
        let cap_params = CapFloorHullWhiteStepParams {
            fit_tolerance: 1e-6,
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            base_date,
            fixed_kappa: Some(0.0342),
            initial_kappa: None,
            initial_sigma: None,
            index_id: "USD-SOFR-3M".into(),
            volatility_mode: HullWhiteVolatilityMode::Scalar,
        };
        let schedule = prepare_hw_cap_schedule(&cap_params, maturity).expect("calendar schedule");
        let final_period = schedule.periods.last().expect("live final caplet");
        let expected_payment = finstack_quant_models::rates::clock::model_time(
            base_date,
            Date::from_calendar_date(2026, Month::January, 30).expect("payment"),
        );
        assert_eq!(final_period.payment_time, expected_payment);
        assert!(final_period.payment_time < final_period.end_time);
        let params = StepParams::CapFloorHullWhite(cap_params);
        let quotes = [MarketQuote::Vol(VolQuote::CapFloorVol {
            id: QuoteId::new("USD-CAP-EARLY-PAYMENT"),
            expiry: maturity,
            strike: 0.03,
            vol: cap_quote_vol(&params, maturity, 0.03, 0.0095),
            quote_type: VolQuoteType::Normal,
            is_cap: true,
        })];
        let context = MarketContext::new()
            .insert(build_flat_discount_curve(0.03, base_date, "USD-OIS"))
            .expect("insert market curve");
        let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
            .expect("valid term cap with an earlier adjusted payment");
        assert!(outcome.report.success);
    }

    #[test]
    fn term_cap_quote_uses_the_benchmark_publication_calendar_for_reset() {
        use time::macros::date;
        let params = CapFloorHullWhiteStepParams {
            base_date: date!(2025 - 01 - 17),
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-TERM".into(),
            index_id: "USD-SOFR-3M".into(),
            currency: Currency::USD,
            fit_tolerance: 1e-6,
            fixed_kappa: Some(0.0342),
            initial_kappa: None,
            initial_sigma: None,
            volatility_mode: HullWhiteVolatilityMode::Scalar,
        };
        let schedule =
            prepare_hw_cap_schedule(&params, date!(2025 - 05 - 14)).expect("USD term cap");
        let [stub] = &schedule.periods[..] else {
            unreachable!("one live stub coupon")
        };
        let time = |date| finstack_quant_models::rates::clock::model_time(params.base_date, date);
        // Good Friday is open on USNY and closed for the SOFR fixing. The coupon
        // starts Tuesday April 22, so its two-business-day reset is Thursday April 17.
        assert_eq!(stub.fixing_time, time(date!(2025 - 04 - 17)));
        assert_eq!(stub.index_start_time, time(date!(2025 - 04 - 22)));
        assert_eq!(stub.index_end_time, time(date!(2025 - 07 - 22)));
    }

    #[test]
    fn cap_floor_hull_white_rejects_compounded_overnight_index() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("base date");
        let params = CapFloorHullWhiteStepParams {
            fit_tolerance: 1e-6,
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            base_date,
            fixed_kappa: Some(0.0342),
            initial_kappa: None,
            initial_sigma: None,
            index_id: "USD-SOFR-OIS".into(),
            volatility_mode: HullWhiteVolatilityMode::Scalar,
        };
        let error = prepare_hw_cap_schedule(
            &params,
            Date::from_calendar_date(2030, Month::January, 1).expect("maturity"),
        )
        .expect_err("overnight coupons cannot be reinterpreted as term coupons");
        assert!(error.to_string().contains("requires a term index"));
    }

    #[test]
    fn piecewise_cap_floor_hull_white_step_persists_sigma_schedule() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let params = StepParams::CapFloorHullWhite(CapFloorHullWhiteStepParams {
            fit_tolerance: 1e-6,
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            base_date,
            fixed_kappa: Some(0.0342),
            initial_kappa: None,
            initial_sigma: None,
            index_id: "USD-SOFR-3M".into(),
            volatility_mode: HullWhiteVolatilityMode::Piecewise,
        });
        let maturity = Date::from_calendar_date(2030, Month::January, 1).expect("expiry");
        let vol = cap_quote_vol(&params, maturity, 0.0365, 0.0095);
        let quotes = vec![MarketQuote::Vol(VolQuote::CapFloorVol {
            id: QuoteId::new("USD-CAP-VOL-20300101-0.0365"),
            expiry: Date::from_calendar_date(2030, Month::January, 1).expect("expiry"),
            strike: 0.0365,
            vol,
            quote_type: VolQuoteType::Normal,
            is_cap: true,
        })];
        let context = MarketContext::new()
            .insert(build_flat_discount_curve(0.03, base_date, "USD-OIS"))
            .expect("insert market curve");

        let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
            .expect("piecewise cap/floor calibration");
        let StepOutput::CapFloorHw1f(model) = outcome.output else {
            unreachable!("piecewise cap/floor calibration must publish the fitted model");
        };
        assert_eq!(model.key.index_id.as_str(), "USD-SOFR-3M");
        let CapFloorHullWhiteVolatility::Piecewise(schedule) = model.volatility else {
            unreachable!("expected piecewise sigma");
        };
        assert_eq!(schedule.get_times(), &[0.0]);
    }

    #[test]
    fn svi_surface_step_builds_surface_from_option_vol_quotes() {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let expiry_1 = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");
        let expiry_2 = Date::from_calendar_date(2026, Month::January, 1).expect("valid date");
        let time_day_count = DayCount::Act365F;
        let t1 = time_day_count
            .year_fraction(base_date, expiry_1, DayCountContext::default())
            .expect("valid year fraction");
        let t2 = time_day_count
            .year_fraction(base_date, expiry_2, DayCountContext::default())
            .expect("valid year fraction");

        let params = StepParams::SviSurface(SviSurfaceParams {
            expiry_extrapolation: crate::api::schema::FittedExpiryExtrapolation::Error,

            slice_vol_tolerance: 0.005,
            vol_surface_id: "SPX-SVI".to_string(),
            base_date,
            underlying_ticker: "SPX".to_string(),
            discount_curve_id: Some("USD-OIS".into()),
            target_expiries: vec![t1, t2],
            target_strikes: vec![80.0, 90.0, 100.0, 110.0, 120.0],
            spot_override: Some(100.0),
            dividend_yield_override: Some(0.0),
        });

        let quotes = vec![
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-1-80"),
                underlying: UnderlyingId::new("SPX"),
                expiry: expiry_1,
                strike: 80.0,
                vol: 0.30,
                option_type: OptionType::Call,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-1-90"),
                underlying: UnderlyingId::new("SPX"),
                expiry: expiry_1,
                strike: 90.0,
                vol: 0.24,
                option_type: OptionType::Call,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-1-100"),
                underlying: UnderlyingId::new("SPX"),
                expiry: expiry_1,
                strike: 100.0,
                vol: 0.20,
                option_type: OptionType::Call,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-1-110"),
                underlying: UnderlyingId::new("SPX"),
                expiry: expiry_1,
                strike: 110.0,
                vol: 0.22,
                option_type: OptionType::Call,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-1-120"),
                underlying: UnderlyingId::new("SPX"),
                expiry: expiry_1,
                strike: 120.0,
                vol: 0.27,
                option_type: OptionType::Call,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-2-80"),
                underlying: UnderlyingId::new("SPX"),
                expiry: expiry_2,
                strike: 80.0,
                vol: 0.32,
                option_type: OptionType::Call,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-2-90"),
                underlying: UnderlyingId::new("SPX"),
                expiry: expiry_2,
                strike: 90.0,
                vol: 0.27,
                option_type: OptionType::Call,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-2-100"),
                underlying: UnderlyingId::new("SPX"),
                expiry: expiry_2,
                strike: 100.0,
                vol: 0.23,
                option_type: OptionType::Call,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-2-110"),
                underlying: UnderlyingId::new("SPX"),
                expiry: expiry_2,
                strike: 110.0,
                vol: 0.24,
                option_type: OptionType::Call,
            }),
            MarketQuote::Vol(VolQuote::OptionVol {
                id: QuoteId::new("SPX-VOL-2-120"),
                underlying: UnderlyingId::new("SPX"),
                expiry: expiry_2,
                strike: 120.0,
                vol: 0.28,
                option_type: OptionType::Call,
            }),
        ];

        let context = MarketContext::new()
            .insert(build_flat_discount_curve(0.03, base_date, "USD-OIS"))
            .expect("insert market curve");

        let outcome = execute_params(&params, &quotes, &context, &CalibrationConfig::default())
            .expect("SVI step should build a surface");

        let StepOutput::Surface(surface) = outcome.output else {
            unreachable!("SVI calibration should return a surface output");
        };
        assert_eq!(surface.id(), &CurveId::from("SPX-SVI"));
        assert_eq!(surface.grid_shape(), (2, 5));
        let atm_vol = finstack_quant_models::volatility::get_surface_vol(&surface, t1, 100.0)
            .expect("ATM point should exist");
        assert!(atm_vol.is_finite(), "ATM SVI vol should be finite");
        assert!(
            atm_vol > 0.0 && atm_vol < 1.0,
            "ATM SVI vol should be in a realistic range, got {atm_vol}"
        );
    }

    #[test]
    fn passing_runtime_gate_keeps_a_target_validation_failure() {
        let failed = CalibrationReport::for_type_with_tolerance(
            "vol_surface",
            std::collections::BTreeMap::new(),
            0,
            1e-6,
        )
        .with_validation_result(false, Some("SABR butterfly-spread arbitrage".to_string()));
        let report = attach_validation_result(failed, Ok(()), &CalibrationConfig::default());
        assert!(!report.validation_passed);
        assert!(!report.success);
        assert_eq!(
            report.validation_error.as_deref(),
            Some("SABR butterfly-spread arbitrage")
        );
    }
}
