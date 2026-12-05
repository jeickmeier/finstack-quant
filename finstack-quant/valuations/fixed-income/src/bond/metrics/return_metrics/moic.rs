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
//! on EARLY (issuer-called/put) redemptions, NOT the held-to-maturity path (see
//! `lower_return_floor` in `bond/pricing/return_floor.rs`). The to-worst metric
//! takes the minimum over **all** exits — every early-call/put path AND the
//! unfloored held-to-maturity path — so it is **not** bounded below by the floor
//! target. When the bond's natural maturity return is below the target, the
//! maturity path is the worst case and the metric reflects that. The floor's
//! guarantee (every early-call path meets the target) is verified separately by
//! the property and mutation tests in `bond/pricing/return_floor.rs`
//! (`moic_floor_holds_on_every_early_call_path_across_rate_scenarios`,
//! `xirr_floor_holds_on_every_early_call_path`,
//! `moic_check_has_teeth_redemption_below_floor_breaks_target`).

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
pub(crate) fn cost_basis(
    bond: &Bond,
) -> finstack_quant_core::Result<(finstack_quant_core::dates::Date, f64)> {
    let issue_price = bond
        .return_floor
        .as_ref()
        .map_or(IssuePrice::Par, |s| s.issue_price);
    let v0 = issue_price.resolve(bond.notional)?;
    if v0 <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "return floor metrics require a positive issue price".to_string(),
        ));
    }
    Ok((bond.issue_date, v0))
}

/// Full holder-view contractual cashflows used by lifetime return metrics.
/// Unlike pricing cashflows, this intentionally retains already-paid coupons
/// so an issue-date cost basis is matched with an issue-date return horizon.
pub(crate) fn lifetime_dated_cashflows(
    bond: &Bond,
    curves: &finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> finstack_quant_core::Result<
    Vec<(
        finstack_quant_core::dates::Date,
        finstack_quant_core::money::Money,
    )>,
> {
    let schedule = bond.full_cashflow_schedule(curves, as_of)?;
    Ok(schedule
        .into_flows()
        .into_iter()
        .filter(Bond::is_holder_cashflow)
        .map(|cf| (cf.get_date(), cf.get_amount()))
        .collect())
}

/// Held-to-maturity money multiple: all positive holder inflows strictly
/// after the cost-basis date `t0`, divided by `v0`.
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
        .map(|(_, m)| m.amount().max(0.0))
        .sum::<f64>()
        / v0
}

/// Inputs shared by the to-worst return metrics: the cost basis, the
/// effective bond's lifetime holder flows and every early-exit candidate with
/// its redemption amount.
pub(crate) struct ExitPaths {
    /// Cost-basis anchor date (the issue date).
    pub(crate) t0: finstack_quant_core::dates::Date,
    /// Invested capital `V0` in currency.
    pub(crate) v0: f64,
    /// Lifetime holder cashflows of the effective (floor-lowered) bond.
    pub(crate) flows: Vec<(
        finstack_quant_core::dates::Date,
        finstack_quant_core::money::Money,
    )>,
    /// Each call/put exit date with its redemption amount (clean price plus
    /// accrued, in currency).
    pub(crate) exits: Vec<(finstack_quant_core::dates::Date, f64)>,
}

/// Enumerate the held-to-maturity flows and every call/put exit of the
/// context's bond, with any return floor lowered into its call schedule.
///
/// # Errors
///
/// Returns an error if the instrument is not a `Bond`, the cost basis is
/// invalid, the effective bond cannot be derived, or cashflow generation or
/// redemption resolution fails.
pub(crate) fn exit_paths(ctx: &MetricContext) -> finstack_quant_core::Result<ExitPaths> {
    let bond: &Bond = ctx.instrument_as()?;
    let (t0, v0) = cost_basis(bond)?;

    // Lower any return-floor into call_put before enumerating exit paths.
    let eff = bond.effective_for_pricing(&ctx.curves, ctx.as_of)?;
    let flows = lifetime_dated_cashflows(&eff, &ctx.curves, ctx.as_of)?;
    let schedule = eff.full_cashflow_schedule(&ctx.curves, ctx.as_of)?;
    let basis = crate::bond::pricing::quote_conversions::RedemptionBasis::new(
        &schedule,
        &eff.accrual_config(),
    )?;
    let exits =
        crate::bond::pricing::quote_conversions::enumerate_exit_paths(&eff, &flows, ctx.as_of)
            .iter()
            .map(|cand| {
                // Call/put schedule prices are clean. Exercise pays accrued
                // after same-day scheduled distributions, matching the
                // pricing kernel.
                let redemption =
                    crate::bond::pricing::quote_conversions::exercise_redemption_amount(
                        &eff,
                        &ctx.curves,
                        &flows,
                        &basis,
                        cand,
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
/// Computes the sum of all positive cashflows received by the holder strictly
/// after the issue date, divided by `V0`.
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
        let (t0, v0) = cost_basis(bond)?;
        let flows = lifetime_dated_cashflows(bond, &ctx.curves, ctx.as_of)?;
        Ok(held_to_maturity_moic(&flows, t0, v0))
    }
}

/// Worst (minimum) realized money multiple across **all** exits: every
/// early-call/put path AND the held-to-maturity path.
///
/// Considers:
/// 1. The held-to-maturity path (all positive flows after issue).
/// 2. Every call/put candidate produced by `enumerate_exit_paths`: coupons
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
/// the property and mutation tests in `bond/pricing/return_floor.rs`
/// (`moic_floor_holds_on_every_early_call_path_across_rate_scenarios`,
/// `xirr_floor_holds_on_every_early_call_path`,
/// `moic_check_has_teeth_redemption_below_floor_breaks_target`).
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
            // Coupons received in (issue, exit_date].
            let coupons: f64 = flows
                .iter()
                .filter(|(d, _)| *d > t0 && *d <= exit_date)
                .map(|(_, m)| m.amount().max(0.0))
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

    /// 2-year 10% semi-annual bullet at par-100.
    ///
    /// 4 coupons × 5.0 = 20.0, plus 100 redemption = 120.0 total inflow.
    /// MOIC = 120 / 100 = 1.20.
    #[test]
    fn moic_to_maturity_for_par_10pct_2y_is_1_20() {
        let bond = Bond::fixed(
            "L",
            Money::from((100_i64, Currency::USD)),
            Rate::from_percent(10.0).expect("valid rate fixture"),
            date!(2024 - 01 - 15),
            date!(2026 - 01 - 15),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .unwrap();

        let curves = Arc::new(MarketContext::new());
        let mut ctx = MetricContext::new(
            Arc::new(bond),
            curves,
            date!(2024 - 01 - 15),
            Money::from((100_i64, Currency::USD)),
            MetricContext::default_config(),
        );

        let moic = MoicCalculator.calculate(&mut ctx).unwrap();
        assert!(
            (moic - 1.20).abs() < 1e-3,
            "expected MOIC ≈ 1.20, got {moic}"
        );
    }

    #[test]
    fn lifetime_moic_retains_already_paid_coupons() {
        let bond = Bond::fixed(
            "LIFETIME",
            Money::from((100_i64, Currency::USD)),
            Rate::from_percent(10.0).expect("valid rate fixture"),
            date!(2024 - 01 - 15),
            date!(2026 - 01 - 15),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("bond");
        let curves = Arc::new(MarketContext::new());
        let mut at_issue = MetricContext::new(
            Arc::new(bond.clone()),
            Arc::clone(&curves),
            date!(2024 - 01 - 15),
            Money::from((100_i64, Currency::USD)),
            MetricContext::default_config(),
        );
        let mut after_coupon = MetricContext::new(
            Arc::new(bond),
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
        let bond = Bond::fixed(
            "L",
            Money::from((100_i64, Currency::USD)),
            Rate::from_percent(10.0).expect("valid rate fixture"),
            date!(2024 - 01 - 15),
            date!(2026 - 01 - 15),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .unwrap();

        let curves = Arc::new(MarketContext::new());
        let mut ctx = MetricContext::new(
            Arc::new(bond),
            curves,
            date!(2024 - 01 - 15),
            Money::from((100_i64, Currency::USD)),
            MetricContext::default_config(),
        );

        let moic_mat = MoicCalculator.calculate(&mut ctx).unwrap();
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
        let mut bond = Bond::example_amortizing().expect("amortizing bond");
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

        let schedule = bond
            .full_cashflow_schedule(&curves, bond.issue_date)
            .expect("cashflow schedule");
        let amortized: f64 = schedule
            .get_flows()
            .iter()
            .filter(|flow| {
                flow.get_date() <= call_date
                    && matches!(flow.get_kind(), CFKind::Amortization | CFKind::Notional)
                    && flow.get_amount().amount() > 0.0
            })
            .map(|flow| flow.get_amount().amount())
            .sum();
        let outstanding = bond.notional.amount() - amortized;
        assert!(outstanding < bond.notional.amount());

        let distributions: f64 = lifetime_dated_cashflows(&bond, &curves, bond.issue_date)
            .expect("lifetime flows")
            .into_iter()
            .filter(|(date, _)| *date > bond.issue_date && *date <= call_date)
            .map(|(_, amount)| amount.amount().max(0.0))
            .sum();
        let expected = (distributions + 0.90 * outstanding) / bond.notional.amount();
        let initial_notional_result =
            (distributions + 0.90 * bond.notional.amount()) / bond.notional.amount();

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
        let mut make_whole_bond = Bond::fixed(
            "MOIC-MAKE-WHOLE",
            Money::from((100_i64, Currency::USD)),
            Rate::from_percent(10.0).expect("valid rate fixture"),
            issue,
            date!(2027 - 01 - 15),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("bond");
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
}
