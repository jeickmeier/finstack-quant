//! MOIC (money-on-invested-capital) metrics: to-maturity and to-worst-exit.
//!
//! MOIC is the total investor return as a multiple of the invested capital:
//!
//! ```text
//! MOIC = Σ(positive cashflows received after issue) / V0
//! ```
//!
//! where `V0` is the cost basis (invested capital) derived from the bond's
//! [`IssuePrice`]: par notional by default, or an explicit amount / OID percentage.
//!
//! # Floor scope (important)
//!
//! The return floor is **call-protection only**: it bounds the realized return
//! on EARLY (issuer-called) redemptions, NOT the held-to-maturity path (see
//! `lower_return_floor` in `bond/pricing/return_floor.rs`). The to-worst metric
//! takes the minimum over **issuer-admissible** exits — every early-call path
//! AND the unfloored held-to-maturity path (excluding voluntary holder puts per
//! VALUATIONS-BONDS-20 §5) — so it is **not** bounded below by the floor
//! target. When the bond's natural maturity return is below the target, the
//! maturity path is the worst case and the metric reflects that. The floor's
//! guarantee (every early-call path meets the target) is verified separately by
//! the dated redemption tests in `bond/pricing/tests/return_floor.rs`
//! (`moic_floor_holds_on_every_early_call_path_across_rate_scenarios`,
//! `xirr_floor_holds_on_every_early_call_path`,
//! `moic_first_call_includes_one_day_of_accrual`).

use crate::bond::Bond;
use crate::bond::IssuePrice;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Resolve the cost basis `(issue_date, V0)` from the bond.
///
/// `V0` (invested capital) uses the bond's `return_floor.issue_price` when
/// present, otherwise par notional. The anchor date is always `bond.issue_date`
/// (issuer-side convention). `V0` is resolved via the shared
/// [`IssuePrice::resolve`] (the same resolver the floor lowering uses) so the
/// metric and the floor cannot drift.
///
/// # Errors
///
/// Returns `Error::Validation` if an [`IssuePrice::Amount`] currency does not
/// match the bond's notional currency, or if the resolved `V0` is not strictly
/// positive.
/// Resolve an explicit [`IssuePrice`] cost basis `(issue_date, V0)` for `bond`.
///
/// # Errors
///
/// Returns `Error::Validation` if an [`IssuePrice::Amount`] currency does not
/// match the bond's notional currency, or if the resolved `V0` is non-finite
/// or not strictly positive.
pub(crate) fn cost_basis_for_issue_price(
    bond: &Bond,
    issue_price: IssuePrice,
) -> finstack_quant_core::Result<(finstack_quant_core::dates::Date, f64)> {
    let v0 = issue_price.resolve(bond.notional)?;
    if !v0.is_finite() || v0 <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "return floor metrics require a finite positive issue price, got {v0}"
        )));
    }
    Ok((bond.issue_date, v0))
}

/// Resolve the required explicit original issue investment binding for MOIC
/// metrics (VALUATIONS-BONDS-20 §1).
///
/// Rejects omitted `bond.issue_price` (never defaults to `IssuePrice::Par` and
/// never silently borrows `return_floor.issue_price`) and rejects any conflict
/// with an attached `return_floor.issue_price`.
fn require_bond_issue_cost_basis(
    bond: &Bond,
) -> finstack_quant_core::Result<(finstack_quant_core::dates::Date, f64)> {
    let explicit = bond.issue_price.ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "MOIC for bond '{}' requires an explicit issue_price binding on Bond \
             (VALUATIONS-BONDS-20 §1; implicit par and return_floor borrowing are not permitted)",
            bond.id.as_str()
        ))
    })?;
    resolve_explicit_cost_basis(bond, explicit)
}

/// Extract covered settled cash receipts from `bond.settled_history` for MOIC
/// metrics (VALUATIONS-BONDS-20 §2).
///
/// At or before issuance (`as_of <= bond.issue_date`), no historical settled
/// period exists and an empty ledger is returned. On seasoned dates
/// (`as_of > bond.issue_date`), an explicit `settled_history` covering through
/// at least `as_of` is required; past receipts are never reconstructed from
/// live schedule projections.
fn require_moic_settled_history(
    bond: &Bond,
    as_of: finstack_quant_core::dates::Date,
) -> finstack_quant_core::Result<
    Vec<(
        finstack_quant_core::dates::Date,
        finstack_quant_core::money::Money,
    )>,
> {
    if as_of <= bond.issue_date {
        return Ok(Vec::new());
    }
    let history = bond.settled_history.as_ref().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "seasoned MOIC for bond '{}' at {as_of} (> issue_date {}) requires an explicit \
             covered settled_history ledger (VALUATIONS-BONDS-20 §2)",
            bond.id.as_str(),
            bond.issue_date
        ))
    })?;
    if history.through_date < as_of {
        return Err(finstack_quant_core::Error::Validation(format!(
            "MOIC settled_history on bond '{}' covers through {}, which precedes as_of {as_of}",
            bond.id.as_str(),
            history.through_date
        )));
    }
    let mut entries = Vec::with_capacity(history.flows.len());
    for entry in &history.flows {
        if entry.amount.currency() != bond.notional.currency() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "settled history currency ({}) does not match bond notional currency ({})",
                entry.amount.currency(),
                bond.notional.currency()
            )));
        }
        if entry.date <= as_of {
            entries.push((entry.date, entry.amount));
        }
    }
    Ok(entries)
}

/// Resolve an explicit issue investment binding, rejecting conflicts with an
/// attached return floor's issue price (VALUATIONS-BONDS-20 §1).
fn resolve_explicit_cost_basis(
    bond: &Bond,
    explicit_issue_price: IssuePrice,
) -> finstack_quant_core::Result<(finstack_quant_core::dates::Date, f64)> {
    let (issue_date, v0) = cost_basis_for_issue_price(bond, explicit_issue_price)?;
    if let Some(floor) = &bond.return_floor {
        let floor_v0 = floor.issue_price.resolve(bond.notional)?;
        if (v0 - floor_v0).abs() > 1e-9 * v0.abs().max(floor_v0.abs()).max(1.0) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "explicit issue investment ({v0}) conflicts with return_floor.issue_price ({floor_v0}) \
                 for bond '{}'",
                bond.id.as_str()
            )));
        }
    }
    Ok((issue_date, v0))
}

/// Combine an authoritative covered settled ledger (`date <= as_of`) with
/// future scheduled/projected holder cashflows (`date > as_of`)
/// (VALUATIONS-BONDS-20 §2).
///
/// Requires `settled_history` to be supplied when `as_of > bond.issue_date` so
/// past settled receipts are never reconstructed from live schedule forecasts.
fn lifetime_dated_cashflows_with_history(
    bond: &Bond,
    curves: &finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
    settled_history: Option<
        &[(
            finstack_quant_core::dates::Date,
            finstack_quant_core::money::Money,
        )],
    >,
) -> finstack_quant_core::Result<
    Vec<(
        finstack_quant_core::dates::Date,
        finstack_quant_core::money::Money,
    )>,
> {
    if as_of > bond.issue_date && settled_history.is_none() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "seasoned MOIC for bond '{}' at {as_of} (> issue_date {}) requires covered \
             settled_history (VALUATIONS-BONDS-20 §2)",
            bond.id.as_str(),
            bond.issue_date
        )));
    }
    let schedule = bond.full_cashflow_schedule(curves, as_of)?;
    let mut flows = Vec::new();
    if let Some(history) = settled_history {
        for &(date, amount) in history {
            if amount.currency() != bond.notional.currency() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "settled history currency ({}) does not match bond notional currency ({})",
                    amount.currency(),
                    bond.notional.currency()
                )));
            }
            if date <= as_of {
                flows.push((date, amount));
            }
        }
    }
    for cf in schedule.into_flows() {
        if !Bond::is_holder_cashflow(&cf) {
            continue;
        }
        if cf.get_date() <= as_of {
            continue;
        }
        flows.push((cf.get_date(), cf.get_amount()));
    }
    flows.sort_by_key(|(date, _)| *date);
    Ok(flows)
}

/// Compute held-to-maturity MOIC with an explicit issue investment binding and
/// optional frozen covered settled receipt ledger (VALUATIONS-BONDS-20 §1–§3).
///
/// # Arguments
///
/// * `bond` - Bond whose contractual schedule supplies future holder flows.
/// * `curves` - Market context for future floating projections.
/// * `as_of` - Valuation date separating frozen settled history (`<= as_of`)
///   from projected future cashflows (`> as_of`).
/// * `issue_price` - Explicit original issue investment binding (must agree
///   with `bond.return_floor.issue_price` when a return floor is attached).
/// * `settled_history` - Optional authoritative settled receipts on or before
///   `as_of`; when supplied, past receipts are never reconstructed from live
///   schedule projections.
///
/// # Errors
///
/// Returns a validation error on invalid or conflicting issue price, currency
/// mismatch in `settled_history`, or schedule failure.
pub fn moic_with_issue_basis(
    bond: &Bond,
    curves: &finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
    issue_price: IssuePrice,
    settled_history: Option<
        &[(
            finstack_quant_core::dates::Date,
            finstack_quant_core::money::Money,
        )],
    >,
) -> finstack_quant_core::Result<f64> {
    let (t0, v0) = resolve_explicit_cost_basis(bond, issue_price)?;
    let flows = lifetime_dated_cashflows_with_history(bond, curves, as_of, settled_history)?;
    Ok(held_to_maturity_moic(&flows, t0, v0))
}

/// Compute issuer-controlled worst-exit MOIC with an explicit issue investment
/// binding and optional frozen covered settled receipt ledger
/// (VALUATIONS-BONDS-20 §1–§5).
///
/// # Arguments
///
/// * `bond` - Bond whose contractual schedule and issuer calls define exits.
/// * `curves` - Market context for projections and make-whole references.
/// * `as_of` - Valuation date separating frozen settled history (`<= as_of`)
///   from future cashflows (`> as_of`).
/// * `issue_price` - Explicit original issue investment binding (must agree
///   with `bond.return_floor.issue_price` when a return floor is attached).
/// * `settled_history` - Optional authoritative settled receipts on or before
///   `as_of`.
///
/// # Errors
///
/// Returns a validation error on invalid or conflicting issue price, currency
/// mismatch in `settled_history`, or schedule/exit failure.
pub fn moic_to_worst_with_issue_basis(
    bond: &Bond,
    curves: &finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
    issue_price: IssuePrice,
    settled_history: Option<
        &[(
            finstack_quant_core::dates::Date,
            finstack_quant_core::money::Money,
        )],
    >,
) -> finstack_quant_core::Result<f64> {
    let (t0, v0) = resolve_explicit_cost_basis(bond, issue_price)?;
    let eff = bond.effective_for_pricing(curves, as_of)?;
    let flows = lifetime_dated_cashflows_with_history(&eff, curves, as_of, settled_history)?;
    let schedule = eff.full_cashflow_schedule(curves, as_of)?;
    let basis = crate::bond::pricing::quote_conversions::RedemptionBasis::new(
        &schedule,
        eff.notional.currency(),
        &eff.first_ex_dates(&schedule)?,
    )?;
    let mut worst = held_to_maturity_moic(&flows, t0, v0);
    for cand in crate::bond::pricing::quote_conversions::enumerate_exit_paths(&eff, &flows, as_of)
        .into_iter()
        .filter(|cand| cand.kind != crate::bond::pricing::quote_conversions::WorkoutExitKind::Put)
    {
        let redemption = crate::bond::pricing::quote_conversions::exercise_redemption_amount(
            &eff, curves, &flows, &basis, &cand,
        )?;
        let coupons: f64 = flows
            .iter()
            .filter(|(d, _)| *d > t0 && *d <= cand.date)
            .map(|(_, m)| m.amount())
            .sum();
        worst = worst.min((coupons + redemption) / v0);
    }
    Ok(worst)
}

/// Held-to-maturity money multiple: signed net holder cashflows strictly
/// after the cost-basis date `t0`, divided by `v0` (VALUATIONS-BONDS-20).
fn held_to_maturity_moic(
    flows: &[(
        finstack_quant_core::dates::Date,
        finstack_quant_core::money::Money,
    )],
    t0: finstack_quant_core::dates::Date,
    v0: f64,
) -> f64 {
    flows
        .iter()
        .filter(|(d, _)| *d > t0)
        .map(|(_, m)| m.amount())
        .sum::<f64>()
        / v0
}

/// Inputs of the to-worst multiple: the cost basis, the effective bond's
/// lifetime holder flows and every early-exit candidate with its redemption
/// amount.
struct ExitPaths {
    /// Cost-basis anchor date (the issue date).
    t0: finstack_quant_core::dates::Date,
    /// Invested capital `V0` in currency.
    v0: f64,
    /// Lifetime holder cashflows of the effective (floor-lowered) bond.
    flows: Vec<(
        finstack_quant_core::dates::Date,
        finstack_quant_core::money::Money,
    )>,
    /// Each call/put exit date with its redemption amount (clean price plus
    /// accrued, in currency).
    exits: Vec<(finstack_quant_core::dates::Date, f64)>,
}

/// Enumerate the held-to-maturity flows and every call/put exit of the
/// context's bond, with any return floor lowered into its call schedule.
///
/// # Errors
///
/// Returns an error if the instrument is not a `Bond`, the cost basis is
/// invalid, the effective bond cannot be derived, or cashflow generation or
/// redemption resolution fails.
fn exit_paths(ctx: &MetricContext) -> finstack_quant_core::Result<ExitPaths> {
    let bond: &Bond = ctx.instrument_as()?;
    let (t0, v0) = require_bond_issue_cost_basis(bond)?;
    let history = require_moic_settled_history(bond, ctx.as_of)?;

    // Lower any return-floor into call_put before enumerating exit paths.
    let eff = bond.effective_for_pricing(&ctx.curves, ctx.as_of)?;
    let flows =
        lifetime_dated_cashflows_with_history(&eff, &ctx.curves, ctx.as_of, Some(&history))?;
    let schedule = eff.full_cashflow_schedule(&ctx.curves, ctx.as_of)?;
    let basis = crate::bond::pricing::quote_conversions::RedemptionBasis::new(
        &schedule,
        eff.notional.currency(),
        &eff.first_ex_dates(&schedule)?,
    )?;
    let exits =
        crate::bond::pricing::quote_conversions::enumerate_exit_paths(&eff, &flows, ctx.as_of)
            .into_iter()
            // Rec 20 §5: MOIC to worst minimizes over scheduled maturity and
            // full issuer-call paths only, excluding voluntary holder puts.
            .filter(|cand| {
                cand.kind != crate::bond::pricing::quote_conversions::WorkoutExitKind::Put
            })
            .map(|cand| {
                // Call schedule prices are clean. Exercise pays accrued
                // after same-day scheduled distributions, matching the
                // pricing kernel.
                let redemption =
                    crate::bond::pricing::quote_conversions::exercise_redemption_amount(
                        &eff,
                        &ctx.curves,
                        &flows,
                        &basis,
                        &cand,
                    )?;
                Ok((cand.date, redemption))
            })
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    Ok(ExitPaths {
        t0,
        v0,
        flows,
        exits,
    })
}

/// MOIC if held to maturity.
///
/// Computes the sum of signed net holder cashflows strictly after the issue
/// date, divided by `V0`.
///
/// # Returns
///
/// `Ok(moic)` where `moic >= 1.0` for a par bond that pays coupons and returns
/// principal. Values below 1.0 indicate a loss of principal.
///
/// # Errors
///
/// Returns an error if the instrument is not a `Bond` or if cashflow generation fails.
pub(crate) struct MoicCalculator;

impl MetricCalculator for MoicCalculator {
    fn calculate(&self, ctx: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = ctx.instrument_as()?;
        let (t0, v0) = require_bond_issue_cost_basis(bond)?;
        let history = require_moic_settled_history(bond, ctx.as_of)?;
        let flows =
            lifetime_dated_cashflows_with_history(bond, &ctx.curves, ctx.as_of, Some(&history))?;
        Ok(held_to_maturity_moic(&flows, t0, v0))
    }
}

/// Worst (minimum) realized money multiple across **issuer-admissible** exits:
/// every early-call path AND the held-to-maturity path (excluding voluntary
/// holder puts per VALUATIONS-BONDS-20 §5).
///
/// Considers:
/// 1. The held-to-maturity path (all positive flows after issue).
/// 2. Every issuer call candidate produced by `enumerate_exit_paths`: coupons
///    received in `(issue, exit]` plus the stated redemption price (% of notional).
///
/// Returns the **minimum** MOIC across these paths.
///
/// # Floor scope
///
/// The return floor protects only EARLY redemptions; the held-to-maturity path
/// is unfloored. This value is therefore **not** bounded below by the floor
/// target — when the bond's natural maturity return is below the target, the
/// maturity path is the worst case and this metric reflects that. The floor's
/// guarantee (every EARLY-CALL path meets the target) is verified separately by
/// the dated redemption tests in `bond/pricing/tests/return_floor.rs`
/// (`moic_floor_holds_on_every_early_call_path_across_rate_scenarios`,
/// `xirr_floor_holds_on_every_early_call_path`,
/// `moic_first_call_includes_one_day_of_accrual`).
///
/// # Errors
///
/// Returns an error if the instrument is not a `Bond`, if the effective bond
/// cannot be derived, or if cashflow generation fails.
pub(crate) struct MoicToWorstCalculator;

impl MetricCalculator for MoicToWorstCalculator {
    fn calculate(&self, ctx: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ExitPaths {
            t0,
            v0,
            flows,
            exits,
        } = exit_paths(ctx)?;

        // Worst across maturity and each call/put candidate.
        let mut worst = held_to_maturity_moic(&flows, t0, v0);
        for (exit_date, redemption) in exits {
            // Signed net holder flows received in (issue, exit_date].
            let coupons: f64 = flows
                .iter()
                .filter(|(d, _)| *d > t0 && *d <= exit_date)
                .map(|(_, m)| m.amount())
                .sum();
            worst = worst.min((coupons + redemption) / v0);
        }

        Ok(worst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::{Bond, CallPut, CallPutSchedule, MakeWholeSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Rate;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn lifetime_moic_retains_already_paid_coupons() {
        let mut bond = {
    let __issue = date!(2024 - 01 - 15);
    let __maturity = date!(2026 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_percent(10.0).expect("valid rate fixture");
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
            .id("LIFETIME".into())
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
        .expect("bond");
        bond.issue_price = Some(crate::bond::IssuePrice::Par);
        let mut seasoned_bond = bond.clone();
        seasoned_bond.settled_history = Some(crate::bond::SettledCashHistory {
            through_date: date!(2024 - 08 - 01),
            flows: vec![crate::bond::SettledCashflow {
                date: date!(2024 - 07 - 15),
                amount: Money::new(5.0, Currency::USD).expect("coupon"),
            }],
        });
        let curves = Arc::new(MarketContext::new());
        let mut at_issue = MetricContext::new(
            Arc::new(bond),
            Arc::clone(&curves),
            date!(2024 - 01 - 15),
            Money::from((100_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        let mut after_coupon = MetricContext::new(
            Arc::new(seasoned_bond),
            curves,
            date!(2024 - 08 - 01),
            Money::from((100_i64, Currency::USD)),
            MetricContext::default_config(),
        );

        let issue_moic = MoicCalculator.calculate(&mut at_issue).expect("issue MOIC");
        let seasoned_moic = MoicCalculator
            .calculate(&mut after_coupon)
            .expect("seasoned MOIC");
        assert!((issue_moic - seasoned_moic).abs() < 1e-12);
    }

    /// Bullet bond without call options: to-worst equals to-maturity.
    #[test]
    fn moic_to_worst_equals_to_maturity_for_bullet_bond() {
        let bond = {
    let __issue = date!(2024 - 01 - 15);
    let __maturity = date!(2026 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_percent(10.0).expect("valid rate fixture");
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
            .id("L".into())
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
        .unwrap()
        .with_issue_price(crate::bond::IssuePrice::Par);

        let curves = Arc::new(MarketContext::new());
        let mut ctx = MetricContext::new(
            Arc::new(bond),
            curves,
            date!(2024 - 01 - 15),
            Money::from((100_i64, Currency::USD)),
            MetricContext::default_config(),
        );

        let moic_mat = MoicCalculator.calculate(&mut ctx).unwrap();
        // Four semiannual coupons of 5 plus a par redemption of 100.
        assert!(
            (moic_mat - 1.20).abs() < 1e-3,
            "expected MOIC of 1.20, got {moic_mat}"
        );
        let moic_worst = MoicToWorstCalculator.calculate(&mut ctx).unwrap();
        assert!(
            (moic_mat - moic_worst).abs() < 1e-9,
            "bullet bond: to-maturity {moic_mat} should equal to-worst {moic_worst}"
        );
    }

    #[test]
    fn amortizing_bond_moic_to_worst_redeems_only_outstanding_principal() {
        use crate::bond::{CallPut, CallPutSchedule};
        use finstack_quant_core::cashflow::CFKind;

        let curves = Arc::new(MarketContext::new());
        let mut bond = Bond::example_amortizing()
            .expect("amortizing bond")
            .with_issue_price(crate::bond::IssuePrice::Par);
        let schedule = bond
            .full_cashflow_schedule(&curves, bond.issue_date)
            .expect("cashflow schedule");
        let call_date = schedule
            .get_flows()
            .iter()
            .find(|flow| {
                flow.get_kind() == CFKind::Amortization && flow.get_amount().amount() > 0.0
            })
            .map(|flow| flow.get_date())
            .expect("amortization date");
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: call_date,
                end: call_date,
                price_pct_of_par: 90.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        bond.validate().expect("valid callable bond");

        // First semiannual date pays USD 20k coupon and 80k principal.
        // The 90% call pays USD 828k on the USD 920k still outstanding.
        let expected = 0.928;
        let initial_notional_result = 1.0;

        let mut ctx = MetricContext::new(
            Arc::new(bond.clone()),
            curves,
            bond.issue_date,
            bond.notional,
            MetricContext::default_config(),
        );
        let actual = MoicToWorstCalculator
            .calculate(&mut ctx)
            .expect("MOIC to worst");

        assert!(
            (actual - expected).abs() < 1e-12,
            "actual={actual}, expected={expected}"
        );
        assert!((actual - initial_notional_result).abs() > 0.01);
    }

    #[test]
    fn moic_to_worst_applies_make_whole_reference_value() {
        let issue = date!(2025 - 01 - 15);
        let call_date = date!(2025 - 12 - 15);
        let mut make_whole_bond = {
    let __issue = issue;
    let __maturity = date!(2027 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_percent(10.0).expect("valid rate fixture");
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
            .id("MOIC-MAKE-WHOLE".into())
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
        .expect("bond")
        .with_issue_price(crate::bond::IssuePrice::Par);
        make_whole_bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: call_date,
                end: call_date,
                price_pct_of_par: 50.0,
                make_whole: Some(MakeWholeSpec {
                    reference_curve_id: "USD-REF".into(),
                    spread_bp: 0.0,
                }),
            }],
            puts: Vec::new(),
        });
        let mut fixed_strike_bond = make_whole_bond.clone();
        fixed_strike_bond
            .call_put
            .as_mut()
            .expect("call schedule")
            .calls[0]
            .make_whole = None;
        let curves = Arc::new(
            MarketContext::new()
                .insert(
                    DiscountCurve::builder("USD-OIS")
                        .base_date(issue)
                        .knots([(0.0, 1.0), (2.0, 0.90)])
                        .day_count(finstack_quant_core::dates::DayCount::Act365F)
                        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                        .extrapolation(
                            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                        )
                        .build()
                        .expect("discount curve"),
                )
                .expect("insert market curve")
                .insert(
                    DiscountCurve::builder("USD-REF")
                        .base_date(issue)
                        .knots([(0.0, 1.0), (2.0, 1.0)])
                        .day_count(finstack_quant_core::dates::DayCount::Act365F)
                        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                        .extrapolation(
                            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                        )
                        .build()
                        .expect("reference curve"),
                )
                .expect("insert market curve"),
        );
        let calculate = |bond: Bond, calculator: &dyn MetricCalculator| {
            let mut ctx = MetricContext::new(
                Arc::new(bond),
                Arc::clone(&curves),
                issue,
                Money::from((100_i64, Currency::USD)),
                MetricContext::default_config(),
            );
            calculator.calculate(&mut ctx).expect("MOIC")
        };

        let maturity = calculate(make_whole_bond.clone(), &MoicCalculator);
        let make_whole = calculate(make_whole_bond, &MoicToWorstCalculator);
        let fixed_strike = calculate(fixed_strike_bond, &MoicToWorstCalculator);

        assert!((make_whole - maturity).abs() < 1e-12);
        assert!(make_whole - fixed_strike > 0.25);
    }

    #[test]
    fn moic_and_moic_to_worst_use_signed_net_intermediate_flows() {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Opening,
        };
        use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};

        let t0 = date!(2025 - 01 - 01);
        let mid = date!(2025 - 07 - 01);
        let mat = date!(2026 - 01 - 01);
        let mut bond = {
    let __issue = t0;
    let __maturity = mat;
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.0).expect("rate");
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
            .id("MOIC-SIGNED-NET".into())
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
        .expect("bond");
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ex_coupon_days: 0,
            ex_coupon_after_record: false,
            ex_coupon_calendar_id: None,
        });
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: mid,
                end: mid,
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: vec![],
        });
        let neg_fee = CashFlow::new(CashFlowParams {
            date: mid,
            reset_date: None,
            amount: Money::new(-10.0, Currency::USD).expect("money"),
            kind: CFKind::Fee,
            accrual_factor: 0.0,
            rate: None,
            accrual: None,
            principal_date: None,
            settlement_source: None,
            principal_delta: None,
        })
        .expect("fee");
        let redemption = CashFlow::new(CashFlowParams {
            date: mat,
            reset_date: None,
            amount: Money::new(120.0, Currency::USD).expect("money"),
            kind: CFKind::Notional,
            accrual_factor: 0.0,
            rate: None,
            accrual: None,
            principal_date: Some(mat),
            settlement_source: None,
            principal_delta: Some(Money::new(-100.0, Currency::USD).expect("delta")),
        })
        .expect("redemption");
        bond.cashflow_spec = crate::bond::CashflowSpec::custom(
            CashFlowSchedule::from_flows(
                vec![neg_fee, redemption],
                Some(Opening {
                    opening_date: t0,
                    balance: Money::from((100_i64, Currency::USD)),
                    through_date: mat,
                }),
                CashFlowMeta::new(CashflowRepresentation::Contractual),
            )
            .expect("schedule"),
        );
        bond.issue_price = Some(crate::bond::IssuePrice::Par);

        let curves = Arc::new(MarketContext::new());
        let mut ctx = MetricContext::new(
            Arc::new(bond),
            curves,
            t0,
            Money::from((100_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        // Signed net held to maturity: (-10 + 120) / 100 = 1.10 (not 1.20).
        let moic = MoicCalculator.calculate(&mut ctx).expect("MOIC");
        assert!((moic - 1.10).abs() < 1e-12, "got {moic}");

        // Signed net called at par on `mid`: (-10 + 100) / 100 = 0.90 (not 1.00).
        let worst = MoicToWorstCalculator
            .calculate(&mut ctx)
            .expect("MOIC to worst");
        assert!((worst - 0.90).abs() < 1e-12, "got {worst}");
    }

    #[test]
    fn cost_basis_for_issue_price_rejects_invalid_and_mismatched_amounts() {
        let bond = {
    let __issue = date!(2025 - 01 - 01);
    let __maturity = date!(2026 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::None,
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
            .id("MOIC-BASIS".into())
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
        .expect("bond");

        let (t0, par) = cost_basis_for_issue_price(&bond, IssuePrice::Par).expect("par");
        assert_eq!(t0, date!(2025 - 01 - 01));
        assert_eq!(par, 100.0);

        for bad in [
            IssuePrice::Amount(Money::zero(Currency::USD)),
            IssuePrice::Amount(Money::new(-10.0, Currency::USD).expect("neg money")),
            IssuePrice::Amount(Money::new(100.0, Currency::EUR).expect("eur money")),
            IssuePrice::PctOfPar(f64::NAN),
            IssuePrice::PctOfPar(f64::INFINITY),
            IssuePrice::PctOfPar(0.0),
        ] {
            assert!(
                cost_basis_for_issue_price(&bond, bad).is_err(),
                "expected error for {bad:?}"
            );
        }
    }

    #[test]
    fn moic_to_worst_excludes_voluntary_holder_puts() {
        let issue = date!(2025 - 01 - 01);
        let mid = date!(2026 - 01 - 01);
        let mat = date!(2027 - 01 - 01);
        let mut bond = {
    let __issue = issue;
    let __maturity = mat;
    let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.05).expect("rate");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::None,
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
            .id("MOIC-PUT-EXCL".into())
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
        .expect("bond");
        bond.issue_price = Some(crate::bond::IssuePrice::Par);
        bond.call_put = Some(CallPutSchedule {
            calls: Vec::new(),
            puts: vec![CallPut {
                start: mid,
                end: mid,
                price_pct_of_par: 80.0,
                make_whole: None,
            }],
        });
        let curves = Arc::new(MarketContext::new());
        let mut ctx = MetricContext::new(
            Arc::new(bond),
            curves,
            issue,
            Money::from((100_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        let mat_moic = MoicCalculator.calculate(&mut ctx).expect("MOIC");
        let worst_moic = MoicToWorstCalculator
            .calculate(&mut ctx)
            .expect("MOIC to worst");
        // Rec 20 §5: voluntary holder put at 80% is excluded from moic_to_worst.
        assert!(
            (worst_moic - mat_moic).abs() < 1e-12,
            "worst_moic={worst_moic} must equal maturity moic={mat_moic}"
        );
    }
}
