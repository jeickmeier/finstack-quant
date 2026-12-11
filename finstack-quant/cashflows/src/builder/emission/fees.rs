//! Fee cashflow emission (periodic and fixed fees on the builder pipeline).

use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

use crate::builder::compiler::PeriodicFee;
use crate::builder::specs::{FeeAccrualBasis, FeeBase};
use finstack_quant_core::decimal::f64_to_decimal;

/// Conversion factor from basis points to rate (1 bp = 0.0001).
const BP_TO_RATE: Decimal = Decimal::from_parts(1, 0, 0, false, 4);

fn checked_fee_amount(
    base: Decimal,
    bp: Decimal,
    year_fraction: Decimal,
) -> finstack_quant_core::Result<Decimal> {
    let mut factors = [base, bp, BP_TO_RATE, year_fraction];
    // Pair the largest and smallest magnitudes before each multiplication.
    // This avoids overflowing a large notional/quote product or rounding a
    // tiny rate/accrual factor to zero when the final fee is representable.
    for remaining in (2..=factors.len()).rev() {
        factors[..remaining].sort_by_key(|factor| factor.abs());
        factors[0] = factors[0]
            .checked_mul(factors[remaining - 1])
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "periodic fee amount exceeds Decimal range".into(),
                )
            })?;
    }
    Ok(factors[0])
}

/// Emit fee cashflows on a specific date.
///
/// Processes periodic fees (based on drawn/undrawn balances) that accrue on
/// the given date. Fixed fees are emitted by the caller, not here.
///
/// For periodic fees, computes the fee amount as `base * bp * year_fraction`
/// where base is either the drawn balance or the undrawn balance (commitment - outstanding).
///
/// When a fee's `accrual_basis` is `PointInTime`, the outstanding balance is
/// sampled at the period's accrual start from `outstanding_history` (falling
/// back to the live `outstanding` only when no history exists). With
/// `TimeWeightedAverage`, each constant-balance interval uses the contractual
/// day count and emits its own accrual metadata. This preserves leap-year,
/// intraperiod balance changes, and undrawn-limit clipping semantics.
///
/// Any non-zero fee amount is emitted; negative fees (rebates) are preserved
/// as negative cashflows.
pub(in crate::builder) fn emit_fees_on(
    d: Date,
    periodic_fees: &[PeriodicFee],
    cursors: &mut [usize],
    outstanding: Decimal,
    outstanding_history: &[(Date, Decimal)],
    ccy: Currency,
    new_flows: &mut Vec<CashFlow>,
) -> finstack_quant_core::Result<()> {
    if periodic_fees.is_empty() {
        return Ok(());
    }
    for (pf, cursor) in periodic_fees.iter().zip(cursors.iter_mut()) {
        while *cursor < pf.periods.len() && pf.periods[*cursor].period.accrual_end < d {
            *cursor += 1;
        }
        if pf
            .periods
            .get(*cursor)
            .is_none_or(|entry| entry.period.accrual_end != d)
        {
            continue;
        }
        let rate = pf.bp.as_f64() * 1e-4;
        while let Some(entry) = pf.periods.get(*cursor) {
            if entry.period.accrual_end != d {
                break;
            }
            *cursor += 1;
            let period = &entry.period;
            let segments = if pf.accrual_basis == FeeAccrualBasis::PointInTime {
                if period.accrual_start < period.accrual_end {
                    let bal = super::balances::balance_at(
                        outstanding_history,
                        period.accrual_start,
                        outstanding,
                    );
                    super::balances::BalanceSegments::Single([(
                        period.accrual_start,
                        period.accrual_end,
                        bal,
                    )])
                } else {
                    super::balances::BalanceSegments::Empty
                }
            } else {
                super::balances::balance_segments(
                    outstanding_history,
                    period.accrual_start,
                    period.accrual_end,
                    outstanding,
                )
            };
            let seg_slice = segments.as_slice();
            if seg_slice.is_empty() {
                continue;
            }
            let is_known_regular =
                !entry.is_stub && pf.schedule.roll_rule == crate::builder::specs::RollRule::None;
            let base_ctx = crate::builder::periods::period_day_count_context(
                period,
                pf.calendar,
                crate::builder::periods::AccrualConventions {
                    grid_anchor: (pf.schedule.day_count == DayCount::ActActIsma)
                        .then_some(pf.grid_anchor),
                    is_known_regular,
                    ..crate::builder::periods::AccrualConventions::from_schedule(&pf.schedule)
                },
                false,
            )?;
            let full_period = (period.accrual_start, period.accrual_end);
            for &(accrual_start, accrual_end, effective_outstanding) in seg_slice {
                let is_termination_date = pf.terminal_accrual_end == Some(accrual_end);
                let day_count_ctx = finstack_quant_core::dates::DayCountContext {
                    end_is_termination_date: Some(is_termination_date),
                    ..base_ctx
                };
                let yf = if pf.schedule.day_count == DayCount::ActActIsma {
                    crate::builder::date_generation::icma_sliced_year_fraction(
                        accrual_start,
                        accrual_end,
                        day_count_ctx,
                        Some(pf.schedule.end_of_month),
                        Some(pf.grid_anchor),
                    )?
                } else {
                    crate::builder::periods::contractual_accrual(
                        pf.schedule.day_count,
                        full_period,
                        accrual_start,
                        accrual_end,
                        day_count_ctx,
                    )?
                };

                let base_amt = match &pf.base {
                    FeeBase::Drawn => effective_outstanding,
                    FeeBase::Undrawn { commitment } => {
                        if commitment.currency() != ccy {
                            return Err(finstack_quant_core::Error::Validation(
                                "undrawn fee commitment currency must match the cashflow currency"
                                    .to_string(),
                            ));
                        }
                        let commitment_dec = commitment.amount_decimal();
                        (commitment_dec - effective_outstanding).max(Decimal::ZERO)
                    }
                };

                let yf_dec = f64_to_decimal(yf)?;
                let fee_amt_dec = if base_amt.is_zero() || pf.bp.is_zero() || yf_dec.is_zero() {
                    Decimal::ZERO
                } else {
                    checked_fee_amount(base_amt, pf.bp, yf_dec)?
                };

                if !fee_amt_dec.is_zero() {
                    let accrual = crate::builder::schedule_cashflow_accrual(
                        accrual_start,
                        accrual_end,
                        pf.schedule.day_count,
                        None,
                        super::accrual_context_state(
                            &pf.schedule,
                            day_count_ctx.coupon_period,
                            is_termination_date,
                        )?,
                        pf.grid_anchor,
                        pf.schedule.end_of_month,
                    )?;
                    new_flows.push(
                        CashFlowParams::new(
                            period.payment_date,
                            None,
                            Money::from_decimal(fee_amt_dec, ccy),
                            CFKind::Fee,
                            yf,
                            Some(rate),
                        )
                        .with_accrual(accrual)
                        .build()?,
                    );
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::compiler::PeriodicFee;
    use crate::builder::periods::SchedulePeriod;
    use crate::builder::specs::{FeeAccrualBasis, FeeBase, ScheduleParams};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};
    use rust_decimal_macros::dec;
    use time::Month;

    /// Helper to build a simple PeriodicFee with one period.
    fn make_periodic_fee(
        accrual_start: Date,
        accrual_end: Date,
        payment_date: Date,
        bp: Decimal,
        accrual_basis: FeeAccrualBasis,
        base: FeeBase,
    ) -> PeriodicFee {
        let period = SchedulePeriod {
            accrual_start,
            accrual_end,
            payment_date,
            reset_date: None,
            accrual_year_fraction: 0.0,
            unadjusted_start: accrual_start,
            unadjusted_end: accrual_end,
        };
        PeriodicFee {
            grid_anchor: accrual_start,
            schedule: ScheduleParams {
                frequency: Tenor::quarterly(),
                day_count: DayCount::Act360,
                business_day_convention: BusinessDayConvention::ModifiedFollowing,
                calendar_id: "weekends_only".into(),
                stub: finstack_quant_core::dates::StubKind::ShortBack,
                end_of_month: false,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
                roll_rule: crate::builder::RollRule::None,
            },
            base,
            bp,
            calendar: finstack_quant_core::dates::calendar_by_id_strict("weekends_only")
                .expect("weekends_only calendar should resolve"),
            periods: vec![crate::builder::date_generation::CompiledPeriod {
                period,
                is_stub: false,
            }],
            accrual_basis,
            terminal_accrual_end: Some(accrual_end),
        }
    }

    #[test]
    fn b14_fee_uses_contract_daycount_on_each_balance_segment() {
        let start = time::macros::date!(2023 - 12 - 01);
        let event = time::macros::date!(2023 - 12 - 31);
        let end = time::macros::date!(2024 - 03 - 01);
        let mut fee = make_periodic_fee(
            start,
            end,
            end,
            dec!(50),
            FeeAccrualBasis::TimeWeightedAverage,
            FeeBase::Drawn,
        );
        fee.schedule.day_count = DayCount::ActAct;
        let mut flows = Vec::new();
        emit_fees_on(
            end,
            &[fee],
            &mut [0],
            Decimal::ZERO,
            &[(start, dec!(1000000)), (event, Decimal::ZERO)],
            Currency::USD,
            &mut flows,
        )
        .expect("valid fee accrual");
        let amount: f64 = flows.iter().map(|flow| flow.get_amount().amount()).sum();
        assert!((amount - 1_000_000.0 * 0.005 * 30.0 / 365.0).abs() < 1e-8);
    }

    #[test]
    fn point_in_time_matches_original_behavior() {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;

        let pf = make_periodic_fee(
            start,
            end,
            payment,
            dec!(50),
            FeeAccrualBasis::PointInTime,
            FeeBase::Drawn,
        );

        let outstanding = dec!(1000000);
        let history: Vec<(Date, Decimal)> = Vec::new();
        let mut flows = Vec::new();

        emit_fees_on(
            payment,
            &[pf],
            &mut [0],
            outstanding,
            &history,
            Currency::USD,
            &mut flows,
        )
        .expect("valid date");

        assert_eq!(flows.len(), 1);
        let fee = flows[0].get_amount().amount();
        assert!((fee - 1250.0).abs() < 0.01, "Expected ~1250.0, got {}", fee);
        let accrual = flows[0]
            .get_accrual()
            .as_ref()
            .expect("periodic fee should own its accrual metadata");
        assert_eq!((accrual.get_start(), accrual.get_end()), (start, end));
        assert_eq!(accrual.get_day_count(), DayCount::Act360);
    }

    #[test]
    fn twa_with_constant_outstanding_matches_point_in_time() {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;
        let outstanding = dec!(1000000);

        let history: Vec<(Date, Decimal)> = vec![(start, outstanding)];

        let pf_pit = make_periodic_fee(
            start,
            end,
            payment,
            dec!(50),
            FeeAccrualBasis::PointInTime,
            FeeBase::Drawn,
        );
        let mut flows_pit = Vec::new();
        emit_fees_on(
            payment,
            &[pf_pit],
            &mut [0],
            outstanding,
            &history,
            Currency::USD,
            &mut flows_pit,
        )
        .expect("valid date");

        let pf_twa = make_periodic_fee(
            start,
            end,
            payment,
            dec!(50),
            FeeAccrualBasis::TimeWeightedAverage,
            FeeBase::Drawn,
        );
        let mut flows_twa = Vec::new();
        emit_fees_on(
            payment,
            &[pf_twa],
            &mut [0],
            outstanding,
            &history,
            Currency::USD,
            &mut flows_twa,
        )
        .expect("valid date");

        assert_eq!(flows_pit.len(), 1);
        assert_eq!(flows_twa.len(), 1);
        assert!(
            (flows_pit[0].get_amount().amount() - flows_twa[0].get_amount().amount()).abs() < 1e-10,
            "PIT={} vs TWA={}",
            flows_pit[0].get_amount().amount(),
            flows_twa[0].get_amount().amount()
        );
    }

    #[test]
    fn twa_with_varying_outstanding_computes_weighted_average() {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let mid = Date::from_calendar_date(2025, Month::February, 14).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;

        let history: Vec<(Date, Decimal)> = vec![(start, dec!(1000000)), (mid, dec!(500000))];

        let pf = make_periodic_fee(
            start,
            end,
            payment,
            dec!(50),
            FeeAccrualBasis::TimeWeightedAverage,
            FeeBase::Drawn,
        );

        let mut flows = Vec::new();
        emit_fees_on(
            payment,
            &[pf],
            &mut [0],
            dec!(500000),
            &history,
            Currency::USD,
            &mut flows,
        )
        .expect("valid date");

        assert_eq!(flows.len(), 2);
        let fee: f64 = flows.iter().map(|flow| flow.get_amount().amount()).sum();
        let expected_twa = (1_000_000.0 * 30.0 + 500_000.0 * 60.0) / 90.0;
        let expected_fee = expected_twa * 0.005 * (90.0 / 360.0);
        assert!(
            (fee - expected_fee).abs() < 0.02,
            "Expected ~{:.2}, got {:.2}",
            expected_fee,
            fee
        );
    }

    #[test]
    fn twa_undrawn_base_uses_weighted_average() {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let mid = Date::from_calendar_date(2025, Month::February, 14).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;
        let commitment = 2_000_000.0;

        let history: Vec<(Date, Decimal)> = vec![(start, dec!(1000000)), (mid, dec!(500000))];

        let pf = make_periodic_fee(
            start,
            end,
            payment,
            dec!(50),
            FeeAccrualBasis::TimeWeightedAverage,
            FeeBase::Undrawn {
                commitment: Money::new(commitment, Currency::USD).expect("valid money fixture"),
            },
        );

        let mut flows = Vec::new();
        emit_fees_on(
            payment,
            &[pf],
            &mut [0],
            dec!(500000),
            &history,
            Currency::USD,
            &mut flows,
        )
        .expect("valid date");

        assert_eq!(flows.len(), 2);
        let twa_outstanding = (1_000_000.0 * 30.0 + 500_000.0 * 60.0) / 90.0;
        let undrawn = commitment - twa_outstanding;
        let expected_fee = undrawn * 0.005 * (90.0 / 360.0);
        let fee: f64 = flows.iter().map(|flow| flow.get_amount().amount()).sum();
        assert!(
            (fee - expected_fee).abs() < 0.02,
            "Expected ~{:.2}, got {:.2}",
            expected_fee,
            fee
        );
    }

    #[test]
    fn point_in_time_uses_period_start_balance_on_amortizing_schedule() {
        // The balance amortizes from 1,000,000 (period start) to 800,000 (live
        // balance on the payment date). PointInTime must price off the
        // period-start balance, not the post-amortization payment-date balance.
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;

        let history: Vec<(Date, Decimal)> = vec![(start, dec!(1000000))];

        let pf = make_periodic_fee(
            start,
            end,
            payment,
            dec!(50),
            FeeAccrualBasis::PointInTime,
            FeeBase::Drawn,
        );

        let mut flows = Vec::new();
        emit_fees_on(
            payment,
            &[pf],
            &mut [0],
            dec!(800000), // live balance after same-date amortization
            &history,
            Currency::USD,
            &mut flows,
        )
        .expect("valid fee inputs");

        assert_eq!(flows.len(), 1);
        let fee = flows[0].get_amount().amount();
        // 1,000,000 * 50bp * 90/360 = 1250.0 (golden, period-start base)
        assert!(
            (fee - 1250.0).abs() < 0.01,
            "PointInTime fee must use period-start balance: expected 1250.0, got {fee}"
        );
    }

    #[test]
    fn negative_periodic_fee_emitted_as_rebate() {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;

        let history: Vec<(Date, Decimal)> = vec![(start, dec!(1000000))];

        let pf = make_periodic_fee(
            start,
            end,
            payment,
            dec!(-50), // negative bp: rebate
            FeeAccrualBasis::PointInTime,
            FeeBase::Drawn,
        );

        let mut flows = Vec::new();
        emit_fees_on(
            payment,
            &[pf],
            &mut [0],
            dec!(1000000),
            &history,
            Currency::USD,
            &mut flows,
        )
        .expect("valid fee inputs");

        assert_eq!(flows.len(), 1, "negative fee must not be dropped");
        let fee = flows[0].get_amount().amount();
        assert!(
            (fee + 1250.0).abs() < 0.01,
            "Expected -1250.0 rebate, got {fee}"
        );
    }
}
