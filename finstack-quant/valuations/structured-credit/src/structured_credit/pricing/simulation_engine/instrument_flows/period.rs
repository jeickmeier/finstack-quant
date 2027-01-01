//! Single-period execution for schedule-driven instrument collateral.

use super::super::exercise::RateView;
use super::super::pool_flows::PoolFlows;
use super::super::recovery::RecoveryFactor;
use super::super::reserve::{fund_collateral_draws, replenish_reserve_from_repayments};
use super::super::state::SimulationState;
use super::schedule::PreparedInstrumentSchedules;
use super::types::{CollateralKind, NameState, PeriodBucket};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// Period default probability and recovery of one instrument from its hazard
/// curve: the probability of defaulting in `(prev_date, pay_date]`
/// conditional on surviving to `prev_date`.
///
/// # Arguments
///
/// * `context` - Market context holding the hazard curve.
/// * `curve_id` - Hazard curve identifier.
/// * `prev_date` - Period start (exclusive).
/// * `pay_date` - Period payment date (inclusive).
/// * `recovery_override` - Instrument recovery that replaces the curve's.
pub(in super::super) fn hazard_period_default(
    context: &MarketContext,
    curve_id: &str,
    prev_date: Date,
    pay_date: Date,
    recovery_override: Option<f64>,
) -> Result<(f64, f64)> {
    let hazard = context.get_hazard(curve_id)?;
    let pd = hazard.conditional_default_prob_on_dates(prev_date, pay_date)?;
    Ok((pd, recovery_override.unwrap_or(hazard.recovery_rate())))
}

/// Per-name inputs for one legal period.
#[derive(Debug, Clone, Copy)]
pub(in super::super) struct NamePeriod {
    /// Period default probability (a realized default is `1.0`).
    pub(in super::super) pd: f64,
    /// Recovery fraction applied to this period's default.
    pub(in super::super) recovery_rate: RecoveryFactor,
    /// End-of-period utilization for revolvers with simulated draws; `None`
    /// keeps the bucketed draw schedule.
    pub(in super::super) utilization: Option<f64>,
    /// Interest added on the counterfactual path where earlier draws accrue
    /// at their fair spread instead of the contractual margin (signed, in
    /// pool currency, before the default haircut).
    pub(in super::super) interest_addon: f64,
}

/// One legal period's inputs shared by every instrument.
pub(in super::super) struct PeriodModel<'a> {
    /// Index of the legal period being simulated.
    pub(in super::super) k: usize,
    /// Period start (exclusive).
    pub(in super::super) prev_date: Date,
    /// Period payment date (inclusive).
    pub(in super::super) pay_date: Date,
    /// Behavioural prepayment rate for the period, applied to bonds and loans.
    pub(in super::super) period_smm: f64,
    /// Refinancing-rate view for the incentive exercise rule.
    pub(in super::super) rate_view: RateView<'a>,
    /// Per-name inputs, in pool order.
    pub(in super::super) names: &'a [NamePeriod],
}

/// A funded draw's destination.
enum DrawUse {
    /// Principal advanced to the borrower, including any amount due back
    /// before this legal payment date (e.g. a draw followed by maturity).
    Balance { repayment_due: f64 },
    /// Drawn at default and written off, recovering at the given rate.
    LossAtDefault { recovery_rate: RecoveryFactor },
}

struct DrawRequest {
    index: usize,
    amount: f64,
    destination: DrawUse,
}

/// Simulate one legal period of instrument collateral.
///
/// Applies, per instrument, the period default and recovery, the coupon and
/// fees (re-projected on the rate shift and, for simulated revolvers, on the
/// simulated balance), scheduled or simulated principal, behavioural
/// prepayment and exercise; then funds the period's draws from the reserve
/// and principal collections and replenishes the reserve from revolver
/// repayments.
///
/// # Arguments
///
/// * `prepared` - Shared bucketed schedules.
/// * `names` - Per-name running states of this run, in pool order.
/// * `state` - Simulation state whose pool rows and reserve are updated.
/// * `model` - This period's dates and per-name inputs.
pub(in super::super) fn run_period(
    prepared: &PreparedInstrumentSchedules,
    names: &mut [NameState],
    state: &mut SimulationState<'_>,
    model: PeriodModel<'_>,
) -> Result<PoolFlows> {
    let ccy = state.currency;
    let as_of = prepared.as_of;
    let schedules = &prepared.schedules;
    let k = model.k;
    let pay_date = model.pay_date;
    let prev_date = model.prev_date;

    if schedules.len() != state.pool_state.len()
        || names.len() != schedules.len()
        || model.names.len() != schedules.len()
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "instrument schedules ({}) do not align with pool rows ({})",
            schedules.len(),
            state.pool_state.len()
        )));
    }

    let empty = PeriodBucket::default();
    let shift = state.floating_rate_shift;
    let mut flows = PoolFlows::zero(ccy);
    let mut total_interest = 0.0;
    let mut total_scheduled = 0.0;
    let mut total_prepay = 0.0;
    let mut total_default = Money::zero(ccy);
    let mut total_recovery = Money::zero(ccy);
    let mut total_premium = 0.0;
    let mut total_redemption_discount = 0.0;
    let mut mandatory_requests: Vec<DrawRequest> = Vec::new();
    let mut discretionary_requests: Vec<DrawRequest> = Vec::new();
    let mut revolver_repayments = 0.0;

    for name in names.iter_mut() {
        name.period_draw = 0.0;
    }
    for (i, schedule) in schedules.iter().enumerate() {
        let name = &mut names[i];
        if name.retired || state.pool_state.defaulted[i] {
            continue;
        }
        let input = model.names[i];
        let bucket = schedule.periods.get(k).unwrap_or(&empty);
        let balance = state.pool_state.balances[i].max(0.0);
        let simulated = schedule.revolver.as_ref().zip(input.utilization);
        if balance <= 0.0 && bucket.draw <= 0.0 && bucket.pik <= 0.0 && simulated.is_none() {
            continue;
        }

        let pd = input.pd.clamp(0.0, 1.0);
        let recovery_rate = input.recovery_rate;
        let scale_bop = name.scale;
        // Interest and fees on the pre-default position, haircut for the
        // defaulting fraction accruing half the period on average.
        let haircut = 1.0 - 0.5 * pd;
        let params = schedule.floating_params.as_ref();
        let carry = match simulated {
            Some((terms, _)) => {
                let commitment = terms.commitment_at(k) * scale_bop;
                let interest = if bucket.interest.is_empty() {
                    // The expected schedule carried no balance this period;
                    // accrue the simulated balance at the nearest recorded rate.
                    let accrual = terms.day_count.year_fraction(
                        prev_date.max(as_of),
                        pay_date,
                        DayCountContext::default(),
                    )?;
                    balance * accrual * schedule.fallback_rate(k)
                } else {
                    bucket.interest_on_balance(balance, shift, as_of, params)?
                };
                interest + bucket.fees_on_balance(balance, commitment, scale_bop)
            }
            None => (bucket.interest_with_shift(shift, as_of, params)? + bucket.fees()) * scale_bop,
        };
        total_interest += (carry + input.interest_addon) * haircut;

        // Loan-equivalent exposure: the defaulting fraction draws part of its
        // undrawn commitment, funded through the reserve and lost at once.
        if let Some(terms) = &schedule.revolver
            && (terms.leq > 0.0 || terms.lc_exposure_at(k) > 0.0)
            && pd > 0.0
        {
            let undrawn = (terms.commitment_at(k) * scale_bop
                - terms.lc_outstanding_at(k) * scale_bop
                - balance)
                .max(0.0);
            let leq_draw = (undrawn * terms.leq + terms.lc_exposure_at(k) * scale_bop) * pd;
            if leq_draw > 0.0 {
                // Default-conversion requests share equal second-tier priority
                // with discretionary utilization requests after mandatory
                // scheduled draws are funded (Record 08 Independent Check #3).
                discretionary_requests.push(DrawRequest {
                    index: i,
                    amount: leq_draw,
                    destination: DrawUse::LossAtDefault { recovery_rate },
                });
            }
        }

        let default_amt = balance * pd;
        let par = Money::from_model_value(default_amt, ccy)?;
        total_default = total_default.checked_add(par)?;
        total_recovery = total_recovery.checked_add(recovery_rate.proceeds(par)?)?;
        if pd >= 1.0 - 1e-10 {
            state.pool_state.defaulted[i] = true;
            state.pool_state.balances[i] = 0.0;
            name.retired = true;
            name.scale = 0.0;
            continue;
        }

        let scale_after = scale_bop * (1.0 - pd);
        let after_default = balance - default_amt;
        let (repayment, draw_req, pik) = match simulated {
            Some((terms, utilization)) => {
                // Cap qualified funding candidate by live commitment less
                // outstanding letters of credit (Record 16 item 4 + Check #1).
                let live_commitment = terms.commitment_at(k) * scale_after;
                let max_funded =
                    (live_commitment - terms.lc_outstanding_at(k) * scale_after).max(0.0);
                let target = (utilization.clamp(0.0, 1.0) * live_commitment).min(max_funded);
                (
                    (after_default - target).max(0.0),
                    (target - after_default).max(0.0),
                    0.0,
                )
            }
            None => (
                (bucket.repayment * scale_after).min(after_default),
                bucket.draw * scale_after,
                bucket.pik * scale_after,
            ),
        };
        let mut remaining = (after_default - repayment).max(0.0);

        // Prepayment on the survivor after scheduled principal; revolvers
        // have no behavioural prepayment, utilization is their model.
        let prepay = if schedule.kind == CollateralKind::Revolver {
            0.0
        } else {
            remaining * model.period_smm
        };
        remaining -= prepay;

        // Call or put exercise on whatever remains.
        let mut redeemed = 0.0;
        if remaining > 0.0
            && let Some(redemption) =
                schedule
                    .exercise
                    .evaluate(k, prev_date, pay_date, model.rate_view)?
        {
            let par = remaining;
            let cash = par * redemption.price_pct.min(100.0) / 100.0;
            let premium = par * (redemption.price_pct - 100.0).max(0.0) / 100.0;
            total_premium += premium;
            // Below-par exercise is a redemption discount, kept separate from
            // gross credit default and realized credit loss (Record 09 item 3).
            total_redemption_discount += (par - cash).max(0.0);
            redeemed = cash;
            remaining = 0.0;
            name.retired = true;
        }
        // A simulated revolver retires at its maturity period.
        if simulated.is_some() && pay_date >= schedule.maturity {
            name.retired = true;
        }

        total_scheduled += repayment;
        total_prepay += prepay + redeemed;
        if schedule.kind == CollateralKind::Revolver {
            revolver_repayments += repayment;
        }

        name.scale = if name.retired {
            0.0
        } else if schedule.kind == CollateralKind::Revolver {
            scale_after
        } else {
            scale_after * (1.0 - model.period_smm)
        };
        state.pool_state.balances[i] = remaining + pik;
        if draw_req > 0.0 && !name.retired {
            let request = DrawRequest {
                index: i,
                amount: draw_req,
                destination: DrawUse::Balance {
                    repayment_due: if simulated.is_none() {
                        (bucket.repayment * scale_after - repayment).max(0.0)
                    } else {
                        0.0
                    },
                },
            };
            if simulated.is_some() {
                discretionary_requests.push(request);
            } else {
                mandatory_requests.push(request);
            }
        }
    }

    // Fund this period's draws: reserve first, then principal collections.
    // Contractual mandatory draws take strict priority and fail valuation when
    // unfundable; remaining liquidity splits pro rata across equal-priority
    // default-conversion and discretionary requests (Record 08 item 6 +
    // Independent Check #3, Record 16 item 4).
    let collections = total_scheduled + total_prepay;
    let mandatory_total: f64 = mandatory_requests.iter().map(|r| r.amount).sum();
    let mandatory_funding = if mandatory_total > 0.0 {
        let funding = fund_collateral_draws(
            state,
            Money::from_model_value(mandatory_total, ccy)?,
            Money::from_model_value(collections, ccy)?,
        )?;
        if funding.unfunded.amount() > 1e-9 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "mandatory collateral draws ({mandatory_total:.6}) on {pay_date} exceed \
                 available reserve and principal collections (unfunded: {})",
                funding.unfunded
            )));
        }
        funding
    } else {
        super::super::reserve::DrawFunding {
            from_reserve: Money::zero(ccy),
            from_principal: Money::zero(ccy),
            unfunded: Money::zero(ccy),
        }
    };
    for request in mandatory_requests {
        let amount = request.amount;
        match request.destination {
            DrawUse::Balance { repayment_due } => {
                // A repayment above opening par can only return the funded
                // portion of this draw. It cannot finance its own advance.
                let repaid = repayment_due.min(amount);
                total_scheduled += repaid;
                if schedules[request.index].kind == CollateralKind::Revolver {
                    revolver_repayments += repaid;
                }
                state.pool_state.balances[request.index] += amount - repaid;
                names[request.index].period_draw += amount;
            }
            DrawUse::LossAtDefault { recovery_rate } => {
                let par = Money::from_model_value(amount, ccy)?;
                total_default = total_default.checked_add(par)?;
                total_recovery = total_recovery.checked_add(recovery_rate.proceeds(par)?)?;
            }
        }
    }

    let remaining_collections = (collections - mandatory_funding.from_principal.amount()).max(0.0);
    let discretionary_total: f64 = discretionary_requests.iter().map(|r| r.amount).sum();
    let discretionary_funding = if discretionary_total > 0.0 {
        let funding = fund_collateral_draws(
            state,
            Money::from_model_value(discretionary_total, ccy)?,
            Money::from_model_value(remaining_collections, ccy)?,
        )?;
        if funding.unfunded.amount() > 0.0 {
            tracing::warn!(
                target: "finstack_quant_valuations::structured_credit",
                pay_date = %pay_date,
                unfunded = funding.unfunded.amount(),
                "discretionary collateral draws exceeded remaining reserve and principal \
                 collections; the shortfall is capped and recorded as unfunded"
            );
        }
        funding
    } else {
        super::super::reserve::DrawFunding {
            from_reserve: Money::zero(ccy),
            from_principal: Money::zero(ccy),
            unfunded: Money::zero(ccy),
        }
    };
    let funded_disc =
        discretionary_funding.from_reserve.amount() + discretionary_funding.from_principal.amount();
    let disc_ratio = if discretionary_total > 0.0 {
        (funded_disc / discretionary_total).clamp(0.0, 1.0)
    } else {
        0.0
    };
    for request in discretionary_requests {
        let amount = request.amount * disc_ratio;
        match request.destination {
            DrawUse::Balance { repayment_due } => {
                let repaid = repayment_due.min(amount);
                total_scheduled += repaid;
                if schedules[request.index].kind == CollateralKind::Revolver {
                    revolver_repayments += repaid;
                }
                state.pool_state.balances[request.index] += amount - repaid;
                names[request.index].period_draw += amount;
            }
            DrawUse::LossAtDefault { recovery_rate } => {
                let par = Money::from_model_value(amount, ccy)?;
                total_default = total_default.checked_add(par)?;
                total_recovery = total_recovery.checked_add(recovery_rate.proceeds(par)?)?;
            }
        }
    }

    // Reset simulated revolver utilization from actual funded par over live
    // commitment after funding (Record 16 item 4 + Independent Check #1).
    for (i, schedule) in schedules.iter().enumerate() {
        if names[i].retired || state.pool_state.defaulted[i] {
            continue;
        }
        if let (Some(terms), Some(_)) = (schedule.revolver.as_ref(), model.names[i].utilization) {
            let live_commitment = terms.commitment_at(k) * names[i].scale;
            names[i].utilization = if live_commitment > 0.0 {
                (state.pool_state.balances[i] / live_commitment).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }

    let total_draw_from_principal = mandatory_funding
        .from_principal
        .checked_add(discretionary_funding.from_principal)?;

    // Revolver repayments replenish the reserve toward its target, bounded
    // by the principal cash still available after draw funding.
    let room = (total_scheduled + total_prepay - total_draw_from_principal.amount()).max(0.0);
    let replenished = replenish_reserve_from_repayments(
        state,
        Money::from_model_value(revolver_repayments.min(room), ccy)?,
    )?;

    flows.interest = Money::from_model_value(total_interest, ccy)?;
    flows.scheduled_principal = Money::from_model_value(total_scheduled, ccy)?;
    flows.prepayment = Money::from_model_value(total_prepay, ccy)?;
    flows.default = total_default;
    flows.recovery = total_recovery;
    flows.call_premium = Money::from_model_value(total_premium, ccy)?;
    flows.redemption_discount = Money::from_model_value(total_redemption_discount, ccy)?;
    flows.draw_from_principal = total_draw_from_principal;
    flows.reserve_replenished = replenished;
    Ok(flows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::HazardCurve;
    use time::macros::date;

    #[test]
    fn local_hazard_retains_rare_events_and_rejects_invalid_intervals() -> Result<()> {
        let start = date!(2025 - 01 - 01);
        let end = date!(2026 - 01 - 01);
        let curve = HazardCurve::flat("RARE", start, 1e-20, 0.4, DayCount::Act365F)?;
        let context = MarketContext::new().insert(curve)?;
        // The one-year exponential survival complement rounds to 1e-20,
        // although each absolute survival rounds to one.
        assert_eq!(
            hazard_period_default(&context, "RARE", start, end, None)?,
            (1e-20, 0.4)
        );
        assert_eq!(
            hazard_period_default(&context, "RARE", end, end, Some(0.25))?,
            (0.0, 0.25)
        );
        assert!(hazard_period_default(&context, "RARE", date!(2024 - 12 - 31), end, None).is_err());
        assert!(hazard_period_default(&context, "RARE", end, start, None).is_err());
        Ok(())
    }

    fn revolver_schedule(
        id: &str,
        opening: f64,
        commitment: f64,
        lc_outstanding: f64,
        leq: f64,
        scheduled_draw: f64,
        scheduled_repayment: f64,
    ) -> super::super::types::InstrumentSchedule {
        use super::super::super::exercise::ExerciseTerms;
        use super::super::types::{
            InstrumentSchedule, MarginTerms, PeriodDefaultSource, RevolverTerms,
        };
        InstrumentSchedule {
            id: id.into(),
            kind: CollateralKind::Revolver,
            opening_balance: opening,
            maturity: date!(2030 - 01 - 01),
            periods: vec![PeriodBucket {
                draw: scheduled_draw,
                repayment: scheduled_repayment,
                ..PeriodBucket::default()
            }],
            exercise: ExerciseTerms {
                calls: Vec::new(),
                puts: Vec::new(),
                call_policy: crate::structured_credit::types::CallExercisePolicy::default(),
                put_policy: crate::structured_credit::types::PutExercisePolicy::default(),
                fixed_coupon: None,
                maturity: date!(2030 - 01 - 01),
                worst_period: None,
            },
            default_source: PeriodDefaultSource::DealModel,
            recovery_rate: Some(0.4),
            floating_params: None,
            revolver: Some(RevolverTerms {
                commitments: vec![commitment],
                leq,
                lc_exposure: vec![0.0],
                lc_outstanding: vec![lc_outstanding],
                day_count: DayCount::Act360,
                margins: vec![MarginTerms::FixedRate(0.05)],
                utilization: None,
            }),
        }
    }

    fn minimal_state(
        balances: &[f64],
        reserve: f64,
    ) -> (
        crate::structured_credit::AssetPool,
        crate::structured_credit::TrancheStructure,
    ) {
        use crate::structured_credit::{AssetPool, DealType, PoolAsset, Tranche, TrancheStructure};
        use finstack_quant_cashflows::builder::RateSpec;
        use finstack_quant_core::currency::Currency;
        use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
        let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
        for (idx, &bal) in balances.iter().enumerate() {
            pool.assets.push(PoolAsset::fixed_rate_bond(
                format!("R{idx}"),
                Money::new(bal.max(1.0), Currency::USD).expect("money"),
                0.05,
                date!(2030 - 01 - 01),
                DayCount::Act360,
            ));
        }
        pool.reserve_account = Money::new(reserve, Currency::USD).expect("reserve");
        let senior = Tranche::new(
            "A",
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::from((1_000_i64, Currency::USD)),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            date!(2030 - 01 - 01),
        )
        .expect("tranche");
        let tranches = TrancheStructure::new(vec![senior]).expect("tranches");
        (pool, tranches)
    }

    /// Record 16 item 4 + Independent Check #1:
    /// - LC outstanding caps funded par at `commitment - lc_outstanding`.
    /// - Partial funding resets `names[i].utilization` to `funded_par / live_commitment`.
    #[test]
    fn rec16_revolver_lc_cap_and_partial_funding_reset_utilization() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let pay = date!(2026 - 01 - 01);

        // Case A (Independent Check #1): commitment=100, LC=20, opening=20,
        // target utilization=0.45 => desired par=45 (<= 80 cap), request=25.
        // Reserve=9 => funds 9, ending par=29, utilization resets to 0.29.
        let (pool, tranches) = minimal_state(&[20.0], 9.0);
        let mut state = SimulationState::new(&pool, &tranches, as_of, as_of, 0)?;
        state.pool_state.balances[0] = 20.0;
        let prepared = PreparedInstrumentSchedules {
            schedules: vec![revolver_schedule("R0", 20.0, 100.0, 20.0, 0.0, 0.0, 0.0)],
            as_of,
            needs_discount_curve: false,
        };
        let mut names = vec![NameState {
            scale: 1.0,
            retired: false,
            utilization: 0.45,
            spread: 0.0,
            period_draw: 0.0,
        }];
        run_period(
            &prepared,
            &mut names,
            &mut state,
            PeriodModel {
                k: 0,
                prev_date: as_of,
                pay_date: pay,
                period_smm: 0.0,
                rate_view: RateView {
                    curve: None,
                    shift: 0.0,
                },
                names: &[NamePeriod {
                    pd: 0.0,
                    recovery_rate: RecoveryFactor::Rate(0.4),
                    utilization: Some(0.45),
                    interest_addon: 0.0,
                }],
            },
        )?;
        assert!((state.pool_state.balances[0] - 29.0).abs() < 1e-9);
        assert!((names[0].utilization - 0.29).abs() < 1e-9);
        assert!((state.cumulative_unfunded_draws.amount() - 16.0).abs() < 1e-9);

        // Case B (LC cap binds): commitment=100, LC=20, opening=20,
        // target utilization=0.90 => capped at 80 (draw=60), utilization resets to 0.80.
        let (pool_b, tranches_b) = minimal_state(&[20.0], 100.0);
        let mut state_b = SimulationState::new(&pool_b, &tranches_b, as_of, as_of, 0)?;
        state_b.pool_state.balances[0] = 20.0;
        let mut names_b = vec![NameState {
            scale: 1.0,
            retired: false,
            utilization: 0.90,
            spread: 0.0,
            period_draw: 0.0,
        }];
        run_period(
            &prepared,
            &mut names_b,
            &mut state_b,
            PeriodModel {
                k: 0,
                prev_date: as_of,
                pay_date: pay,
                period_smm: 0.0,
                rate_view: RateView {
                    curve: None,
                    shift: 0.0,
                },
                names: &[NamePeriod {
                    pd: 0.0,
                    recovery_rate: RecoveryFactor::Rate(0.4),
                    utilization: Some(0.90),
                    interest_addon: 0.0,
                }],
            },
        )?;
        assert!((state_b.pool_state.balances[0] - 80.0).abs() < 1e-9);
        assert!((names_b[0].utilization - 0.80).abs() < 1e-9);
        assert!((names_b[0].period_draw - 60.0).abs() < 1e-9);
        Ok(())
    }

    /// Record 08 item 6 + Independent Check #3:
    /// Reserve 40 + principal 20 (= 60) funds mandatory scheduled draw 30 first,
    /// then splits remaining 30 pro rata across default-conversion (35) and
    /// discretionary (15) => funded 21 and 9, unfunded 20, gross default 101,
    /// recovery 40.40 at 40%. Unfundable mandatory draws return an error.
    #[test]
    fn rec08_mandatory_draw_takes_strict_priority_and_errors_when_unfundable() -> Result<()> {
        let as_of = date!(2025 - 01 - 01);
        let pay = date!(2025 - 04 - 01);
        // R0: mandatory scheduled draw of 30 + principal repayment of 20 (from opening 20)
        // R1: defaulting revolver with drawn=80, commitment=150, leq=0.5 => undrawn=70, LEQ=35 at pd=1.0
        // R2: stochastic revolver with opening=10, commitment=100, utilization=0.25 => discretionary draw=15
        let (pool, tranches) = minimal_state(&[20.0, 80.0, 10.0], 40.0);
        let mut state = SimulationState::new(&pool, &tranches, as_of, as_of, 0)?;
        state.pool_state.balances = vec![20.0, 80.0, 10.0];
        let prepared = PreparedInstrumentSchedules {
            schedules: vec![
                revolver_schedule("R0-MAND", 20.0, 100.0, 0.0, 0.0, 30.0, 20.0),
                revolver_schedule("R1-LEQ", 80.0, 150.0, 0.0, 0.5, 0.0, 0.0),
                revolver_schedule("R2-DISC", 10.0, 100.0, 0.0, 0.0, 0.0, 0.0),
            ],
            as_of,
            needs_discount_curve: false,
        };
        let mut names = vec![
            NameState {
                scale: 1.0,
                retired: false,
                utilization: 0.2,
                spread: 0.0,
                period_draw: 0.0,
            },
            NameState {
                scale: 1.0,
                retired: false,
                utilization: 0.533_333_333_3,
                spread: 0.0,
                period_draw: 0.0,
            },
            NameState {
                scale: 1.0,
                retired: false,
                utilization: 0.25,
                spread: 0.0,
                period_draw: 0.0,
            },
        ];
        let flows = run_period(
            &prepared,
            &mut names,
            &mut state,
            PeriodModel {
                k: 0,
                prev_date: as_of,
                pay_date: pay,
                period_smm: 0.0,
                rate_view: RateView {
                    curve: None,
                    shift: 0.0,
                },
                names: &[
                    NamePeriod {
                        pd: 0.0,
                        recovery_rate: RecoveryFactor::Rate(0.4),
                        utilization: None,
                        interest_addon: 0.0,
                    },
                    NamePeriod {
                        pd: 1.0,
                        recovery_rate: RecoveryFactor::Rate(0.4),
                        utilization: None,
                        interest_addon: 0.0,
                    },
                    NamePeriod {
                        pd: 0.0,
                        recovery_rate: RecoveryFactor::Rate(0.4),
                        utilization: Some(0.25),
                        interest_addon: 0.0,
                    },
                ],
            },
        )?;
        // Mandatory draw 30 funded 100%; discretionary 15 funded 9; LEQ 35 funded 21.
        assert!((names[0].period_draw - 30.0).abs() < 1e-9);
        assert!((names[2].period_draw - 9.0).abs() < 1e-9);
        assert!((state.pool_state.balances[2] - 19.0).abs() < 1e-9);
        assert!((names[2].utilization - 0.19).abs() < 1e-9);
        assert!((flows.default.amount() - 101.0).abs() < 1e-6);
        assert!((flows.recovery.amount() - 40.40).abs() < 1e-6);
        assert!((state.cumulative_unfunded_draws.amount() - 20.0).abs() < 1e-6);

        // Unfundable mandatory draw (30 requested vs 10 reserve + 0 collections) errors.
        let (pool_err, tranches_err) = minimal_state(&[10.0], 10.0);
        let mut state_err = SimulationState::new(&pool_err, &tranches_err, as_of, as_of, 0)?;
        let prepared_err = PreparedInstrumentSchedules {
            schedules: vec![revolver_schedule(
                "R0-MAND", 10.0, 100.0, 0.0, 0.0, 30.0, 0.0,
            )],
            as_of,
            needs_discount_curve: false,
        };
        let mut names_err = vec![NameState {
            scale: 1.0,
            retired: false,
            utilization: 0.1,
            spread: 0.0,
            period_draw: 0.0,
        }];
        let Err(err) = run_period(
            &prepared_err,
            &mut names_err,
            &mut state_err,
            PeriodModel {
                k: 0,
                prev_date: as_of,
                pay_date: pay,
                period_smm: 0.0,
                rate_view: RateView {
                    curve: None,
                    shift: 0.0,
                },
                names: &[NamePeriod {
                    pd: 0.0,
                    recovery_rate: RecoveryFactor::Rate(0.4),
                    utilization: None,
                    interest_addon: 0.0,
                }],
            },
        ) else {
            panic!("unfundable mandatory draw must error");
        };
        assert!(
            err.to_string().contains("mandatory collateral draws"),
            "{err}"
        );
        Ok(())
    }
}
