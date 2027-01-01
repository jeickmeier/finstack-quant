//! Preparation and bucketing of contractual instrument schedules onto legal periods.

use super::super::exercise::{
    ExerciseTerms, ExerciseWindow, FixedCouponSchedule, WorstCallParams, worst_call_period,
};
use super::super::state::{SimulationState, WRITEDOWN_DE_MINIMIS};
use super::super::*;
use super::types::{
    CollateralKind, FeeComponent, FeeKind, InstrumentSchedule, InterestComponent, MarginTerms,
    NameState, PeriodBucket, PeriodDefaultSource, RevolverTerms, SpreadTerms, UtilizationTerms,
};
use crate::structured_credit::types::StructuredCredit;
use crate::structured_credit::types::{
    CallExercisePolicy, CollateralInstrument, InstrumentCollateral, PutExercisePolicy,
};
use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{CashFlowSchedule, FloatingRateSpec, RateControls};
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::{CFKind, CashFlow};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::process::cir::CirProcess;
use finstack_quant_valuations_fixed_income::bond::CashflowSpec;
use finstack_quant_valuations_fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, StochasticUtilizationSpec, UtilizationProcess,
    build_credit_spread_params,
};
use rust_decimal::prelude::ToPrimitive;
use std::sync::Arc;

/// Bucketed instrument schedules prepared once per valuation and shared by
/// every path.
pub(crate) struct PreparedInstrumentSchedules {
    /// One schedule per pool row, in pool order.
    pub(in super::super) schedules: Vec<InstrumentSchedule>,
    /// Valuation date of the projection source. Only raw projections from
    /// this opening information set can be shifted in the simulation.
    pub(in super::super) as_of: Date,
    /// Whether any instrument uses the refinancing-incentive call rule, which
    /// needs the deal discount curve each period.
    pub(in super::super) needs_discount_curve: bool,
}

impl PreparedInstrumentSchedules {
    /// Bucket every instrument's contractual schedule onto the prepared legal
    /// periods and resolve exercise, default and revolver terms.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Resolved deal whose pool carries instrument collateral.
    /// * `context` - Market context used to project each instrument's schedule.
    /// * `prepared` - Prepared simulation supplying the valuation date and periods.
    pub(crate) fn prepare(
        instrument: &StructuredCredit,
        context: &MarketContext,
        prepared: &PreparedDealSimulation,
    ) -> Result<Self> {
        let collateral = instrument.pool.instruments.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "instrument-schedule pool flows require instrument collateral".into(),
            )
        })?;
        let as_of = prepared.valuation_date;
        let period_dates: Vec<Date> = prepared
            .periods
            .iter()
            .map(|p| p.get_payment_date())
            .collect();
        if period_dates.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "instrument-schedule pool flows require at least one future payment period".into(),
            ));
        }

        let mut schedules = Vec::with_capacity(collateral.len());
        for held in collateral.iter() {
            schedules.push(build_schedule(
                held,
                collateral,
                context,
                as_of,
                &period_dates,
            )?);
        }
        if instrument.credit_model.default_spec.is_target()
            && schedules
                .iter()
                .any(|held| matches!(held.default_source, PeriodDefaultSource::HazardCurve(_)))
        {
            return Err(finstack_quant_core::Error::Validation(
                "instrument hazard curves cannot be combined with a pool-wide original-par target"
                    .into(),
            ));
        }
        // The incentive exercise rules and the margin of a fixed-rate
        // revolver with simulated draws all read the deal discount curve.
        let needs_discount_curve = schedules.iter().any(|s| {
            matches!(
                s.exercise.call_policy,
                CallExercisePolicy::RefinancingIncentive { .. }
            ) || matches!(
                s.exercise.put_policy,
                PutExercisePolicy::ReinvestmentIncentive { .. }
            ) || s.revolver.as_ref().is_some_and(|r| {
                r.utilization.is_some()
                    && r.margins
                        .iter()
                        .any(|m| matches!(m, MarginTerms::FixedRate(_)))
            })
        });
        Ok(Self {
            schedules,
            as_of,
            needs_discount_curve,
        })
    }

    /// Whether any revolver has simulated draws eligible for draw spread
    /// attribution against each reference path's fair spread.
    pub(crate) fn has_draw_spread_attribution(&self) -> bool {
        self.schedules
            .iter()
            .any(|s| s.revolver.as_ref().is_some_and(|r| r.utilization.is_some()))
    }

    /// Replace the closing-date balances of the materialized pool rows with
    /// each instrument's outstanding at the valuation date. A flow source does
    /// this before it reads its first period's rates, which are stated against
    /// the outstanding pool.
    ///
    /// # Arguments
    ///
    /// * `state` - Opening simulation state, with one pool row per schedule.
    pub(in super::super) fn seed_opening_balances(
        &self,
        state: &mut SimulationState<'_>,
    ) -> Result<()> {
        let rows = &mut state.pool_state;
        for (i, schedule) in self.schedules.iter().enumerate().take(rows.balances.len()) {
            if !rows.defaulted[i] {
                rows.balances[i] = schedule.opening_balance;
            }
        }
        state.pool_outstanding =
            Money::from_model_value(state.pool_state.balances.iter().sum(), state.currency)?;
        Ok(())
    }

    /// Fresh per-name states for one run.
    pub(in super::super) fn initial_names(&self) -> Vec<NameState> {
        self.schedules
            .iter()
            .map(|schedule| {
                let (utilization, spread) = match &schedule.revolver {
                    Some(terms) => (
                        if terms.commitment_at(0) > 0.0 {
                            (schedule.opening_balance / terms.commitment_at(0)).clamp(0.0, 1.0)
                        } else {
                            0.0
                        },
                        terms
                            .utilization
                            .as_ref()
                            .map_or(0.0, |u| u.spread.initial()),
                    ),
                    None => (0.0, 0.0),
                };
                NameState {
                    scale: 1.0,
                    retired: false,
                    utilization,
                    spread,
                    period_draw: 0.0,
                }
            })
            .collect()
    }

    /// The deal discount curve when any instrument's exercise rule needs it.
    pub(in super::super) fn discount_curve(
        &self,
        instrument: &StructuredCredit,
        context: &MarketContext,
    ) -> Result<Option<Arc<DiscountCurve>>> {
        if self.needs_discount_curve {
            Ok(Some(
                context.get_discount(instrument.discount_curve_id.as_str())?,
            ))
        } else {
            Ok(None)
        }
    }

    /// Verify the contractual draw calendar can be funded chronologically by
    /// event date inside each period (Record 08 item 6): a draw occurring on an
    /// earlier event date cannot be funded by a repayment occurring on a later
    /// event date within the same payment period.
    pub(in super::super) fn check_deterministic_funding(
        &self,
        reserve: f64,
        target: Option<f64>,
        period_dates: &[Date],
    ) -> Result<()> {
        let mut reserve = reserve.max(0.0);
        let mut balances: Vec<_> = self.schedules.iter().map(|s| s.opening_balance).collect();
        for (k, pay_date) in period_dates.iter().enumerate() {
            // Collect dated principal events across all instruments in period k.
            // Tuple: (date, is_draw_phase, inst_idx, draw_amt, repay_amt)
            // On the same date, repayments settle before/alongside draws (`is_draw_phase = 0` vs `1`),
            // whereas strictly later repayments cannot fund earlier draws.
            let mut events: Vec<(Date, u8, usize, f64, f64)> = Vec::new();
            for (inst_idx, schedule) in self.schedules.iter().enumerate() {
                let Some(bucket) = schedule.periods.get(k) else {
                    continue;
                };
                if bucket.dated_principal_events.is_empty() {
                    if bucket.repayment > 0.0 {
                        events.push((*pay_date, 0, inst_idx, 0.0, bucket.repayment));
                    }
                    if bucket.draw > 0.0 {
                        events.push((*pay_date, 1, inst_idx, bucket.draw, 0.0));
                    }
                } else {
                    for &(date, draw, repay) in &bucket.dated_principal_events {
                        if repay > 0.0 {
                            events.push((date, 0, inst_idx, 0.0, repay));
                        }
                        if draw > 0.0 {
                            events.push((date, 1, inst_idx, draw, 0.0));
                        }
                    }
                }
            }
            events.sort_by_key(|&(date, phase, inst_idx, _, _)| (date, phase, inst_idx));

            let mut collections = 0.0_f64;
            let mut revolver_repayments = 0.0_f64;
            let mut period_from_principal = 0.0_f64;
            for (event_date, _phase, inst_idx, draw, repay) in events {
                let schedule = &self.schedules[inst_idx];
                if repay > 0.0 {
                    let opening_repayment = repay.min(balances[inst_idx]);
                    collections += opening_repayment;
                    balances[inst_idx] = (balances[inst_idx] - repay).max(0.0);
                    if schedule.kind == CollateralKind::Revolver {
                        revolver_repayments += repay;
                    }
                }
                if draw > 0.0 {
                    let available = reserve + (collections - period_from_principal).max(0.0);
                    if draw > available + WRITEDOWN_DE_MINIMIS {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "collateral draw of {draw:.2} on {event_date} by [{}] exceeds the \
                             reserve account ({reserve:.2}) plus principal collections available \
                             as of that event date ({:.2}); fund the reserve or reduce the commitments",
                            schedule.id,
                            (collections - period_from_principal).max(0.0),
                        )));
                    }
                    let from_reserve = draw.min(reserve);
                    reserve -= from_reserve;
                    let from_principal = draw - from_reserve;
                    period_from_principal += from_principal;
                    balances[inst_idx] += draw;
                }
            }
            for (inst_idx, schedule) in self.schedules.iter().enumerate() {
                if let Some(bucket) = schedule.periods.get(k) {
                    balances[inst_idx] += bucket.pik;
                }
            }
            if let Some(target) = target {
                let room = (collections - period_from_principal).max(0.0);
                let top_up = revolver_repayments
                    .min(room)
                    .min((target - reserve).max(0.0));
                reserve += top_up;
            }
        }
        Ok(())
    }
}

/// Bucket one instrument's schedule and resolve its terms.
fn build_schedule(
    held: CollateralInstrument<'_>,
    collateral: &InstrumentCollateral,
    context: &MarketContext,
    as_of: Date,
    period_dates: &[Date],
) -> Result<InstrumentSchedule> {
    let id = held.id().clone();
    let (kind, schedule, opening_balance, maturity) = match held {
        CollateralInstrument::Bond(bond) => {
            let schedule = bond.raw_cashflow_schedule(context, as_of)?;
            // The instrument owner supplies the opening stock and exact
            // economic dates. Only convert to path units after date-batch replay.
            let opening = schedule.outstanding_at_dates(&[as_of])?[0].amount();
            (CollateralKind::Bond, schedule, opening, bond.maturity)
        }
        CollateralInstrument::TermLoan(loan) => {
            let schedule = loan.raw_cashflow_schedule(context, as_of)?;
            let opening = schedule.outstanding_at_dates(&[as_of])?[0].amount();
            (CollateralKind::TermLoan, schedule, opening, loan.maturity)
        }
        CollateralInstrument::Revolver(facility) => {
            let schedule = facility.raw_cashflow_schedule(context, as_of)?;
            // `drawn` is the balance at the simulation anchor in both
            // modes; deterministic events are future-only.
            let opening = facility.drawn.amount();
            (
                CollateralKind::Revolver,
                schedule,
                opening,
                facility.maturity,
            )
        }
    };

    let floating = match (held, held.loan_rate()) {
        (CollateralInstrument::Bond(bond), _) => floating_terms(&bond.cashflow_spec),
        (_, Some(RateSpec::Floating(spec))) => Some(spec),
        _ => None,
    };
    let periods = bucket_flows(&schedule, as_of, period_dates, floating, context)?;

    // Exercise terms.
    let (calls, puts): (Vec<ExerciseWindow>, Vec<ExerciseWindow>) = match held {
        CollateralInstrument::Bond(bond) => match &bond.call_put {
            Some(schedule) => (
                schedule
                    .calls
                    .iter()
                    .map(|c| ExerciseWindow {
                        start: c.start,
                        end: c.end,
                        price_pct: c.price_pct_of_par,
                    })
                    .collect(),
                schedule
                    .puts
                    .iter()
                    .map(|p| ExerciseWindow {
                        start: p.start,
                        end: p.end,
                        price_pct: p.price_pct_of_par,
                    })
                    .collect(),
            ),
            None => (Vec::new(), Vec::new()),
        },
        CollateralInstrument::TermLoan(loan) => (
            loan.call_schedule
                .as_ref()
                .map(|s| {
                    s.calls
                        .iter()
                        .map(|c| ExerciseWindow {
                            start: c.date,
                            end: loan.maturity,
                            price_pct: c.price_pct_of_par,
                        })
                        .collect()
                })
                .unwrap_or_default(),
            Vec::new(),
        ),
        CollateralInstrument::Revolver(_) => (Vec::new(), Vec::new()),
    };
    let fixed_coupon = match (held, held.loan_rate()) {
        (CollateralInstrument::Bond(bond), _) => fixed_coupon_of(&bond.cashflow_spec)?,
        (_, Some(RateSpec::Fixed { rate })) => Some(FixedCouponSchedule::Constant(rate.as_f64())),
        (_, _) => None,
    };
    let call_policy = collateral.call_policy_for(&id);
    let put_policy = collateral.put_policy_for(&id);
    let worst_period = if call_policy == CallExercisePolicy::Worst && !calls.is_empty() {
        let price = held.quoted_clean_price_pct().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "call policy 'worst' requires a quoted clean price on instrument '{id}'"
            ))
        })?;
        let accrued = match held {
            CollateralInstrument::Bond(bond) => {
                finstack_quant_cashflows::accrual::accrued_interest(
                    &schedule,
                    as_of,
                    bond.notional.currency(),
                    &[],
                )?
                .amount()
            }
            CollateralInstrument::TermLoan(loan) => {
                finstack_quant_cashflows::accrual::accrued_interest(
                    &schedule,
                    as_of,
                    loan.notional_limit.currency(),
                    &[],
                )?
                .amount()
            }
            CollateralInstrument::Revolver(_) => 0.0,
        };
        let mut cash_by_period = Vec::with_capacity(periods.len());
        let mut balance_by_period = Vec::with_capacity(periods.len());
        let mut running = opening_balance;
        for bucket in &periods {
            cash_by_period.push(bucket.interest() + bucket.fees() + bucket.repayment);
            running = (running - bucket.repayment + bucket.draw + bucket.pik).max(0.0);
            balance_by_period.push(running);
        }
        worst_call_period(WorstCallParams {
            as_of,
            price,
            accrued,
            opening_balance,
            period_dates,
            cash_by_period: &cash_by_period,
            balance_by_period: &balance_by_period,
            calls: &calls,
        })?
    } else {
        None
    };
    let exercise = ExerciseTerms {
        calls,
        puts,
        call_policy,
        put_policy,
        fixed_coupon,
        maturity,
        worst_period,
    };

    let default_source = held
        .credit_curve_id()
        .map_or(PeriodDefaultSource::DealModel, |c| {
            PeriodDefaultSource::HazardCurve(c.to_string())
        });
    let recovery_rate = match held {
        CollateralInstrument::Revolver(facility) => Some(facility.recovery_rate),
        CollateralInstrument::Bond(_) | CollateralInstrument::TermLoan(_) => None,
    };
    let floating_params = floating.map(RateControls::try_from).transpose()?;
    let revolver = match held {
        CollateralInstrument::Revolver(facility) => Some(RevolverTerms {
            commitments: (0..period_dates.len())
                .map(|k| {
                    let start = if k == 0 { as_of } else { period_dates[k - 1] };
                    facility.commitment_at(start).amount()
                })
                .collect(),
            leq: facility.leq,
            lc_exposure: (0..period_dates.len())
                .map(|k| {
                    let start = if k == 0 { as_of } else { period_dates[k - 1] };
                    facility.lc_exposure_at_default(start)
                })
                .collect::<Result<Vec<_>>>()?,
            lc_outstanding: (0..period_dates.len())
                .map(|k| {
                    let start = if k == 0 { as_of } else { period_dates[k - 1] };
                    Ok(facility.lc_outstanding_at(start)?.amount())
                })
                .collect::<Result<Vec<_>>>()?,
            day_count: facility.day_count,
            margins: (0..period_dates.len())
                .map(|k| {
                    let start = if k == 0 { as_of } else { period_dates[k - 1] };
                    let delta = facility.margin_delta_bp_at(start) / BASIS_POINTS_PER_UNIT;
                    match &facility.rate {
                        RateSpec::Fixed { rate } => MarginTerms::FixedRate(rate.as_f64() + delta),
                        RateSpec::Floating(_) => MarginTerms::Spread,
                    }
                })
                .collect(),
            utilization: match &facility.draw_repay_spec {
                DrawRepaySpec::Deterministic(_) => None,
                DrawRepaySpec::Stochastic(spec) => {
                    Some(utilization_terms(facility, spec, context, as_of)?)
                }
            },
        }),
        CollateralInstrument::Bond(_) | CollateralInstrument::TermLoan(_) => None,
    };

    Ok(InstrumentSchedule {
        id: id.to_string(),
        kind,
        opening_balance,
        maturity,
        periods,
        exercise,
        default_source,
        recovery_rate,
        floating_params,
        revolver,
    })
}

/// Utilization and spread process terms of a stochastic revolver (Record 16
/// item 1). Requires explicit `spec.mc_config` and explicit `util_credit_corr`
/// without synthesized defaults or `correlation_matrix[0][2]` extraction.
fn utilization_terms(
    facility: &RevolvingCredit,
    spec: &StochasticUtilizationSpec,
    context: &MarketContext,
    as_of: Date,
) -> Result<UtilizationTerms> {
    let UtilizationProcess::MeanReverting {
        theta,
        kappa,
        sigma,
        spread_sensitivity,
    } = &spec.utilization_process;
    let anchor = as_of.max(facility.issue_date);
    let mc_config = spec.mc_config.as_ref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "stochastic revolver '{}' requires explicit mc_config (synthesized defaults are retired under Record 16 item 1)",
            facility.id.as_str()
        ))
    })?;
    if mc_config.correlation_matrix.is_some() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "stochastic revolver '{}' must specify util_credit_corr directly rather than correlation_matrix (Record 16 item 1)",
            facility.id.as_str()
        )));
    }
    let params = build_credit_spread_params(mc_config, facility, context, anchor)?;
    let spread = match params.cir {
        Some(cir) => SpreadTerms::Cir {
            process: CirProcess::new(cir),
            initial: params.initial,
        },
        None => SpreadTerms::Constant(params.initial),
    };
    if *spread_sensitivity != 0.0 && params.initial <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "spread-linked utilization requires a positive opening spread".into(),
        ));
    }
    let util_credit_corr = mc_config.util_credit_corr.unwrap_or(0.0);
    if !util_credit_corr.is_finite() || !(-1.0..=1.0).contains(&util_credit_corr) {
        return Err(finstack_quant_core::Error::Validation(
            "invalid utilization-credit correlation".into(),
        ));
    }
    Ok(UtilizationTerms {
        kappa: *kappa,
        theta: *theta,
        sigma: *sigma,
        spread_sensitivity: *spread_sensitivity,
        util_credit_corr,
        spread,
    })
}

/// Capitalized amount of a PIK row: its explicit principal delta, never its
/// cash amount (record CORE-CONVENTIONS-015 #1, #4).
fn pik_delta(cf: &finstack_quant_core::cashflow::CashFlow) -> Result<f64> {
    cf.get_principal_delta()
        .map(|delta| delta.amount())
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "PIK row on {} has no principal_delta",
                cf.get_date()
            ))
        })
}

/// Balance a rate-based flow accrued on: `amount / (rate × accrual)`.
fn accrual_basis(cf: &CashFlow) -> f64 {
    match cf.get_rate() {
        Some(rate) if rate.abs() > 1e-12 && cf.get_accrual_factor() > 0.0 => {
            cf.get_amount().amount() / (rate * cf.get_accrual_factor())
        }
        _ => 0.0,
    }
}

/// Bucket a schedule's future flows by legal period `(pay_{k-1}, pay_k]`.
/// Flows dated strictly after the deal's final payment date are NOT
/// automatically accelerated into the last bucket (Record 08 item 2).
fn bucket_flows(
    schedule: &CashFlowSchedule,
    as_of: Date,
    period_dates: &[Date],
    floating: Option<&FloatingRateSpec>,
    market: &MarketContext,
) -> Result<Vec<PeriodBucket>> {
    let mut periods: Vec<PeriodBucket> = (0..period_dates.len())
        .map(|_| PeriodBucket::default())
        .collect();

    for cf in schedule.get_flows() {
        if cf.get_date() <= as_of {
            continue;
        }
        // Do not accelerate post-legal-final collateral cashflows into the
        // deal's last payment period (Record 08 item 2).
        let Some(k) = period_dates.iter().position(|pay| *pay >= cf.get_date()) else {
            continue;
        };
        let bucket = &mut periods[k];
        let amount = cf.get_amount().amount();
        match cf.get_kind() {
            CFKind::Fixed | CFKind::InflationCoupon | CFKind::Stub => {
                bucket.interest.push(InterestComponent {
                    projected: amount,
                    basis: accrual_basis(cf),
                    accrual: cf.get_accrual_factor(),
                    index_rate: None,
                    projected_as_of: None,
                    rate: cf.get_rate(),
                });
            }
            CFKind::Floating => {
                let terms = floating.ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "floating collateral has no contractual index".into(),
                    )
                })?;
                let id = terms.index_id.as_str();
                // Only a single term observation has a scalar raw quote. An
                // overnight/composite coupon needs its own full path replay.
                let mut projected_as_of = Some(as_of);
                let mut index_rate = None;
                if !terms.compounding.is_overnight()
                    && let Some(reset) = cf.get_reset_date()
                {
                    let release =
                        finstack_quant_cashflows::builder::rate_publication_date(id, reset)?;
                    if release < as_of
                        || (release == as_of && market.get_fixing_published(id, as_of))
                    {
                        projected_as_of = None;
                    } else if let Some(row) = schedule
                        .get_meta()
                        .projected_fixings
                        .iter()
                        .find(|row| row.index_id() == id && row.date() == reset)
                    {
                        if row.as_of() != as_of
                            || row.source() != terms.get_forward_curve_id()?.as_str()
                        {
                            return Err(finstack_quant_core::Error::Validation(format!(
                                "inconsistent projection source for {id} on {reset}"
                            )));
                        }
                        index_rate = Some(row.value());
                    }
                }
                bucket.interest.push(InterestComponent {
                    projected: amount,
                    basis: accrual_basis(cf),
                    accrual: cf.get_accrual_factor(),
                    index_rate,
                    projected_as_of,
                    rate: cf.get_rate(),
                });
            }
            CFKind::Fee
            | CFKind::CommitmentFee
            | CFKind::UsageFee
            | CFKind::FacilityFee
            | CFKind::LcFee
            | CFKind::FrontingFee => {
                let kind = match cf.get_kind() {
                    CFKind::CommitmentFee => FeeKind::Commitment,
                    CFKind::UsageFee => FeeKind::Usage,
                    _ => FeeKind::Fixed,
                };
                bucket.fees.push(FeeComponent {
                    projected: amount,
                    basis: accrual_basis(cf),
                    accrual: cf.get_accrual_factor(),
                    rate: cf.get_rate(),
                    kind,
                });
            }
            CFKind::Notional
            | CFKind::Amortization
            | CFKind::PrePayment
            | CFKind::RevolvingDraw
            | CFKind::RevolvingRepayment => {
                if amount < 0.0 {
                    bucket.draw += -amount;
                    bucket
                        .dated_principal_events
                        .push((cf.get_date(), -amount, 0.0));
                } else {
                    bucket.repayment += amount;
                    bucket
                        .dated_principal_events
                        .push((cf.get_date(), 0.0, amount));
                }
            }
            CFKind::Pik => bucket.pik += pik_delta(cf)?,
            _ => {}
        }
    }
    Ok(periods)
}

fn fixed_coupon_of(spec: &CashflowSpec) -> Result<Option<FixedCouponSchedule>> {
    let to_f64 = |d: rust_decimal::Decimal| -> Result<f64> {
        d.to_f64().ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "coupon {d} cannot be represented as f64"
            ))
        })
    };
    match spec {
        CashflowSpec::Fixed(fixed) => Ok(Some(FixedCouponSchedule::Constant(to_f64(fixed.rate)?))),
        CashflowSpec::StepUp(step_up) => {
            let initial_rate = to_f64(step_up.initial_rate)?;
            let mut steps = Vec::with_capacity(step_up.step_schedule.len());
            for &(date, rate) in &step_up.step_schedule {
                steps.push((date, to_f64(rate)?));
            }
            steps.sort_by_key(|(date, _)| *date);
            Ok(Some(FixedCouponSchedule::StepUp {
                initial_rate,
                steps,
            }))
        }
        CashflowSpec::Floating(_) | CashflowSpec::Custom(_) => Ok(None),
        CashflowSpec::ZeroCoupon(_) => Ok(Some(FixedCouponSchedule::Constant(0.0))),
        CashflowSpec::Amortizing { base, .. } => fixed_coupon_of(base),
    }
}

fn floating_terms(spec: &CashflowSpec) -> Option<&FloatingRateSpec> {
    match spec {
        CashflowSpec::Floating(floating) => Some(&floating.rate_spec),
        CashflowSpec::Amortizing { base, .. } => floating_terms(base),
        CashflowSpec::Fixed(_)
        | CashflowSpec::StepUp(_)
        | CashflowSpec::ZeroCoupon(_)
        | CashflowSpec::Custom(_) => None,
    }
}
