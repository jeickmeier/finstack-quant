//! Reserve-account mechanics for collateral draws and reserve interest.
//!
//! The deal reserve account funds every collateral draw (revolver utilization
//! increases, delayed-draw term-loan draws, LEQ draws at default). Draws that
//! exceed the reserve are funded from the period's principal collections, and
//! anything still short is recorded as unfunded. Revolver repayments replenish
//! the reserve toward `reserve_target` before counting as principal. The
//! reserve earns `reserve_account_rate` on its opening balance each period,
//! routed per [`ReserveInterestDestination`].

use super::state::SimulationState;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::money::Money;

use super::*;
use crate::structured_credit::types::ReserveInterestDestination;

/// Cash used to fund one period's collateral draws, by source.
#[derive(Debug, Clone, Copy)]
pub(super) struct DrawFunding {
    /// Drawn down from the reserve account.
    pub(super) from_reserve: Money,
    /// Taken from this period's principal collections.
    pub(super) from_principal: Money,
    /// Requested but not fundable this period.
    pub(super) unfunded: Money,
}

/// Fund the collateral draws requested this period.
///
/// Debits the reserve first, then the supplied principal collections, and
/// records the remainder as unfunded on the state. The caller applies the
/// funded amount (`from_reserve + from_principal`) to the drawing
/// instruments' balances and reports `from_principal` on the period flows so
/// the engine keeps it out of the waterfall.
///
/// # Arguments
///
/// * `state` - Simulation state whose reserve balance is debited.
/// * `requested` - Total draws requested by the collateral this period.
/// * `principal_collections` - Scheduled principal plus prepayments collected
///   this period, available to fund draws after the reserve is exhausted.
pub(super) fn fund_collateral_draws(
    state: &mut SimulationState,
    requested: Money,
    principal_collections: Money,
) -> Result<DrawFunding> {
    let ccy = state.currency;
    let requested_amt = requested.amount().max(0.0);
    let from_reserve = requested_amt.min(state.reserve_balance.amount().max(0.0));
    let remaining = requested_amt - from_reserve;
    let from_principal = remaining.min(principal_collections.amount().max(0.0));
    let unfunded = remaining - from_principal;

    let from_reserve = Money::from_model_value(from_reserve, ccy)?;
    let from_principal = Money::from_model_value(from_principal, ccy)?;
    let unfunded = Money::from_model_value(unfunded, ccy)?;

    state.reserve_balance = state.reserve_balance.checked_sub(from_reserve)?;
    state.draws_from_reserve = state.draws_from_reserve.checked_add(from_reserve)?;
    state.draws_from_principal = state.draws_from_principal.checked_add(from_principal)?;
    state.cumulative_unfunded_draws = state.cumulative_unfunded_draws.checked_add(unfunded)?;

    Ok(DrawFunding {
        from_reserve,
        from_principal,
        unfunded,
    })
}

/// Replenish the reserve from revolver repayments, up to `reserve_target`.
///
/// Returns the amount diverted, which the caller reports on the period flows
/// so the engine keeps it out of the waterfall. No-op without a target.
///
/// # Arguments
///
/// * `state` - Simulation state whose reserve balance is credited.
/// * `repayments` - Revolver principal repaid this period.
pub(super) fn replenish_reserve_from_repayments(
    state: &mut SimulationState,
    repayments: Money,
) -> Result<Money> {
    let ccy = state.currency;
    let Some(target) = state.pool.reserve_target else {
        return Ok(Money::from((0_i64, ccy)));
    };
    let room = (target.amount() - state.reserve_balance.amount()).max(0.0);
    let diverted = Money::from_model_value(repayments.amount().max(0.0).min(room), ccy)?;
    state.reserve_balance = state.reserve_balance.checked_add(diverted)?;
    state.reserve_replenished = state.reserve_replenished.checked_add(diverted)?;
    Ok(diverted)
}

/// Interest earned by the reserve over `[period_start, pay_date]` on its
/// opening balance: simple ACT/360 at `reserve_account_rate`.
///
/// # Arguments
///
/// * `state` - Simulation state supplying the opening reserve balance and rate.
/// * `period_start` - Accrual start of the legal period.
/// * `pay_date` - Payment date of the legal period.
pub(super) fn reserve_interest_amount(
    state: &SimulationState,
    period_start: Date,
    pay_date: Date,
) -> Result<Money> {
    let rate = state.pool.reserve_account_rate;
    let balance = state.reserve_balance.amount();
    if rate <= 0.0 || balance <= 0.0 || pay_date <= period_start {
        return Ok(Money::from((0_i64, state.currency)));
    }
    let accrual =
        DayCount::Act360.year_fraction(period_start, pay_date, DayCountContext::default())?;
    Money::from_model_value(balance * rate * accrual, state.currency)
}

/// Reserve interest routed for one period.
#[derive(Debug, Clone, Copy)]
pub(super) struct ReserveInterest {
    /// Portion that enters the waterfall as interest proceeds.
    pub(super) to_waterfall: Money,
}

/// Route the period's reserve interest per the pool's destination.
///
/// `Waterfall` returns the amount as interest proceeds; `Tranche` pays it
/// directly to the named tranche (recorded on its interest flows, outside the
/// waterfall and the interest-coverage numerator); `Retain` capitalizes it
/// into the reserve.
///
/// # Arguments
///
/// * `state` - Simulation state receiving the routed cash.
/// * `amount` - Interest computed by [`reserve_interest_amount`].
/// * `pay_date` - Date the interest is credited or paid.
pub(super) fn route_reserve_interest(
    state: &mut SimulationState,
    amount: Money,
    pay_date: Date,
) -> Result<ReserveInterest> {
    let zero = Money::from((0_i64, state.currency));
    if amount.amount() <= 0.0 {
        return Ok(ReserveInterest { to_waterfall: zero });
    }
    state.reserve_interest_paid.push((pay_date, amount));
    match &state.pool.reserve_interest_destination {
        ReserveInterestDestination::Waterfall => Ok(ReserveInterest {
            to_waterfall: amount,
        }),
        ReserveInterestDestination::Tranche { tranche_id } => {
            let res = state.results.get_mut(tranche_id.as_str()).ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "reserve_interest_destination names unknown tranche '{tranche_id}'"
                ))
            })?;
            res.cashflows.push((pay_date, amount));
            res.interest_flows.push((pay_date, amount));
            res.total_interest = res.total_interest.checked_add(amount)?;
            state.record_non_waterfall(NonWaterfallPayment::new(
                pay_date,
                tranche_id,
                NonWaterfallSource::ReserveInterest,
                amount,
                zero,
            ));
            Ok(ReserveInterest { to_waterfall: zero })
        }
        ReserveInterestDestination::Retain => {
            state.reserve_balance = state.reserve_balance.checked_add(amount)?;
            Ok(ReserveInterest { to_waterfall: zero })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structured_credit::types::TrancheSeniority;
    use crate::structured_credit::{
        AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
    };
    use finstack_quant_cashflows::builder::RateSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use time::macros::date;

    fn usd(amount: f64) -> Money {
        Money::new(amount, Currency::USD).expect("money")
    }

    fn pool(reserve: f64, rate: f64, target: Option<f64>) -> AssetPool {
        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            usd(10_000_000.0),
            0.06,
            date!(2030 - 01 - 01),
            DayCount::Thirty360,
        ));
        pool.reserve_account = usd(reserve);
        pool.reserve_account_rate = rate;
        pool.reserve_target = target.map(usd);
        pool
    }

    fn tranches() -> TrancheStructure {
        let senior = Tranche::new(
            "SENIOR",
            0.0,
            90.0,
            TrancheSeniority::Senior,
            usd(9_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(5, 2),
            },
            date!(2030 - 01 - 01),
        )
        .expect("senior");
        let equity = Tranche::new(
            "EQUITY",
            90.0,
            100.0,
            TrancheSeniority::Equity,
            usd(1_000_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            date!(2030 - 01 - 01),
        )
        .expect("equity");
        TrancheStructure::new(vec![senior, equity]).expect("tranches")
    }

    #[test]
    fn draws_fund_from_reserve_then_principal_then_unfunded() {
        let pool = pool(300_000.0, 0.0, None);
        let tranches = tranches();
        let mut state = SimulationState::new(
            &pool,
            &tranches,
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 01),
            6,
        )
        .expect("state");

        let funding =
            fund_collateral_draws(&mut state, usd(1_000_000.0), usd(500_000.0)).expect("funding");
        assert_eq!(funding.from_reserve, usd(300_000.0));
        assert_eq!(funding.from_principal, usd(500_000.0));
        assert_eq!(funding.unfunded, usd(200_000.0));
        assert_eq!(state.reserve_balance, usd(0.0));
        assert_eq!(state.draws_from_reserve, usd(300_000.0));
        assert_eq!(state.draws_from_principal, usd(500_000.0));
        assert_eq!(state.cumulative_unfunded_draws, usd(200_000.0));

        // A draw fully covered by the reserve leaves principal untouched.
        let covered = self::pool(2_000_000.0, 0.0, None);
        let mut state = SimulationState::new(
            &covered,
            &tranches,
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 01),
            6,
        )
        .expect("funded state");
        let funding =
            fund_collateral_draws(&mut state, usd(1_000_000.0), usd(500_000.0)).expect("funding");
        assert_eq!(funding.from_reserve, usd(1_000_000.0));
        assert_eq!(funding.from_principal, usd(0.0));
        assert_eq!(funding.unfunded, usd(0.0));
        assert_eq!(state.reserve_balance, usd(1_000_000.0));
    }

    #[test]
    fn repayments_replenish_the_reserve_up_to_target() {
        let pool = pool(0.0, 0.0, Some(300_000.0));
        let tranches = tranches();
        let mut state = SimulationState::new(
            &pool,
            &tranches,
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 01),
            6,
        )
        .expect("state");
        let diverted =
            replenish_reserve_from_repayments(&mut state, usd(450_000.0)).expect("replenish");
        assert_eq!(diverted, usd(300_000.0));
        assert_eq!(state.reserve_balance, usd(300_000.0));
        // At target nothing more is diverted.
        let diverted =
            replenish_reserve_from_repayments(&mut state, usd(450_000.0)).expect("replenish");
        assert_eq!(diverted, usd(0.0));

        // Without a target repayments are ordinary principal.
        let pool = pool_without_target();
        let mut state = SimulationState::new(
            &pool,
            &tranches,
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 01),
            6,
        )
        .expect("state");
        assert_eq!(
            replenish_reserve_from_repayments(&mut state, usd(450_000.0)).expect("replenish"),
            usd(0.0)
        );
    }

    fn pool_without_target() -> AssetPool {
        pool(0.0, 0.0, None)
    }

    /// Quarterly ACT/360 coupons. The revolver pays 6% on USD 10m
    /// drawn at closing, and the senior note pays 5% on USD 9m.
    fn revolver_deal(
        maturity: Date,
        draws: Vec<finstack_quant_valuations_fixed_income::revolving_credit::DrawRepayEvent>,
        reserve_rate: f64,
        destination: ReserveInterestDestination,
    ) -> StructuredCredit {
        use crate::structured_credit::{InstrumentCollateral, StandardDealParams};
        use finstack_quant_core::dates::Tenor;
        use finstack_quant_valuations_fixed_income::revolving_credit::{
            DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
        };
        let closing = date!(2024 - 01 - 01);
        let facility = RevolvingCredit::builder()
            .id(finstack_quant_core::types::InstrumentId::new("RCF"))
            .commitment(usd(15_000_000.0))
            .drawn(usd(10_000_000.0))
            .issue_date(closing)
            .maturity(maturity)
            .rate(RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            })
            .day_count(DayCount::Act360)
            .yield_basis(finstack_quant_valuations_core::metrics::returns::YieldBasis::Act360)
            .frequency(Tenor::quarterly())
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .fees(RevolvingCreditFees::flat(0.0, 0.0, 0.0).expect("zero fees"))
            .draw_repay_spec(DrawRepaySpec::Deterministic(draws))
            .discount_curve_id("USD-OIS".into())
            .recovery_rate(0.4)
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("facility");
        let mut pool = AssetPool::new("POOL", DealType::Clo, Currency::USD);
        pool.instruments = Some(InstrumentCollateral {
            revolvers: vec![facility],
            ..Default::default()
        });
        pool.reserve_account = usd(5_000_000.0);
        pool.reserve_account_rate = reserve_rate;
        pool.reserve_interest_destination = destination;
        let tranches = TrancheStructure::new(vec![
            Tranche::new(
                "EQ",
                0.0,
                10.0,
                TrancheSeniority::Equity,
                usd(1_000_000.0),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                maturity,
            )
            .expect("equity"),
            Tranche::new(
                "A",
                10.0,
                100.0,
                TrancheSeniority::Senior,
                usd(9_000_000.0),
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(5, 2),
                },
                maturity,
            )
            .expect("senior"),
        ])
        .expect("structure");
        let mut deal = StructuredCredit::new_standard(
            DealType::Clo,
            StandardDealParams {
                id: "RESERVE".into(),
                pool,
                tranches,
                closing_date: closing,
                maturity,
                discount_curve_id: "USD-OIS".into(),
                calendar_id: Some("nyse".into()),
            },
        )
        .expect("deal");
        deal.credit_model.prepayment_spec =
            finstack_quant_cashflows::builder::PrepaymentModelSpec::constant_cpr(0.0)
                .expect("valid model");
        deal.credit_model.default_spec =
            finstack_quant_cashflows::builder::DefaultModelSpec::constant_cdr(0.0)
                .expect("valid model");
        deal
    }

    #[test]
    fn collateral_draw_is_funded_from_the_reserve_and_conserves_value() {
        use finstack_quant_valuations_fixed_income::revolving_credit::DrawRepayEvent;
        let deal = revolver_deal(
            date!(2024 - 07 - 01),
            vec![DrawRepayEvent {
                date: date!(2024 - 05 - 01),
                amount: usd(1_000_000.0),
                is_draw: true,
            }],
            0.0,
            ReserveInterestDestination::Waterfall,
        );
        let run = deal
            .run_simulation(&MarketContext::new(), deal.closing_date)
            .expect("drawn run");
        let d = &run.diagnostics;
        assert_eq!(d.draws_from_reserve, usd(1_000_000.0));
        assert_eq!(d.draws_from_principal, usd(0.0));
        assert_eq!(d.unfunded_draws, usd(0.0));
        assert_eq!(
            d.reserve_balance_path,
            vec![
                (date!(2024 - 04 - 01), usd(5_000_000.0)),
                (date!(2024 - 07 - 01), usd(4_000_000.0))
            ]
        );
        assert_eq!(d.periods.len(), 2);
        assert_eq!(d.periods[0].pool_balance, usd(10_000_000.0));
        assert_eq!(d.periods[1].principal_collections, usd(11_000_000.0));
        assert_eq!(d.periods[1].pool_balance, usd(0.0));
        // Hand ACT/360 schedule with 61 days of additional drawn balance.
        // USD 11m repayment and USD 4m final reserve are distributed once.
        assert!((run.tranches["A"].total_interest.amount() - 227_500.0).abs() < 1e-6);
        assert!((run.tranches["EQ"].total_interest.amount() - 86_000.0).abs() < 1e-6);
        assert_eq!(run.tranches["A"].total_principal, usd(9_000_000.0));
        assert_eq!(run.tranches["EQ"].total_principal, usd(6_000_000.0));
    }

    #[test]
    fn draw_at_commitment_limit_repaid_before_maturity_replenishes_the_reserve() {
        use finstack_quant_valuations_fixed_income::revolving_credit::DrawRepayEvent;
        let mut deal = revolver_deal(
            date!(2024 - 07 - 01),
            vec![
                DrawRepayEvent {
                    date: date!(2024 - 02 - 01),
                    amount: usd(5_000_000.0),
                    is_draw: true,
                },
                DrawRepayEvent {
                    date: date!(2024 - 03 - 01),
                    amount: usd(15_000_000.0),
                    is_draw: false,
                },
            ],
            0.0,
            ReserveInterestDestination::Waterfall,
        );
        deal.pool.reserve_target = Some(usd(5_000_000.0));
        let run = deal
            .run_simulation(&MarketContext::new(), deal.closing_date)
            .expect("funded draw");
        let d = &run.diagnostics;
        assert_eq!(d.draws_from_reserve, usd(5_000_000.0));
        assert_eq!(d.reserve_replenished, usd(5_000_000.0));
        assert_eq!(d.unfunded_draws, usd(0.0));
        assert_eq!(d.periods[0].payment_date, date!(2024 - 04 - 01));
        assert_eq!(d.periods[0].pool_balance, usd(0.0));
        // The balance was USD 10m for January and USD 15m for February.
        assert!((d.periods[0].interest_collections.amount() - 124_166.666_666_666_67).abs() < 1e-6);
        assert_eq!(run.tranches["A"].total_principal, usd(9_000_000.0));
        assert_eq!(run.tranches["EQ"].total_principal, usd(6_000_000.0));
    }

    #[test]
    fn terminal_repayment_cannot_fund_its_own_draw() {
        use finstack_quant_valuations_fixed_income::revolving_credit::DrawRepayEvent;
        let mut deal = revolver_deal(
            date!(2024 - 07 - 01),
            vec![
                DrawRepayEvent {
                    date: date!(2024 - 02 - 01),
                    amount: usd(4_000_000.0),
                    is_draw: false,
                },
                DrawRepayEvent {
                    date: date!(2024 - 05 - 01),
                    amount: usd(9_000_000.0),
                    is_draw: true,
                },
            ],
            0.0,
            ReserveInterestDestination::Waterfall,
        );
        deal.pool.reserve_account = usd(0.0);
        // Only USD 6m of the terminal USD 15m repayment is opening par.
        let err = deal
            .run_simulation(&MarketContext::new(), deal.closing_date)
            .expect_err("unfunded draw");
        let msg = err.to_string();
        assert!(
            msg.contains("exceeds the reserve")
                && msg.contains("2024-05-01")
                && msg.contains("9000000.00"),
            "{msg}"
        );
    }

    #[test]
    fn production_waterfall_trap_cure_rebreach_conserves_interest() {
        use crate::structured_credit::{CoverageTrigger, TriggerConsequence};
        use finstack_quant_valuations_fixed_income::revolving_credit::DrawRepayEvent;

        let mut deal = revolver_deal(
            date!(2025 - 01 - 01),
            vec![
                DrawRepayEvent {
                    date: date!(2024 - 05 - 01),
                    amount: usd(3_000_000.0),
                    is_draw: true,
                },
                DrawRepayEvent {
                    date: date!(2024 - 08 - 01),
                    amount: usd(3_000_000.0),
                    is_draw: false,
                },
            ],
            0.0,
            ReserveInterestDestination::Waterfall,
        );
        deal.pool.reserve_target = Some(usd(5_000_000.0));
        let senior = deal
            .tranches
            .tranches
            .iter_mut()
            .find(|t| t.id.as_str() == "A")
            .expect("senior");
        senior.oc_trigger = Some(CoverageTrigger {
            cure_level: Some(1.40),
            ..CoverageTrigger::new(1.20, TriggerConsequence::TrapExcessSpread)
        });
        let run = deal
            .run_simulation(&MarketContext::new(), deal.closing_date)
            .expect("reserve-backed changes in OC");
        // Opening par of USD 10m fails against USD 9m of notes. A USD 3m
        // advance cures the trap and the August repayment restores it.
        // ACT/360 gives 61 and 31 days of incremental interest respectively.
        for (index, payment, par, trapped) in [
            (
                0,
                date!(2024 - 04 - 01),
                10_000_000.0,
                37_916.666_666_666_664,
            ),
            (1, date!(2024 - 07 - 01), 13_000_000.0, 0.0),
            (
                2,
                date!(2024 - 10 - 01),
                10_000_000.0,
                53_833.333_333_333_336,
            ),
        ] {
            let period = &run.diagnostics.periods[index];
            assert_eq!(period.payment_date, payment);
            assert_eq!(period.pool_balance, usd(par));
            assert!(
                (period.waterfall.remaining_interest.amount() - trapped).abs() < 1e-6,
                "{payment}: {:?}",
                period.waterfall.remaining_interest
            );
        }
        let releases = &run.tranches["EQ"].interest_flows;
        assert_eq!(releases[0].0, date!(2024 - 07 - 01));
        assert!((releases[0].1.amount() - 106_333.333_333_333_33).abs() < 1e-6);
    }

    #[test]
    fn deal_level_reserve_interest_reaches_its_destination() {
        // Hand ACT/360 schedules, 91 days per quarter. Undrawn cash earns
        // 4% on USD 5m, capitalized each quarter only in the retained case.
        use ReserveInterestDestination::{Retain, Tranche, Waterfall};
        for (rate, destination, interest, principal, second_coupon) in [
            (0.0, Waterfall, 75_833.333_333_333_33, 6_000_000.0, None),
            (
                0.04,
                Waterfall,
                176_944.444_444_444_44,
                6_000_000.0,
                Some(50_555.555_555_555_555),
            ),
            (
                0.04,
                Tranche {
                    tranche_id: "EQ".into(),
                },
                176_944.444_444_444_44,
                6_000_000.0,
                Some(50_555.555_555_555_555),
            ),
            (
                0.04,
                Retain,
                75_833.333_333_333_33,
                6_101_622.283_950_618,
                Some(51_066.728_395_061_735),
            ),
        ] {
            let deal = revolver_deal(date!(2024 - 07 - 01), vec![], rate, destination);
            let run = deal
                .run_simulation(&MarketContext::new(), deal.closing_date)
                .expect("reserve interest");
            assert!((run.tranches["A"].total_interest.amount() - 227_500.0).abs() < 1e-6);
            assert_eq!(run.tranches["A"].total_principal, usd(9_000_000.0));
            assert!((run.tranches["EQ"].total_interest.amount() - interest).abs() < 1e-6);
            assert!((run.tranches["EQ"].total_principal.amount() - principal).abs() < 1e-6);
            let payments = &run.diagnostics.reserve_interest_paid;
            if let Some(second) = second_coupon {
                assert_eq!(payments.len(), 2);
                assert_eq!(payments[0].0, date!(2024 - 04 - 01));
                assert_eq!(payments[1].0, date!(2024 - 07 - 01));
                assert!((payments[0].1.amount() - 50_555.555_555_555_555).abs() < 1e-6);
                assert!((payments[1].1.amount() - second).abs() < 1e-6);
            } else {
                assert!(payments.is_empty());
            }
        }
    }

    #[test]
    fn reserve_interest_is_act360_simple_and_routed_per_destination() {
        let tranches = tranches();
        let start = date!(2025 - 01 - 01);
        let pay = date!(2025 - 04 - 01); // 90 days
        let expected = 10_000.0; // USD 1m at 4% for 90 Act/360 days.

        // Waterfall destination.
        let pool_wf = pool(1_000_000.0, 0.04, None);
        let mut state = SimulationState::new(&pool_wf, &tranches, start, start, 6).expect("state");
        let amount = reserve_interest_amount(&state, start, pay).expect("amount");
        assert!((amount.amount() - expected).abs() < 1e-9);
        let routed = route_reserve_interest(&mut state, amount, pay).expect("route");
        assert_eq!(routed.to_waterfall, amount);
        assert_eq!(state.reserve_balance, usd(1_000_000.0));
        assert_eq!(state.reserve_interest_paid, vec![(pay, amount)]);

        // Direct to the equity tranche.
        let mut pool_eq = pool(1_000_000.0, 0.04, None);
        pool_eq.reserve_interest_destination = ReserveInterestDestination::Tranche {
            tranche_id: "EQUITY".to_string(),
        };
        let mut state = SimulationState::new(&pool_eq, &tranches, start, start, 6).expect("state");
        let routed = route_reserve_interest(&mut state, amount, pay).expect("route");
        assert_eq!(routed.to_waterfall, usd(0.0));
        let equity = &state.results["EQUITY"];
        assert_eq!(equity.total_interest, amount);
        assert_eq!(equity.interest_flows, vec![(pay, amount)]);
        assert_eq!(state.results["SENIOR"].total_interest, usd(0.0));

        // Retained in the reserve.
        let mut pool_ret = pool(1_000_000.0, 0.04, None);
        pool_ret.reserve_interest_destination = ReserveInterestDestination::Retain;
        let mut state = SimulationState::new(&pool_ret, &tranches, start, start, 6).expect("state");
        let routed = route_reserve_interest(&mut state, amount, pay).expect("route");
        assert_eq!(routed.to_waterfall, usd(0.0));
        assert!((state.reserve_balance.amount() - (1_010_000.0)).abs() < 1e-9);

        // Zero rate or empty reserve earns nothing.
        let pool_zero = pool(1_000_000.0, 0.0, None);
        let state = SimulationState::new(&pool_zero, &tranches, start, start, 6).expect("state");
        assert_eq!(
            reserve_interest_amount(&state, start, pay).expect("amount"),
            usd(0.0)
        );
    }
}
