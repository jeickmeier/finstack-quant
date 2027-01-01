//! Workout-path enumeration, exercise redemption valuation, YTW and I-spread inversion.

use super::super::ExitCandidate;
use super::super::types::YieldCompounding;
use super::super::workout_ladder::WorkoutExitKind;
use super::discounting::price_from_ytm;
use crate::bond::Bond;
use crate::bond::pricing::settlement::QuoteDateContext;
use crate::bond::pricing::tree::BondValuator;
use crate::bond::pricing::ytm_solver::{YtmPricingSpec, solve_bond_ytm};
use finstack_quant_cashflows::accrual::AccrualIndex;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// Schedule-derived inputs to exercise redemption amounts: the replayed
/// outstanding-balance path and the accrual index, built once per schedule
/// and shared by every workout candidate.
pub(crate) struct RedemptionBasis<'a> {
    schedule: &'a CashFlowSchedule,

    accrual_index: AccrualIndex,
}

impl<'a> RedemptionBasis<'a> {
    /// Replay the balance path and index accruals of `schedule`.
    ///
    /// # Arguments
    ///
    /// * `schedule` - The bond's full cashflow schedule.
    /// * `currency` - Expected native currency of the cash coupons.
    /// * `first_ex_dates` - Inclusive settlement cutoffs in cash coupon order, or empty for cum.
    ///   applied to the original cash coupon at exercise dates.
    pub(crate) fn new(
        schedule: &'a CashFlowSchedule,
        currency: finstack_quant_core::currency::Currency,
        first_ex_dates: &[Option<Date>],
    ) -> finstack_quant_core::Result<Self> {
        Ok(Self {
            schedule,

            accrual_index: AccrualIndex::build(schedule, currency, first_ex_dates)?,
        })
    }

    /// Resolve the principal struck by an exercise right and any contractual
    /// redemption that the exercise proceeds replace on the same date.
    ///
    /// Scheduled amortization and PIK are applied before exercise. At
    /// contractual maturity, however, the positive `Notional` flow is the hold
    /// alternative, so the strike is quoted on the balance immediately before
    /// that redemption and the normal redemption must be removed from the
    /// candidate cashflow path.
    pub(crate) fn exercise_principal_and_replaced_redemption(
        &self,
        exercise_date: Date,
        maturity: Date,
    ) -> finstack_quant_core::Result<(f64, f64)> {
        let after_events = self.schedule.outstanding_at_dates(&[exercise_date])?[0].amount();
        let (principal_redeemed, replaced_redemption) = if exercise_date == maturity {
            self.schedule
                .get_flows()
                .iter()
                .filter(|flow| {
                    flow.get_balance_date() == Some(exercise_date)
                        && flow.get_kind() == CFKind::Notional
                        && flow.get_amount().amount() > 0.0
                })
                .fold((0.0, 0.0), |(principal, same_day_cash), flow| {
                    (
                        principal + flow.get_amount().amount(),
                        same_day_cash
                            + if flow.get_date() == exercise_date {
                                flow.get_amount().amount()
                            } else {
                                0.0
                            },
                    )
                })
        } else {
            (0.0, 0.0)
        };
        Ok((
            (after_events + principal_redeemed).max(0.0),
            replaced_redemption,
        ))
    }

    /// Principal the contractual final redemption repays, and its price as
    /// percent of the balance outstanding immediately before it.
    fn maturity_redemption(&self, maturity: Date) -> finstack_quant_core::Result<ExitRedemption> {
        let (outstanding, _) =
            self.exercise_principal_and_replaced_redemption(maturity, maturity)?;
        let clean_amount: f64 = self
            .schedule
            .get_flows()
            .iter()
            .filter(|flow| {
                flow.get_balance_date() == Some(maturity)
                    && flow.get_kind() == CFKind::Notional
                    && flow.get_amount().amount() > 0.0
            })
            .map(|flow| flow.get_amount().amount())
            .sum();
        Ok(ExitRedemption {
            clean_amount,
            price_pct: if outstanding > 0.0 {
                clean_amount / outstanding * 100.0
            } else {
                100.0
            },
        })
    }
}

/// Clean cash one workout exit redeems, before any accrued interest.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ExitRedemption {
    /// Clean redemption in the bond's currency, make-whole premium included.
    pub(crate) clean_amount: f64,
    /// `clean_amount` as percent of the principal redeemed.
    pub(crate) price_pct: f64,
}

/// Resolve what one exercise candidate pays.
///
/// Returns the clean redemption alongside the dirty cash amount that the
/// candidate's path receives on the exercise date, which is net of any
/// contractual maturity redemption already present in the truncated flow path.
fn exercise_redemption(
    bond: &Bond,
    curves: &MarketContext,
    flows: &[(Date, Money)],
    basis: &RedemptionBasis<'_>,
    candidate: &ExitCandidate,
) -> finstack_quant_core::Result<(ExitRedemption, f64)> {
    let (outstanding, replaced_redemption) =
        basis.exercise_principal_and_replaced_redemption(candidate.date, bond.maturity)?;
    let accrued = basis.accrual_index.get_accrued(candidate.date)?.amount();
    let floor_price = outstanding * candidate.price_pct_of_par / 100.0;
    let clean_redemption = if let Some(spec) = &candidate.make_whole {
        let reference_curve = curves.get_discount(&spec.reference_curve_id)?;
        BondValuator::make_whole_call_price(
            spec,
            reference_curve.as_ref(),
            candidate.date,
            flows,
            floor_price,
            accrued,
        )?
    } else {
        floor_price
    };
    let redemption = ExitRedemption {
        clean_amount: clean_redemption,
        price_pct: if outstanding > 0.0 {
            clean_redemption / outstanding * 100.0
        } else {
            candidate.price_pct_of_par
        },
    };
    Ok((redemption, clean_redemption + accrued - replaced_redemption))
}

/// Resolve the dirty exercise-date cash amount for one workout candidate.
///
/// Issuer calls retain the deterministic make-whole term and use the same
/// reference-curve valuation as the tree pricer. Put candidates have no
/// make-whole term. The returned amount is net of any contractual maturity
/// redemption already present in the truncated flow path.
pub(crate) fn exercise_redemption_amount(
    bond: &Bond,
    curves: &MarketContext,
    flows: &[(Date, Money)],
    basis: &RedemptionBasis<'_>,
    candidate: &ExitCandidate,
) -> finstack_quant_core::Result<f64> {
    exercise_redemption(bond, curves, flows, basis, candidate).map(|(_, cash)| cash)
}

/// Enumerate call/put exit candidates for yield-to-worst analysis.
///
/// For each call or put window `[start_date, end_date]` in `bond.call_put`,
/// this function produces one `ExitCandidate` per admissible exercise date:
///
/// 1. Seed with the exact contractual `start_date` and `end_date`.
/// 2. Extend with any flow dates that fall within `[start_date, end_date]`.
/// 3. Sort and de-duplicate the resulting dates.
/// 4. Retain only dates in `[as_of, bond.maturity]`.
///
/// Returns an empty `Vec` when the bond has no `call_put` schedule.
///
/// # Arguments
///
/// * `bond`  – The bond whose `call_put` schedule is enumerated.
/// * `flows` – Holder-view cashflows used to align candidates to payment dates.
/// * `as_of` – Earliest admissible exercise date (valuation/quote date).
pub(crate) fn enumerate_exit_paths(
    bond: &Bond,
    flows: &[(Date, Money)],
    as_of: Date,
) -> Vec<ExitCandidate> {
    let Some(cp) = &bond.call_put else {
        return Vec::new();
    };

    let mut call_candidates: Vec<ExitCandidate> = Vec::new();
    let mut put_candidates: Vec<ExitCandidate> = Vec::new();

    let push_period_candidates = |candidates: &mut Vec<ExitCandidate>,
                                  option: &crate::bond::CallPut,
                                  kind: WorkoutExitKind| {
        let mut exercise_dates = vec![option.start, option.end];
        exercise_dates.extend(
            flows
                .iter()
                .map(|(date, _)| *date)
                .filter(|date| *date >= option.start && *date <= option.end),
        );
        exercise_dates.sort_unstable();
        exercise_dates.dedup();

        for exercise_date in exercise_dates {
            if exercise_date >= as_of && exercise_date <= bond.maturity {
                candidates.push(ExitCandidate {
                    kind,
                    date: exercise_date,
                    price_pct_of_par: option.price_pct_of_par,
                    make_whole: if kind == WorkoutExitKind::Call {
                        option.make_whole.clone()
                    } else {
                        None
                    },
                });
            }
        }
    };

    for c in &cp.calls {
        push_period_candidates(&mut call_candidates, c, WorkoutExitKind::Call);
    }
    for p in &cp.puts {
        push_period_candidates(&mut put_candidates, p, WorkoutExitKind::Put);
    }

    // Adjacent call windows can share boundary dates while carrying different
    // make-whole terms or reference curves. Retain every contractual call
    // candidate so each consumer can evaluate the realized redemption and
    // select the issuer-cheapest path. For puts, the holder exercises the
    // highest fixed strike, so same-date candidates can be collapsed here.
    call_candidates.sort_by(|left, right| {
        left.date
            .cmp(&right.date)
            .then_with(|| left.price_pct_of_par.total_cmp(&right.price_pct_of_par))
    });
    put_candidates.sort_by(|left, right| {
        left.date
            .cmp(&right.date)
            .then_with(|| right.price_pct_of_par.total_cmp(&left.price_pct_of_par))
    });
    put_candidates.dedup_by_key(|candidate| candidate.date);
    call_candidates.extend(put_candidates);

    call_candidates
}

/// One admissible exit and the holder cashflows received if it is taken.
#[derive(Debug, Clone)]
pub(crate) struct WorkoutCandidatePath {
    /// The exit: its kind, date and contractual terms.
    pub(crate) exit: ExitCandidate,
    /// What the exit redeems.
    pub(crate) redemption: ExitRedemption,
    /// Holder cashflows up to and including the exit.
    pub(crate) flows: Vec<(Date, Money)>,
}

/// Build every exercise and rolled-maturity cashflow path from one quote-date
/// entitlement set.
pub(crate) fn workout_cashflow_paths(
    bond: &Bond,
    curves: &MarketContext,
    flows: &[(Date, Money)],
    quote_date: Date,
    schedule: &CashFlowSchedule,
) -> finstack_quant_core::Result<Vec<WorkoutCandidatePath>> {
    let has_quote_date_exercise = bond.call_put.as_ref().is_some_and(|option_schedule| {
        option_schedule
            .calls
            .iter()
            .chain(&option_schedule.puts)
            .any(|option| option.start <= quote_date && quote_date <= option.end)
    });
    let inclusive_flows;
    let path_flows = if has_quote_date_exercise {
        // Contractual holder cash on a live exercise date is paid before the
        // exercise decision. Rebuild from the materialized schedule so a
        // no-lag quote does not lose a same-day coupon at the usual strict
        // settlement boundary.
        inclusive_flows =
            bond.pricing_dated_cashflows_from_schedule_inclusive(schedule, quote_date, quote_date)?;
        inclusive_flows.as_slice()
    } else {
        flows
    };
    let mut candidates = enumerate_exit_paths(bond, path_flows, quote_date);

    // Contractual maturity can precede its business-day-adjusted final payment.
    // The held path must retain that rolled cash rather than truncating it at
    // the unadjusted maturity date.
    let maturity_candidate = path_flows
        .iter()
        .map(|(date, _)| *date)
        .max()
        .map_or(bond.maturity, |last| last.max(bond.maturity));
    candidates.push(ExitCandidate {
        kind: WorkoutExitKind::Maturity,
        date: maturity_candidate,
        price_pct_of_par: 0.0,
        make_whole: None,
    });

    let basis = RedemptionBasis::new(
        schedule,
        bond.notional.currency(),
        &bond.first_ex_dates(schedule)?,
    )?;
    let mut paths = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let mut path: Vec<(Date, Money)> = path_flows
            .iter()
            .copied()
            .filter(|(date, _)| {
                (*date > quote_date || (has_quote_date_exercise && *date == quote_date))
                    && *date <= candidate.date
            })
            .collect();
        let (redemption, exit_cash) = if candidate.kind == WorkoutExitKind::Maturity {
            // The contractual redemption is already in the truncated flows.
            (basis.maturity_redemption(bond.maturity)?, 0.0)
        } else if candidate.price_pct_of_par > 0.0 {
            exercise_redemption(bond, curves, path_flows, &basis, &candidate)?
        } else {
            let nothing = ExitRedemption {
                clean_amount: 0.0,
                price_pct: 0.0,
            };
            (nothing, 0.0)
        };
        path.push((
            candidate.date,
            Money::from_model_value(exit_cash, bond.notional.currency())?,
        ));
        paths.push(WorkoutCandidatePath {
            exit: candidate,
            redemption,
            flows: path,
        });
    }

    Ok(paths)
}

/// Price a workout path while retaining holder cash paid on the exercise date.
pub(super) fn price_workout_path_from_yield(
    bond: &Bond,
    path: &[(Date, Money)],
    quote_date: Date,
    ytw: f64,
) -> finstack_quant_core::Result<f64> {
    let immediate_cash = path
        .iter()
        .filter(|(date, _)| *date == quote_date)
        .map(|(_, amount)| amount.amount())
        .sum::<f64>();
    Ok(immediate_cash + price_from_ytm(bond, path, quote_date, ytw)?)
}

/// Outcome of solving a single workout exit path's yield (VALUATIONS-BONDS-11 §4).
///
/// Replaces IEEE `±f64::INFINITY` sentinels with explicit typed states.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum WorkoutExitYield {
    /// Finite Street yield equating the path's cashflows to the target dirty price.
    Finite(f64),
    /// Immediate-only exit on the quote date paying strictly less than target dirty price.
    /// Dominates every finite exit as a worst-loss path in the workout ladder; has no finite yield.
    ImmediateBelowTarget,
    /// Immediate cash at or above the target dirty price; has no finite yield and does not
    /// lower the minimum finite yield supplied by another exit.
    ImmediateAtOrAboveTarget,
}

impl WorkoutExitYield {
    /// Return the finite yield when available.
    #[must_use]
    pub(crate) const fn finite(self) -> Option<f64> {
        match self {
            Self::Finite(y) if y.is_finite() => Some(y),
            Self::Finite(_) | Self::ImmediateBelowTarget | Self::ImmediateAtOrAboveTarget => None,
        }
    }

    /// Strict "worse than" ordering for issuer-controlled YTW selection:
    /// `ImmediateBelowTarget < Finite(y1) < Finite(y2) < ImmediateAtOrAboveTarget`.
    #[must_use]
    pub(crate) fn is_strictly_worse_than(self, other: Self) -> bool {
        match (self, other) {
            (Self::ImmediateBelowTarget, Self::ImmediateBelowTarget)
            | (_, Self::ImmediateBelowTarget)
            | (Self::ImmediateAtOrAboveTarget, _) => false,
            (Self::ImmediateBelowTarget, _) | (Self::Finite(_), Self::ImmediateAtOrAboveTarget) => {
                true
            }
            (Self::Finite(a), Self::Finite(b)) => a < b,
        }
    }
}

/// Solve one workout path after separating non-discountable quote-date cash.
fn solve_workout_path_yield(
    bond: &Bond,
    path: &[(Date, Money)],
    quote_date: Date,
    dirty_price_target: Money,
) -> finstack_quant_core::Result<WorkoutExitYield> {
    let immediate_cash = path
        .iter()
        .filter(|(date, _)| *date == quote_date)
        .map(|(_, amount)| amount.amount())
        .sum::<f64>();
    let future_flows: Vec<_> = path
        .iter()
        .copied()
        .filter(|(date, _)| *date > quote_date)
        .collect();
    let target = dirty_price_target.amount();
    let residual_target = target - immediate_cash;
    let tolerance = 1e-12 * target.abs().max(immediate_cash.abs()).max(1.0);

    if future_flows.is_empty() {
        return Ok(if immediate_cash < target - tolerance {
            WorkoutExitYield::ImmediateBelowTarget
        } else {
            WorkoutExitYield::ImmediateAtOrAboveTarget
        });
    }
    if residual_target <= tolerance {
        return Ok(WorkoutExitYield::ImmediateAtOrAboveTarget);
    }

    let coupon_rate = bond.cashflow_spec.plain_fixed_rate()?.unwrap_or(0.0);
    let y = solve_bond_ytm(
        bond,
        &future_flows,
        quote_date,
        Money::from_model_value(residual_target, dirty_price_target.currency())?,
        YtmPricingSpec {
            day_count: bond.cashflow_spec.day_count(),
            notional: bond.notional,
            coupon_rate,
            compounding: YieldCompounding::Street,
            frequency: bond.cashflow_spec.frequency(),
        },
    )?;
    if !y.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "workout path yield must be finite, got {y}"
        )));
    }
    Ok(WorkoutExitYield::Finite(y))
}

/// One workout path with the yield outcome that equates it to the target price.
#[derive(Debug, Clone)]
pub(crate) struct SolvedWorkoutExit {
    /// The exit and its cashflow path.
    pub(crate) path: WorkoutCandidatePath,
    /// Typed Street yield outcome of the path (never an IEEE infinity sentinel).
    pub(crate) yield_rate: WorkoutExitYield,
}

/// Solve every call/put/maturity exit for one flow set and pick the worst.
///
/// This is the single walk behind yield-to-worst and the workout ladder. The
/// second value is the index of the worst exit: the first strict minimum in
/// walk order, or `None` when every exit is [`WorkoutExitYield::ImmediateAtOrAboveTarget`].
///
/// # Arguments
///
/// * `bond` - The bond whose exits are solved, return floor already lowered.
/// * `curves` - Market context supplying any make-whole reference curves.
/// * `flows` - Holder-view cashflows (coupons + principal).
/// * `as_of` - Quote date every path is timed from.
/// * `dirty_price_target` - Dirty price each path is solved to.
/// * `schedule` - Full cashflow schedule used for outstanding principal and
///   same-day maturity-redemption replacement.
pub(crate) fn solve_workout_exits(
    bond: &Bond,
    curves: &MarketContext,
    flows: &[(Date, Money)],
    as_of: Date,
    dirty_price_target: Money,
    schedule: &CashFlowSchedule,
) -> finstack_quant_core::Result<(Vec<SolvedWorkoutExit>, Option<usize>)> {
    let mut best_yield = WorkoutExitYield::ImmediateAtOrAboveTarget;
    let mut worst = None;
    let mut exits = Vec::new();
    for path in workout_cashflow_paths(bond, curves, flows, as_of, schedule)? {
        let yield_rate = solve_workout_path_yield(bond, &path.flows, as_of, dirty_price_target)?;
        // Retain puts in the ladder, but exclude voluntary holder puts from
        // issuer yield-to-worst (VALUATIONS-BONDS-11).
        if path.exit.kind != WorkoutExitKind::Put && yield_rate.is_strictly_worse_than(best_yield) {
            best_yield = yield_rate;
            worst = Some(exits.len());
        }
        exits.push(SolvedWorkoutExit { path, yield_rate });
    }
    Ok((exits, worst))
}

/// Return all issuer-controlled (non-Put) exit indices that attain the exact
/// minimum finite yield, preserving walk order (VALUATIONS-BONDS-11).
pub(crate) fn co_minimizing_worst_indices(exits: &[SolvedWorkoutExit]) -> Vec<usize> {
    let Some(min_yield) = exits
        .iter()
        .filter(|e| e.path.exit.kind != WorkoutExitKind::Put)
        .filter_map(|e| e.yield_rate.finite())
        .min_by(f64::total_cmp)
    else {
        return Vec::new();
    };
    exits
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            e.path.exit.kind != WorkoutExitKind::Put
                && e.yield_rate
                    .finite()
                    .is_some_and(|y| y.total_cmp(&min_yield).is_eq())
        })
        .map(|(i, _)| i)
        .collect()
}

/// Solve yield-to-worst over all call/put/maturity candidates for a given flow set.
///
/// Returns the worst (minimum) finite yield and the corresponding truncated cashflow path.
///
/// # Call/Put Redemption Convention
///
/// Call/put redemption prices are dirty street redemption amounts:
/// `outstanding_principal × (price_pct_of_par / 100) + accrued_interest(exercise_date)`,
/// where `outstanding_principal` is the remaining principal at the exercise date after
/// any amortization. This correctly handles amortizing callable bonds and is consistent
/// with the tree-based OAS pricing.
///
/// # Arguments
///
/// * `bond` - The bond to calculate YTW for
/// * `curves` - Market context supplying any make-whole reference curves.
/// * `flows` - Holder-view cashflows (coupons + principal)
/// * `as_of` - Valuation/quote date
/// * `dirty_price_target` - Target dirty price to match
/// * `schedule` - Full cashflow schedule used for canonical outstanding
///   principal and same-day maturity-redemption replacement.
pub(crate) fn solve_ytw_from_flows(
    bond: &Bond,
    curves: &MarketContext,
    flows: &[(Date, Money)],
    as_of: Date,
    dirty_price_target: Money,
    schedule: &CashFlowSchedule,
) -> finstack_quant_core::Result<(f64, Vec<(Date, Money)>)> {
    let (mut exits, worst) =
        solve_workout_exits(bond, curves, flows, as_of, dirty_price_target, schedule)?;
    let Some(index) = worst else {
        return Err(finstack_quant_core::Error::Validation(format!(
            "ytw for bond '{}' has no admissible workout exit (must be finite)",
            bond.id.as_str()
        )));
    };
    let exit = exits.swap_remove(index);
    match exit.yield_rate {
        WorkoutExitYield::Finite(y) => Ok((y, exit.path.flows)),
        WorkoutExitYield::ImmediateBelowTarget | WorkoutExitYield::ImmediateAtOrAboveTarget => {
            Err(finstack_quant_core::Error::Validation(format!(
                "ytw for bond '{}' must be finite: worst exit on {} has no future cashflows",
                bond.id.as_str(),
                exit.path.exit.date
            )))
        }
    }
}

/// Convert a Street yield-to-worst quote into settlement dirty price.
///
/// Every admissible issuer call and rolled-maturity path (excluding voluntary
/// holder puts per VALUATIONS-BONDS-11) is priced at `ytw`. Because each path
/// yield decreases monotonically as dirty price increases, the inverse of
/// `YTW(P) = min_i yield_i(P)` is the minimum path price at the target yield.
/// Return-floor protection is first lowered into its effective call schedule,
/// and make-whole calls use their deterministic reference-curve redemption.
/// The solved dirty price is verified by forward workout-ladder reproduction
/// (`|YTW(P) - ytw| <= tol`).
///
/// # Arguments
///
/// * `bond` - Callable or puttable bond whose cashflow schedule and exercise
///   candidates define the yield-to-worst paths.
/// * `market` - Market context supplying schedule inputs and any make-whole
///   reference curves.
/// * `as_of` - Valuation or trade date; settlement and coupon entitlement are
///   derived from the bond's quote convention.
/// * `ytw` - Annual Street-compounded yield to worst as a decimal.
///
/// # Returns
///
/// Settlement-date dirty price in the bond's notional currency.
///
/// # Errors
///
/// Returns an error when `ytw` is non-finite, required curves or schedules are
/// unavailable, return-floor lowering fails, or a path cannot be priced under
/// the bond's Street yield convention.
pub fn price_from_ytw(
    bond: &Bond,
    market: &MarketContext,
    as_of: Date,
    ytw: f64,
) -> finstack_quant_core::Result<f64> {
    if !ytw.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "yield to worst must be finite, got {ytw}"
        )));
    }

    let effective_bond = bond.effective_for_pricing(market, as_of)?;
    let quote_ctx = QuoteDateContext::new(&effective_bond, market, as_of)?;
    let flows = quote_ctx.entitled_flows(&effective_bond, market, as_of)?;
    let schedule = effective_bond.full_cashflow_schedule(market, as_of)?;
    let paths = workout_cashflow_paths(
        &effective_bond,
        market,
        &flows,
        quote_ctx.quote_date,
        &schedule,
    )?;

    let mut best_price: Option<f64> = None;
    for path in paths {
        // Match `solve_workout_exits`: voluntary holder puts are excluded from
        // issuer yield-to-worst (VALUATIONS-BONDS-11).
        if path.exit.kind == WorkoutExitKind::Put {
            continue;
        }
        let price =
            price_workout_path_from_yield(&effective_bond, &path.flows, quote_ctx.quote_date, ytw)?;
        best_price = Some(best_price.map_or(price, |current| current.min(price)));
    }
    let price = best_price.ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "yield-to-worst inversion produced no workout paths".to_string(),
        )
    })?;
    if !price.is_finite() || price <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "yield-to-worst inversion produced non-positive dirty price {price}"
        )));
    }
    // Forward-ladder reproduction gate (VALUATIONS-BONDS-11 §5): verify that
    // the returned dirty price reproduces `ytw` on the forward YTW ladder.
    let dirty_money = Money::from_model_value(price, effective_bond.notional.currency())?;
    let (reproduced_ytw, _) = solve_ytw_from_flows(
        &effective_bond,
        market,
        &flows,
        quote_ctx.quote_date,
        dirty_money,
        &schedule,
    )?;
    let ytw_tol = 1e-8 * ytw.abs().max(1.0);
    if !reproduced_ytw.is_finite() || (reproduced_ytw - ytw).abs() > ytw_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "price_from_ytw failed forward workout reproduction: target={ytw}, \
             reproduced={reproduced_ytw}, dirty_price={price}"
        )));
    }
    Ok(price)
}

/// Convert an I-spread quote on an explicitly identified fixed workout path
/// into settlement dirty price with forward reproduction check
/// (VALUATIONS-BONDS-11 §6 & VALUATIONS-BONDS-12 §6).
pub(crate) fn price_from_i_spread_on_path(
    bond: &Bond,
    curves: &MarketContext,
    quote_date: Date,
    path_flows: &[(Date, Money)],
    horizon: Date,
    i_spread: f64,
) -> finstack_quant_core::Result<f64> {
    use super::super::curve_par_rate;
    if !i_spread.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "I-spread must be finite, got {i_spread}"
        )));
    }
    let disc = curves.get_discount(&bond.discount_curve_id)?;
    let par = curve_par_rate(bond, disc.as_ref(), quote_date, horizon)?;
    let target_yield = i_spread + par;
    let price = price_workout_path_from_yield(bond, path_flows, quote_date, target_yield)?;
    if !price.is_finite() || price <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "fixed-path I-spread inversion produced non-positive dirty price {price}"
        )));
    }
    let dirty_money = Money::from_model_value(price, bond.notional.currency())?;
    let reproduced = solve_workout_path_yield(bond, path_flows, quote_date, dirty_money)?;
    let Some(reproduced_yield) = reproduced.finite() else {
        return Err(finstack_quant_core::Error::Validation(
            "fixed-path I-spread inversion failed forward yield reproduction".to_string(),
        ));
    };
    let spread_tol = 1e-8 * i_spread.abs().max(1.0);
    if ((reproduced_yield - par) - i_spread).abs() > spread_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "fixed-path I-spread inversion failed residual gate: target={i_spread}, reproduced={}",
            reproduced_yield - par
        )));
    }
    Ok(price)
}

/// Convert an I-spread quote into settlement dirty price.
///
/// The inverse of `ISpreadCalculator`: for a bullet the price is the Street
/// YTM price at `i_spread + par(quote_date → maturity)`. For a bond with
/// exercise rights every issuer-admissible workout path `k` (excluding
/// voluntary holder puts) is priced at `i_spread + par(quote_date → T_k)` and
/// verified for strict forward self-consistency (`ytw(P)` selects path `k` and
/// reproduces `i_spread` within tolerance); when no path is self-consistent, an
/// explicit validation error is returned (no non-reproducing lowest-price
/// fallback per VALUATIONS-BONDS-11 §6).
///
/// # Arguments
///
/// * `bond` - Bond whose schedule, exercise rights and conventions define the
///   yield paths and the proxy swap leg.
/// * `curves` - Market context with the bond's discount curve.
/// * `as_of` - Valuation date; settlement and coupon entitlement follow the
///   bond's quote convention.
/// * `i_spread` - I-spread as a decimal (e.g. `0.015` for 150 bp).
pub(crate) fn price_from_i_spread(
    bond: &Bond,
    curves: &MarketContext,
    as_of: Date,
    i_spread: f64,
) -> finstack_quant_core::Result<f64> {
    if !i_spread.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "I-spread must be finite, got {i_spread}"
        )));
    }
    let effective_bond = bond.effective_for_pricing(curves, as_of)?;
    let quote_ctx = QuoteDateContext::new(bond, curves, as_of)?;
    let flows = quote_ctx.entitled_flows(bond, curves, as_of)?;
    let quote_date = quote_ctx.quote_date;
    if !effective_bond
        .call_put
        .as_ref()
        .is_some_and(|cp| cp.has_options())
    {
        return price_from_i_spread_on_path(
            bond,
            curves,
            quote_date,
            &flows,
            bond.maturity,
            i_spread,
        );
    }

    let disc = curves.get_discount(&bond.discount_curve_id)?;
    let schedule = effective_bond.full_cashflow_schedule(curves, as_of)?;
    let paths = workout_cashflow_paths(&effective_bond, curves, &flows, quote_date, &schedule)?;
    let mut candidates = Vec::with_capacity(paths.len());
    for path in paths {
        if path.exit.kind == WorkoutExitKind::Put {
            continue;
        }
        let horizon = path.flows.last().map_or(bond.maturity, |(date, _)| *date);
        let par = super::super::curve_par_rate(bond, disc.as_ref(), quote_date, horizon)?;
        let price = price_workout_path_from_yield(
            &effective_bond,
            &path.flows,
            quote_date,
            i_spread + par,
        )?;
        candidates.push((price, horizon, par));
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let spread_tol = 1e-8 * i_spread.abs().max(1.0);
    for &(price, horizon, par) in &candidates {
        if !price.is_finite() || price <= 0.0 {
            continue;
        }
        let Ok((reproduced_ytw, workout)) = solve_ytw_from_flows(
            &effective_bond,
            curves,
            &flows,
            quote_date,
            Money::from_model_value(price, bond.notional.currency())?,
            &schedule,
        ) else {
            continue;
        };
        if workout.last().map(|(date, _)| *date) == Some(horizon)
            && ((reproduced_ytw - par) - i_spread).abs() <= spread_tol
        {
            return Ok(price);
        }
    }
    Err(finstack_quant_core::Error::Validation(
        "I-spread inversion has no self-consistent fixed workout path".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    #[test]
    fn co_minimizing_worst_indices_excludes_puts_and_preserves_exact_ties() {
        let make = |kind: WorkoutExitKind, d: Date, yield_rate: f64| SolvedWorkoutExit {
            path: WorkoutCandidatePath {
                exit: ExitCandidate {
                    kind,
                    date: d,
                    price_pct_of_par: 100.0,
                    make_whole: None,
                },
                redemption: ExitRedemption {
                    clean_amount: 100.0,
                    price_pct: 100.0,
                },
                flows: vec![(d, Money::from((100_i64, Currency::USD)))],
            },
            yield_rate: WorkoutExitYield::Finite(yield_rate),
        };
        let exits = vec![
            make(WorkoutExitKind::Put, date!(2026 - 01 - 01), 0.01),
            make(WorkoutExitKind::Call, date!(2027 - 01 - 01), 0.04),
            make(WorkoutExitKind::Call, date!(2028 - 01 - 01), 0.05),
            make(WorkoutExitKind::Maturity, date!(2029 - 01 - 01), 0.04),
        ];
        assert_eq!(co_minimizing_worst_indices(&exits), vec![1, 3]);
        assert!(
            co_minimizing_worst_indices(&[make(
                WorkoutExitKind::Call,
                date!(2026 - 01 - 01),
                f64::INFINITY
            )])
            .is_empty()
        );
    }

    #[test]
    fn workout_dirty_target_accepts_positive_dirty_quote_and_rejects_nonpositive() {
        let as_of = date!(2025 - 01 - 01);
        let mut bond = Bond::example_callable().expect("callable");
        bond.issue_date = as_of;
        let market = MarketContext::new();
        let quote_ctx = QuoteDateContext::new(&bond, &market, as_of).expect("quote ctx");

        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = None;
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_dirty_price_currency = Some(1_012_345.0);
        let dirty = crate::bond::pricing::quote_conversions::workout_dirty_target(
            &bond,
            &market,
            as_of,
            &quote_ctx,
            || panic!("model PV must not be called when dirty quote is supplied"),
        )
        .expect("dirty target");
        assert_eq!(dirty, 1_012_345.0);

        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_dirty_price_currency = Some(0.0);
        assert!(
            crate::bond::pricing::quote_conversions::workout_dirty_target(
                &bond,
                &market,
                as_of,
                &quote_ctx,
                || Ok(1.0),
            )
            .is_err()
        );
    }
}
