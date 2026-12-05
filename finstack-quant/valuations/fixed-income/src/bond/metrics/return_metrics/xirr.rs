//! XIRR metrics: to-maturity and to-worst-exit.
//!
//! XIRR is the annualized internal rate of return of the investor's cashflow
//! stream, computed from the issue date forward on core XIRR's fixed ACT/365F
//! clock (record CORE-CONVENTIONS-017 #3). XIRR return floors are defined on
//! the same clock, so the metric and floor lowering share one basis.
//!
//! # Floor scope (important)
//!
//! The return floor is **call-protection only**: it bounds the realized XIRR on
//! EARLY (issuer-called/put) redemptions, NOT the held-to-maturity path. The
//! to-worst metric takes the minimum over **all** exits — every early-call/put
//! path AND the unfloored held-to-maturity path — so it is **not** bounded below
//! by the floor target. When the bond's natural maturity return is below the
//! target, the maturity path is the worst case and the metric reflects that. The
//! floor's guarantee (every early-call path meets the target) is verified
//! separately by the property and mutation tests in
//! `bond/pricing/return_floor.rs`
//! (`moic_floor_holds_on_every_early_call_path_across_rate_scenarios`,
//! `xirr_floor_holds_on_every_early_call_path`,
//! `moic_check_has_teeth_redemption_below_floor_breaks_target`).
//!
//! # Cashflow sign convention
//!
//! - `(issue_date, -V0)` is the initial outflow (holder pays `V0`).
//! - All subsequent positive flows received by the holder are inflows.

use super::moic::{ExitPaths, cost_basis, exit_paths, lifetime_dated_cashflows};
use crate::bond::Bond;
use finstack_quant_core::cashflow::xirr;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// XIRR if the bond is held to maturity.
///
/// Constructs the cashflow vector `[(issue_date, -V0), (d1, c1), …]` and
/// delegates to `finstack_quant_core::cashflow::xirr`.
///
/// # Returns
///
/// Annualized IRR as a decimal (e.g., `0.10` = 10 %).
///
/// # Errors
///
/// Returns an error if the instrument is not a `Bond`, cashflow generation
/// fails, or the XIRR solver does not converge.
pub(crate) struct XirrCalculator;

impl MetricCalculator for XirrCalculator {
    fn calculate(&self, ctx: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = ctx.instrument_as()?;
        let (t0, v0) = cost_basis(bond)?;
        let flows = lifetime_dated_cashflows(bond, &ctx.curves, ctx.as_of)?;
        xirr(&held_to_maturity_path(&flows, t0, v0))
    }
}

/// Held-to-maturity XIRR path: `(t0, -v0)` followed by every holder flow
/// strictly after `t0`.
fn held_to_maturity_path(flows: &[(Date, Money)], t0: Date, v0: f64) -> Vec<(Date, f64)> {
    let mut path = vec![(t0, -v0)];
    for (d, m) in flows {
        if *d > t0 {
            path.push((*d, m.amount()));
        }
    }
    path
}

/// Worst (minimum) realized XIRR across **all** exits: every early-call/put
/// path AND the held-to-maturity path.
///
/// Considers:
/// 1. The held-to-maturity path.
/// 2. Every call/put candidate: coupons received in `(issue, exit]` plus
///    the stated redemption price (% of notional).
///
/// Returns the **minimum** XIRR across these paths. Paths where the solver
/// fails to converge are silently skipped (degenerate or trivially dominated).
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
/// cannot be derived, or if the maturity-path XIRR solver fails.
pub(crate) struct XirrToWorstCalculator;

impl MetricCalculator for XirrToWorstCalculator {
    fn calculate(&self, ctx: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ExitPaths {
            t0,
            v0,
            flows,
            exits,
        } = exit_paths(ctx)?;

        let mut worst = xirr(&held_to_maturity_path(&flows, t0, v0))?;

        // Each call/put candidate path.
        for (exit_date, redemption) in exits {
            let mut path: Vec<(Date, f64)> = vec![(t0, -v0)];
            for (d, m) in &flows {
                if *d > t0 && *d <= exit_date {
                    path.push((*d, m.amount()));
                }
            }
            // Exercise prices are clean; accrued is a same-date holder receipt
            // and must be included exactly once in the realized return path.
            path.push((exit_date, redemption));

            if let Ok(r) = xirr(&path) {
                worst = worst.min(r);
            }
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

    /// A 2-year 10% semi-annual bullet at par-100 has XIRR close to 10%.
    ///
    /// (30/360 coupons give a coupon of exactly 5.0 per period, so the XIRR
    /// is very close to but not necessarily exactly 10% due to day-count basis.)
    #[test]
    fn xirr_to_maturity_for_par_10pct_2y_is_near_10pct() {
        let bond = Bond::fixed(
            "X",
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

        let r = XirrCalculator.calculate(&mut ctx).unwrap();
        // Par bond: XIRR should be close to the coupon rate (within 50bp of 10%).
        assert!(r > 0.09 && r < 0.11, "expected XIRR ≈ 10%, got {:.4}", r);
    }

    /// Bullet bond without call options: to-worst XIRR equals to-maturity XIRR.
    #[test]
    fn xirr_to_worst_equals_to_maturity_for_bullet_bond() {
        let bond = Bond::fixed(
            "X",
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

        let xirr_mat = XirrCalculator.calculate(&mut ctx).unwrap();
        let xirr_worst = XirrToWorstCalculator.calculate(&mut ctx).unwrap();
        assert!(
            (xirr_mat - xirr_worst).abs() < 1e-9,
            "bullet bond: to-maturity {xirr_mat:.6} should equal to-worst {xirr_worst:.6}"
        );
    }

    #[test]
    fn amortizing_bond_xirr_to_worst_redeems_only_outstanding_principal() {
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

        let distributions: Vec<_> = lifetime_dated_cashflows(&bond, &curves, bond.issue_date)
            .expect("lifetime flows")
            .into_iter()
            .filter(|(date, _)| *date > bond.issue_date && *date <= call_date)
            .collect();
        let mut expected_path = vec![(bond.issue_date, -bond.notional.amount())];
        expected_path.extend(
            distributions
                .iter()
                .map(|(date, amount)| (*date, amount.amount())),
        );
        expected_path.push((call_date, 0.90 * outstanding));
        let expected = xirr(&expected_path).expect("independent outstanding-principal XIRR");

        let mut initial_notional_path = expected_path[..expected_path.len() - 1].to_vec();
        initial_notional_path.push((call_date, 0.90 * bond.notional.amount()));
        let initial_notional_result =
            xirr(&initial_notional_path).expect("initial-notional comparison XIRR");

        let mut ctx = MetricContext::new(
            Arc::new(bond.clone()),
            curves,
            bond.issue_date,
            bond.notional,
            MetricContext::default_config(),
        );
        let maturity = XirrCalculator.calculate(&mut ctx).expect("maturity XIRR");
        assert!(expected < maturity, "fixture must make the call path worst");
        let actual = XirrToWorstCalculator
            .calculate(&mut ctx)
            .expect("XIRR to worst");

        assert!(
            (actual - expected).abs() < 1e-12,
            "actual={actual}, expected={expected}"
        );
        assert!((actual - initial_notional_result).abs() > 0.01);
    }

    #[test]
    fn xirr_to_worst_applies_make_whole_reference_value() {
        let issue = date!(2025 - 01 - 15);
        let call_date = date!(2025 - 12 - 15);
        let mut make_whole_bond = Bond::fixed(
            "XIRR-MAKE-WHOLE",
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
            calculator.calculate(&mut ctx).expect("XIRR")
        };

        let maturity = calculate(make_whole_bond.clone(), &XirrCalculator);
        let make_whole = calculate(make_whole_bond, &XirrToWorstCalculator);
        let fixed_strike = calculate(fixed_strike_bond, &XirrToWorstCalculator);

        assert!((make_whole - maturity).abs() < 1e-12);
        assert!(make_whole - fixed_strike > 0.25);
    }
}
