//! Contractual exercise cashflows shared by European and Bermudan HW trees.
use crate::irs::{resolve_fixed_leg, resolve_float_leg};
use crate::swaption::CashSettlementMethod;
use crate::{FixedLegSpec, FloatLegSpec};
use finstack_quant_cashflows::builder::{build_periods, period_accrual};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::rates::clock::model_time;
use finstack_quant_models::rates::hull_white::{
    CouponAccumulation, HullWhiteCalibrationParams, HullWhiteParams, hw1f_delayed_coupon_adjustment,
};
use finstack_quant_models::rates::hw1f::Hw1fTermForward;
use finstack_quant_models::trees::hull_white_tree::HullWhiteTree;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::SettlementType;

/// Attach the pointwise policy used for exercise probabilities before
/// smoothing the price across the boundary.
pub(super) fn record_exercise(
    nodes: Option<&mut [finstack_quant_models::capture::TreeNode]>,
    exercise: &[f64],
) {
    if let Some(nodes) = nodes {
        for (node, &amount) in nodes.iter_mut().zip(exercise) {
            let hold = node.continuation.unwrap_or_default();
            node.exercise_value = Some(amount);
            node.raw_value = Some(amount.max(hold));
            node.decision = Some(
                if amount >= hold && amount > 0.0 {
                    "exercise"
                } else {
                    "hold"
                }
                .into(),
            );
        }
    }
}

/// Annuity an exercise pays against, fixed when the cashflows are built.
#[derive(Clone, Copy, Debug, PartialEq)]
enum PayoffAnnuity {
    /// The fixed-leg annuity (physical settlement or collateralized cash price).
    FixedLeg,
    /// Par-yield cash annuity on the fixed leg's nominal payment frequency.
    ParYield { payments_per_year: f64 },
    /// Zero-coupon cash annuity.
    ZeroCoupon,
}

pub(crate) struct HwSwaptionCashflows {
    fixed: Vec<(f64, f64)>,
    payoff: PayoffAnnuity,
    float: Vec<(f64, f64, f64, f64, f64)>,
    spread: f64,
    compounded: bool,
    cash_settlement_time: f64,
}

impl HwSwaptionCashflows {
    /// The term underlier rolls on each leg's elected convention. Its
    /// zero-lag fixing and benchmark interval must share the rolled start.
    /// Continuous accumulation retains the contractual interval and the
    /// separate payment date used for the delayed-payment adjustment.
    pub(crate) fn bermudan(
        swaption: &crate::swaption::BermudanSwaption,
        exercise: Date,
        as_of: Date,
    ) -> Result<Self> {
        Self::new(
            &swaption.underlying_fixed_leg,
            &swaption.underlying_float_leg,
            exercise,
            as_of,
            swaption.settlement,
            CashSettlementMethod::CollateralizedCashPrice,
            matches!(
                swaption.underlying_float_leg.compounding,
                finstack_quant_cashflows::builder::FloatingLegCompounding::Simple
            ),
        )
    }

    /// Build exercise cashflows for one exercise date.
    ///
    /// `settlement` and `cash_method` select the payoff annuity. Only cash
    /// par-yield settlement needs the fixed leg's nominal payment frequency,
    /// so only it requires a month or year fixed tenor (owner resolution O5);
    /// other methods use the actual scheduled cashflows.
    pub(crate) fn new(
        fixed: &FixedLegSpec,
        float: &FloatLegSpec,
        exercise: Date,
        as_of: Date,
        settlement: SettlementType,
        cash_method: CashSettlementMethod,
        adjust_accrual_dates: bool,
    ) -> Result<Self> {
        use finstack_quant_cashflows::builder::FloatingLegCompounding;
        let fixed = resolve_fixed_leg(fixed, &float.index_id, &"Swaption underlying")?;
        let float = resolve_float_leg(float, &"Swaption underlying")?;
        let compounded = match float.compounding {
            FloatingLegCompounding::Simple => false,
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 }
            | FloatingLegCompounding::CompoundedWithObservationShift { shift_days: 0 }
            | FloatingLegCompounding::CompoundedWithRateCutoff { cutoff_days: 0 } => true,
            _ => return Err(finstack_quant_core::Error::Validation(
                "Hull-White swaption trees require simple floating coupons or compounded coupons without observation shifts, lookbacks or rate cutoffs".into())),
        };
        let cash_settlement_time = model_time(as_of, fixed.start.max(exercise));
        let fixed_params = fixed.schedule_params(adjust_accrual_dates);
        let payoff = match (settlement, cash_method) {
            (SettlementType::Cash, CashSettlementMethod::ParYield) => PayoffAnnuity::ParYield {
                payments_per_year: fixed.frequency.payments_per_year()?,
            },
            (SettlementType::Cash, CashSettlementMethod::ZeroCoupon) => PayoffAnnuity::ZeroCoupon,
            _ => PayoffAnnuity::FixedLeg,
        };
        let fixed = build_periods(fixed_params)?
            .iter()
            .filter(|p| p.get_accrual_end() > exercise && p.get_payment_date() > exercise)
            .map(|p| {
                Ok((
                    model_time(as_of, p.get_payment_date()),
                    period_accrual(p, p.get_accrual_start().max(exercise), p.get_accrual_end())?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let float_params = float.schedule_params(
            float.calendar_or_weekends(),
            compounded.then_some(float.reset_lag_days),
            adjust_accrual_dates,
        );
        let spread = float.spread_bp.as_f64() / 10_000.0;
        let float = build_periods(float_params)?
            .iter()
            .filter(|p| p.get_accrual_end() > exercise && p.get_payment_date() > exercise)
            .map(|p| {
                let reset = if compounded {
                    p.get_reset_date().unwrap_or(p.get_accrual_start())
                } else {
                    float.term_reset_date(p.get_accrual_start(), float.calendar_or_weekends())?
                };
                Ok((
                    model_time(as_of, p.get_accrual_start().max(exercise)),
                    model_time(as_of, p.get_accrual_end()),
                    model_time(as_of, p.get_payment_date()),
                    period_accrual(p, p.get_accrual_start().max(exercise), p.get_accrual_end())?,
                    model_time(as_of, reset.max(exercise)),
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            fixed,
            payoff,
            float,
            spread,
            compounded,
            cash_settlement_time,
        })
    }

    pub(crate) fn horizon(&self) -> f64 {
        self.fixed
            .iter()
            .map(|&(pay, _)| pay)
            .chain(
                self.float
                    .iter()
                    .flat_map(|&(start, end, pay, _, _)| [start, end, pay]),
            )
            .fold(0.0, f64::max)
    }

    /// Signed value of exercising at a tree node, negative when the swap is
    /// out of the money.
    ///
    /// The sign lets the lattice locate the exercise boundary between nodes;
    /// flooring belongs to the level-wide exercise decision.
    pub(crate) fn value(&self, node: HwExerciseNode<'_>, terms: HwExerciseTerms) -> Result<f64> {
        let HwExerciseNode {
            tree,
            step,
            index,
            discount,
        } = node;
        let (_, _, moneyness, payoff_annuity) = self.exercise_terms(
            tree.time_at_step(step)?,
            tree.config().kappa,
            tree.config().get_sigma()?,
            |t| tree.bond_price(step, index, t, discount),
            terms,
        )?;
        let value = moneyness * payoff_annuity * terms.notional;
        finstack_quant_core::validation::validate_f64_finite(
            value,
            "Hull-White swaption exercise value",
        )?;
        Ok(value)
    }

    /// Precompute path-independent Hull-White affine bond coefficients
    /// `(ln A(t, T), B(t, T))` and delayed-coupon adjustments for one exercise
    /// date so repeated LSMC path evaluations avoid recomputing curve lookups
    /// and delayed-coupon adjustments.
    pub(crate) fn prepare_affine(
        &self,
        t: f64,
        hw_params: HullWhiteCalibrationParams,
        forward: &Hw1fTermForward<'_>,
    ) -> Result<PreparedHwExerciseCashflows> {
        let mut unique_times: Vec<f64> = Vec::new();
        let mut bond_coeffs: Vec<(f64, f64)> = Vec::new();
        let mut intern = |maturity: f64| -> Result<usize> {
            let bits = maturity.to_bits();
            if let Some(pos) = unique_times.iter().position(|u| u.to_bits() == bits) {
                return Ok(pos);
            }
            let (ln_a, b) = forward.bond_coeffs(t, maturity)?;
            let idx = unique_times.len();
            unique_times.push(maturity);
            bond_coeffs.push((ln_a, b));
            Ok(idx)
        };

        let mut fixed = Vec::with_capacity(self.fixed.len());
        for &(pay, tau) in &self.fixed {
            fixed.push((intern(pay)?, tau));
        }

        let model = HullWhiteParams::try_from(hw_params)?;
        let mut float = Vec::with_capacity(self.float.len());
        for &(start, end, pay, tau, reset) in &self.float {
            let adjustment = hw1f_delayed_coupon_adjustment(
                &model,
                t,
                start,
                end,
                pay,
                if self.compounded {
                    CouponAccumulation::Continuous
                } else {
                    CouponAccumulation::Term { fixing: reset }
                },
            )?;
            float.push((
                intern(start)?,
                intern(end)?,
                intern(pay)?,
                self.spread * tau,
                adjustment,
            ));
        }

        let (payoff_bond_idx, total_fixed_tau) = match self.payoff {
            PayoffAnnuity::ParYield { .. } => (Some(intern(self.cash_settlement_time)?), 0.0),
            PayoffAnnuity::ZeroCoupon => (
                Some(intern(self.horizon())?),
                self.fixed.iter().map(|&(_, tau)| tau).sum(),
            ),
            PayoffAnnuity::FixedLeg => (None, 0.0),
        };

        Ok(PreparedHwExerciseCashflows {
            bond_coeffs,
            fixed,
            float,
            payoff: self.payoff,
            payoff_bond_idx,
            total_fixed_tau,
        })
    }

    /// Evaluate exercise cashflows, propagating failures from bond reconstruction.
    ///
    /// Returns the swap rate, the fixed-leg annuity and the exercise payoff
    /// floored at zero.
    pub(crate) fn evaluate(
        &self,
        t: f64,
        kappa: f64,
        sigma: f64,
        bond: impl Fn(f64) -> Result<f64>,
        terms: HwExerciseTerms,
    ) -> Result<(f64, f64, f64)> {
        let (swap_rate, annuity, moneyness, payoff_annuity) =
            self.exercise_terms(t, kappa, sigma, bond, terms)?;
        Ok((
            swap_rate,
            annuity,
            moneyness.max(0.0) * payoff_annuity * terms.notional,
        ))
    }

    /// Swap rate, fixed-leg annuity, signed rate moneyness and payoff annuity
    /// of exercising.
    ///
    /// The moneyness is `swap_rate - strike` for a payer and its negative for
    /// a receiver, so it is negative when the swap is out of the money.
    fn exercise_terms(
        &self,
        t: f64,
        kappa: f64,
        sigma: f64,
        bond: impl Fn(f64) -> Result<f64>,
        terms: HwExerciseTerms,
    ) -> Result<(f64, f64, f64, f64)> {
        let mut annuity = 0.0;
        for &(pay, tau) in &self.fixed {
            annuity += tau * bond(pay)?;
        }
        if annuity <= 0.0 {
            return Ok((0.0, 0.0, 0.0, 0.0));
        }
        let model = HullWhiteParams::constant(kappa, sigma)?;
        let mut floating = 0.0;
        for &(start, end, pay, tau, reset) in &self.float {
            let adjustment = hw1f_delayed_coupon_adjustment(
                &model,
                t,
                start,
                end,
                pay,
                if self.compounded {
                    CouponAccumulation::Continuous
                } else {
                    CouponAccumulation::Term { fixing: reset }
                },
            )?;
            floating +=
                (bond(start)? / bond(end)? * adjustment - 1.0 + self.spread * tau) * bond(pay)?;
        }
        let swap_rate = floating / annuity;
        let payoff_annuity = match self.payoff {
            PayoffAnnuity::ParYield { payments_per_year } => {
                // Extreme short-rate tree states where 1 + S/m <= 0 have no
                // finite par-yield compounding factor. Those states carry
                // zero par-yield annuity.
                par_yield_annuity(self.fixed.len(), payments_per_year, swap_rate).unwrap_or(0.0)
                    * bond(self.cash_settlement_time)?
            }
            PayoffAnnuity::ZeroCoupon => {
                self.fixed.iter().map(|&(_, tau)| tau).sum::<f64>() * bond(self.horizon())?
            }
            PayoffAnnuity::FixedLeg => annuity,
        };
        let sign = match terms.option_type {
            OptionType::Call => 1.0,
            OptionType::Put => -1.0,
        };
        Ok((
            swap_rate,
            annuity,
            sign * (swap_rate - terms.strike),
            payoff_annuity,
        ))
    }
}

pub(crate) struct PreparedHwExerciseCashflows {
    /// Distinct `(ln A(t, T), B(t, T))` pairs needed on this exercise date.
    bond_coeffs: Vec<(f64, f64)>,
    /// Fixed coupons as `(pay_bond_idx, tau)`.
    fixed: Vec<(usize, f64)>,
    /// Floating coupons as `(start_idx, end_idx, pay_idx, spread * tau, adjustment)`.
    float: Vec<(usize, usize, usize, f64, f64)>,
    payoff: PayoffAnnuity,
    payoff_bond_idx: Option<usize>,
    total_fixed_tau: f64,
}

impl PreparedHwExerciseCashflows {
    /// Evaluate swap rate, fixed-leg annuity, and floored exercise payoff for a
    /// simulated instantaneous short rate `r_t`.
    #[inline]
    pub(crate) fn evaluate_rate(
        &self,
        r_t: f64,
        terms: HwExerciseTerms,
    ) -> Result<(f64, f64, f64)> {
        if !r_t.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "Hull-White short rate must be finite".into(),
            ));
        }
        let mut stack_bonds = [0.0_f64; 32];
        let mut heap_bonds = Vec::new();
        let bonds: &mut [f64] = if self.bond_coeffs.len() <= stack_bonds.len() {
            &mut stack_bonds[..self.bond_coeffs.len()]
        } else {
            heap_bonds.resize(self.bond_coeffs.len(), 0.0);
            heap_bonds.as_mut_slice()
        };
        for (dst, &(ln_a, b)) in bonds.iter_mut().zip(&self.bond_coeffs) {
            let price = (ln_a - b * r_t).exp();
            if !price.is_finite() || price <= 0.0 {
                return Err(finstack_quant_core::Error::Internal(
                    "Hull-White reconstructed bond price must be positive and finite".into(),
                ));
            }
            *dst = price;
        }

        let mut annuity = 0.0;
        for &(pay_idx, tau) in &self.fixed {
            annuity += tau * bonds[pay_idx];
        }
        if annuity <= 0.0 {
            return Ok((0.0, 0.0, 0.0));
        }
        let mut floating = 0.0;
        for &(start_idx, end_idx, pay_idx, spread_tau, adjustment) in &self.float {
            floating += (bonds[start_idx] / bonds[end_idx] * adjustment - 1.0 + spread_tau)
                * bonds[pay_idx];
        }
        let swap_rate = floating / annuity;
        let payoff_annuity = match self.payoff {
            PayoffAnnuity::ParYield { payments_per_year } => {
                let settle = self.payoff_bond_idx.map_or(1.0, |idx| bonds[idx]);
                par_yield_annuity(self.fixed.len(), payments_per_year, swap_rate).unwrap_or(0.0)
                    * settle
            }
            PayoffAnnuity::ZeroCoupon => {
                let horizon_df = self.payoff_bond_idx.map_or(1.0, |idx| bonds[idx]);
                self.total_fixed_tau * horizon_df
            }
            PayoffAnnuity::FixedLeg => annuity,
        };
        let sign = match terms.option_type {
            OptionType::Call => 1.0,
            OptionType::Put => -1.0,
        };
        let moneyness = sign * (swap_rate - terms.strike);
        Ok((
            swap_rate,
            annuity,
            moneyness.max(0.0) * payoff_annuity * terms.notional,
        ))
    }
}

pub(crate) struct HwExerciseNode<'a> {
    pub tree: &'a HullWhiteTree,
    pub step: usize,
    pub index: usize,
    pub discount: &'a dyn Discounting,
}

/// Par-yield cash-settlement annuity of a fixed leg, valued on the settlement
/// date.
///
/// The ISDA par-yield cash price discounts a level annuity of `1/m` per
/// period at the settlement swap rate itself, compounded at the fixed-leg
/// frequency:
///
/// ```text
/// A(S) = Σᵢ₌₁ⁿ (1/m) / (1 + S/m)ⁱ = (1 − (1 + S/m)^{−n}) / S
/// ```
///
/// `n` is the number of fixed-leg payment periods, not a day-count year
/// fraction times `m`: an annual ACT/360 leg over five years has five
/// periods, although its accruals sum to 5.07.
///
/// # Arguments
///
/// * `periods` - Number of fixed-leg payment periods `n`.
/// * `payments_per_year` - Fixed-leg payment frequency `m`.
/// * `swap_rate` - Settlement swap rate `S` as a decimal.
pub(crate) fn par_yield_annuity(
    periods: usize,
    payments_per_year: f64,
    swap_rate: f64,
) -> Result<f64> {
    crate::cms_common::par_annuity(
        swap_rate,
        periods as f64 / payments_per_year,
        payments_per_year,
    )
}

/// Immediate exercise amount floored at zero on a live Bermudan exercise date.
///
/// The exercise engines model strictly future decision dates. When `as_of` is
/// itself a live exercise date the holder can still exercise that day, so the
/// option is worth the larger of exercising now and continuing. Exercising at
/// model time zero is deterministic: every bond price is a discount factor of
/// today's curve, so no model volatility enters and all engines agree.
///
/// # Arguments
///
/// * `swaption` - Bermudan swaption whose lockout-filtered exercise schedule
///   and underlying legs define the exercise.
/// * `discount` - Discount curve of the single-curve valuation.
/// * `as_of` - Valuation date already checked against the effective schedule.
///
/// # Errors
///
/// Returns an error when the underlying legs cannot be scheduled or the curve
/// cannot be re-based to `as_of`.
pub(super) fn exercise_today_value(
    swaption: &crate::swaption::BermudanSwaption,
    discount: &dyn Discounting,
    as_of: Date,
) -> Result<f64> {
    let flows = HwSwaptionCashflows::bermudan(swaption, as_of, as_of)?;
    let curve = finstack_quant_models::rates::clock::ModelDiscountCurve::new(discount, as_of)?;
    let terms = HwExerciseTerms {
        strike: swaption.strike_f64()?,
        notional: swaption.notional.amount(),
        option_type: swaption.option_type,
    };
    // Zero volatility switches every convexity adjustment off; the
    // mean-reversion argument is then irrelevant.
    let (_, _, exercise_today) =
        flows.evaluate(0.0, 1.0, 0.0, |maturity| curve.get_df(maturity), terms)?;
    Ok(exercise_today)
}

#[derive(Clone, Copy)]
pub(crate) struct HwExerciseTerms {
    pub strike: f64,
    pub notional: f64,
    pub option_type: OptionType,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exercise_evaluation_propagates_bond_errors_without_zero_substitution() {
        let flows = HwSwaptionCashflows {
            fixed: vec![(2.0, 1.0)],
            payoff: PayoffAnnuity::FixedLeg,
            float: vec![],
            spread: 0.0,
            compounded: false,
            cash_settlement_time: 1.0,
        };
        let terms = HwExerciseTerms {
            strike: 0.03,
            notional: 1.0,
            option_type: OptionType::Call,
        };
        let error = flows
            .evaluate(
                1.0,
                0.1,
                0.01,
                |_| {
                    Err(finstack_quant_core::Error::Validation(
                        "broken exercise curve".into(),
                    ))
                },
                terms,
            )
            .expect_err("curve failure");
        assert_eq!(error.kind(), finstack_quant_core::ErrorKind::Validation);
        assert!(error.to_string().contains("broken exercise curve"));
    }

    #[test]
    fn prepared_affine_matches_direct_evaluate_across_short_rates() {
        let flows = HwSwaptionCashflows {
            fixed: vec![(2.0, 1.0), (3.0, 1.0), (4.0, 1.0)],
            payoff: PayoffAnnuity::FixedLeg,
            float: vec![
                (1.0, 2.0, 2.0, 1.0, 1.0),
                (2.0, 3.0, 3.0, 1.0, 2.0),
                (3.0, 4.0, 4.0, 1.0, 3.0),
            ],
            spread: 0.0025,
            compounded: false,
            cash_settlement_time: 1.0,
        };
        let (t, kappa, sigma) = (1.0, 0.03, 0.01);
        let as_of = time::macros::date!(2025 - 01 - 01);
        let curve =
            finstack_quant_core::market_data::term_structures::DiscountCurve::builder("KINK")
                .base_date(as_of)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .knots([
                    (0.0, 1.0),
                    (t, 0.9607894391523232),
                    (4.0, 0.8025187979624785),
                ])
                .build()
                .expect("dated curve");
        let params = HullWhiteCalibrationParams { kappa, sigma };
        let forward = Hw1fTermForward::new(params.try_into().expect("model"), &curve, as_of)
            .expect("term forward");
        let terms = HwExerciseTerms {
            strike: 0.042,
            notional: 10_000_000.0,
            option_type: OptionType::Call,
        };
        let prepared = flows
            .prepare_affine(t, params, &forward)
            .expect("prepare affine");

        // Offline affine bonds (Brigo & Mercurio, 2006 §3.3.1,
        // 2026-12-16), using the 4% left forward at the curve kink.
        // Each row pins the decimal swap rate, annuity and USD exercise.
        for (r_t, bonds, rate, annuity, exercise) in [
            (
                -0.01,
                [
                    1.,
                    0.9892683448022472,
                    0.977141547388163,
                    0.9637229528041684,
                ],
                0.014880683441640579,
                2.9301328449945787,
                0.,
            ),
            (
                0.02,
                [
                    1.,
                    0.9604588680304802,
                    0.9218624766198895,
                    0.8842457707609659,
                ],
                0.04434038355484597,
                2.766567115411336,
                64748.28180286341,
            ),
            (
                0.04,
                [
                    1.,
                    0.9417201786282012,
                    0.8867582617299549,
                    0.834936634713392,
                ],
                0.06447433018665852,
                2.663415075071548,
                598584.6982128185,
            ),
            (
                0.075,
                [
                    1.,
                    0.9098028878586955,
                    0.8285117615718652,
                    0.755169493093056,
                ],
                0.10068811466719607,
                2.493484142523617,
                1463378.832772611,
            ),
        ] {
            let direct = flows
                .evaluate(
                    t,
                    kappa,
                    sigma,
                    |maturity| {
                        Ok(bonds[[1., 2., 3., 4.]
                            .iter()
                            .position(|&t| t == maturity)
                            .expect("fixture maturity")])
                    },
                    terms,
                )
                .expect("direct evaluate");
            let cached = prepared
                .evaluate_rate(r_t, terms)
                .expect("prepared evaluate");
            for actual in [direct, cached] {
                assert!((actual.0 - rate).abs() < 1e-12);
                assert!((actual.1 - annuity).abs() < 1e-12);
                assert!((actual.2 - exercise).abs() < 1e-8);
            }
        }
    }

    #[test]
    fn par_yield_cash_claim_discounts_from_effective_date_to_exercise() {
        let exercise = 0.5;
        let terms = HwExerciseTerms {
            strike: 0.02,
            notional: 1_000_000.0,
            option_type: OptionType::Call,
        };
        // One-period par-yield cash claims discounted on a 5% flat
        // continuous curve, immediate and deferred by one year (USD).
        for (start, end, start_df, end_df, expected) in [
            (0.5, 1.5, 1., 0.951229424500714, 29_745.987_009_271_714),
            (
                1.5,
                2.5,
                0.951229424500714,
                0.9048374180359595,
                28_295.258_104_035_25,
            ),
        ] {
            let flows = HwSwaptionCashflows {
                fixed: vec![(end, 1.0)],
                payoff: PayoffAnnuity::ParYield {
                    payments_per_year: 1.0,
                },
                float: vec![(start, end, end, 1.0, start)],
                spread: 0.0,
                compounded: false,
                cash_settlement_time: start,
            };
            let actual = flows
                .evaluate(
                    exercise,
                    0.1,
                    0.0,
                    |date| {
                        Ok(if date == start {
                            start_df
                        } else {
                            assert_eq!(date, end);
                            end_df
                        })
                    },
                    terms,
                )
                .expect("valid exercise bonds")
                .2;
            assert!((actual - expected).abs() < 1e-8);
        }
    }

    #[test]
    fn deferred_floating_payment_matches_integrated_gaussian_covariance() {
        let (t, start, end, pay) = (1.0_f64, 2.0_f64, 3.0_f64, 3.2_f64);
        let (kappa, sigma) = (0.05_f64, 0.02_f64);
        let terms = HwExerciseTerms {
            strike: 0.0,
            notional: 1.0,
            option_type: OptionType::Call,
        };
        // Offline midpoint integration of the Brownian loading products
        // (20,000 panels, 2026-12-16). Unit payoff at 3% continuous.
        for (compounded, expected) in [(false, 0.029377763156843845), (true, 0.029341237945945692)]
        {
            let flows = HwSwaptionCashflows {
                fixed: vec![(pay, 1.0)],
                payoff: PayoffAnnuity::FixedLeg,
                float: vec![(start, end, pay, 1.0, start)],
                spread: 0.001,
                compounded,
                cash_settlement_time: start,
            };
            let actual = flows
                .evaluate(
                    t,
                    kappa,
                    sigma,
                    |maturity| {
                        Ok(match maturity {
                            2. => 0.9704455335485082,
                            3. => 0.9417645335842487,
                            3.2 => 0.9361308642916188,
                            _ => unreachable!("unknown cashflow maturity"),
                        })
                    },
                    terms,
                )
                .expect("valid exercise bonds")
                .2;
            assert!(
                (actual - expected).abs() < 1e-11,
                "compounded={compounded}: actual={actual}, expected={expected}"
            );
        }
    }
}
