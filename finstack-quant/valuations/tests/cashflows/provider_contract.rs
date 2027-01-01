//! Contract tests for `CashflowProvider` implementations.
//!
//! These representative instrument tests verify the public provider surface.
//! The non-overridable lifecycle itself is tested once in the cashflows crate,
//! where `CashflowProvider` is blanket-implemented for every raw schedule source.
//!
//! # Contract Properties Verified
//!
//! 1. `cashflow_schedule` succeeds with minimal valid market context
//! 2. `get_settlements` is the cash-settlement view of `cashflow_schedule`
//! 3. Returned flows are sorted by date (non-decreasing)
//! 4. All flows have the same currency as the instrument's notional (if provided)
//! 5. Selected settlements satisfy the requested inclusive cutoff
//! 6. PIK and other non-cash state rows are excluded from dated settlements
//!
//! # Adding New Instruments
//!
//! To add contract tests for a new instrument:
//!
//! ```rust,ignore
//! #[test]
//! fn my_instrument_satisfies_contract() {
//!     let as_of = d(2025, 1, 1);
//!     let inst = MyInstrument::new(/* ... */);
//!     verify_provider_contract(&inst, &minimal_market(), as_of);
//! }
//! ```

use super::helpers::d;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::CashflowRepresentation;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument as PublicInstrument;

// Contract Verification

/// Verifies `CashflowProvider` contract properties.
///
/// # Contract Properties
///
/// 1. `cashflow_schedule` returns `Ok` with valid market context
/// 2. `get_settlements` is the cash-settlement view of `cashflow_schedule`
/// 3. Flows are sorted by date (non-decreasing)
/// 4. Selected settlements satisfy the requested inclusive cutoff
/// 5. PIK and other non-cash state rows are excluded from dated settlements
/// 6. The public schedule preserves all original rows and opening stock
fn verify_provider_contract<T: CashflowProvider>(
    provider: &T,
    market: &MarketContext,
    as_of: Date,
) {
    let type_name = std::any::type_name::<T>();

    let schedule = provider
        .cashflow_schedule(market, as_of)
        .unwrap_or_else(|e| {
            panic!(
                "[{}] cashflow_schedule failed with valid market context: {}",
                type_name, e
            )
        });
    let flows = provider
        .get_settlements(market, as_of, as_of, true)
        .unwrap_or_else(|e| {
            panic!(
                "[{}] get_settlements failed with valid market context: {}",
                type_name, e
            )
        });
    let flattened_schedule_flows = schedule.get_settlements(as_of, true).unwrap();
    assert_eq!(
        flows, flattened_schedule_flows,
        "[{}] get_settlements must be the cash-settlement view of cashflow_schedule",
        type_name
    );

    // Contract: Flows must be sorted by date (non-decreasing)
    for window in flows.windows(2) {
        let (d1, _) = window[0];
        let (d2, _) = window[1];
        assert!(
            d1 <= d2,
            "[{}] Flows must be sorted by date: found {} after {}",
            type_name,
            d2,
            d1
        );
    }

    assert!(flows.iter().all(|(date, _)| *date >= as_of));
    let source = provider.raw_cashflow_schedule(market, as_of).unwrap();
    assert_eq!(source.get_flows(), schedule.get_flows());
    assert_eq!(source.get_opening(), schedule.get_opening());
}

fn verify_public_instrument_cashflow_surface<T: PublicInstrument>(
    instrument: &T,
    market: &MarketContext,
    as_of: Date,
    expected_representation: CashflowRepresentation,
) {
    let schedule = instrument
        .cashflow_schedule(market, as_of)
        .expect("public instrument trait should expose cashflow_schedule");
    let flows = instrument
        .get_settlements(market, as_of, as_of, true)
        .expect("public instrument trait should expose get_settlements");
    assert_eq!(schedule.get_meta().representation, expected_representation);
    assert_eq!(
        flows.len(),
        schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind().is_cash_settlement() && flow.get_date() >= as_of)
            .count()
    );
}

fn verify_empty_schedule_surface<T: PublicInstrument>(
    instrument: &T,
    market: &MarketContext,
    as_of: Date,
    expected_representation: CashflowRepresentation,
) {
    let schedule = instrument
        .cashflow_schedule(market, as_of)
        .expect("public instrument trait should expose cashflow_schedule");
    let flows = instrument
        .get_settlements(market, as_of, as_of, true)
        .expect("public instrument trait should expose get_settlements");

    assert_eq!(schedule.get_meta().representation, expected_representation);
    assert!(
        schedule.get_flows().is_empty(),
        "schedule should be genuinely empty"
    );
    assert!(flows.is_empty(), "dated flow view should also be empty");
}

/// Creates a minimal market context for contract testing.
///
/// Contains flat discount and forward curves sufficient for most instruments.
fn minimal_market() -> MarketContext {
    let base = d(2025, 1, 1);

    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([(0.0, 1.0), (10.0, 0.75)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid discount curve");

    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(base)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.625, 0.975119440412489),
            (1.25, 0.950486566729423),
            (1.875, 0.926114119711543),
            (2.5, 0.902014214657405),
            (3.125, 0.878198338758511),
            (3.75, 0.854677349733179),
            (4.375, 0.831461475709036),
            (5.0, 0.808560316321452),
            (5.625, 0.785982844992816),
            (6.25, 0.763737412355305),
            (6.875, 0.741831750777771),
            (7.5, 0.72027297995544),
            (8.125, 0.699067613519461),
            (8.75, 0.678221566621784),
            (9.375, 0.657740164449519),
            (10.0, 0.637628151621773),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid forward curve");

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
}

// Bond Contract Tests

mod bond_contract {
    use super::*;

    #[test]
    fn fixed_bond_satisfies_contract() {
        let as_of = d(2025, 1, 1);
        let issue = d(2025, 1, 15);
        let maturity = d(2030, 1, 15);

        let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("TEST-FIXED-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .unwrap();

        verify_provider_contract(&bond, &minimal_market(), as_of);
        verify_public_instrument_cashflow_surface(
            &bond,
            &minimal_market(),
            as_of,
            CashflowRepresentation::Contractual,
        );
    }

    #[test]
    fn floating_bond_satisfies_contract() {
        use finstack_quant_core::dates::{DayCount, Tenor};

        let as_of = d(2025, 1, 1);
        let issue = d(2025, 1, 15);
        let maturity = d(2030, 1, 15);

        let bond = finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating_with_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::FloatingBondParams {
                id: "TEST-FLOAT-BOND".into(),
                notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: 200.into(),
                issue_date: issue,
                maturity,
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-OIS".into(),
            }, finstack_quant_valuations::instruments::fixed_income::BondConvention::UsCorporate)
        .unwrap();

        verify_provider_contract(&bond, &minimal_market(), as_of);
        verify_public_instrument_cashflow_surface(
            &bond,
            &minimal_market(),
            as_of,
            CashflowRepresentation::Projected,
        );
    }
}

// IRS Contract Tests

mod irs_contract {
    use super::*;
    use finstack_quant_valuations::instruments::PayReceive;

    #[test]
    fn usd_swap_pay_fixed_satisfies_contract() {
        let as_of = d(2025, 1, 1);
        let start = d(2025, 1, 15);
        let end = d(2030, 1, 15);

        let mut swap = crate::cashflows::rates_support::usd_irs_swap(
            "TEST-IRS-PAY",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            0.04,
            start,
            end,
            PayReceive::Pay,
        )
        .expect("valid swap");
        // The zero-lag benchmark resets on the adjusted accrual start.
        swap.adjust_float_accrual_dates = true;
        swap.float_leg.calendar_id = Some("sofr".into());
        swap.float_leg.fixing_calendar_id = Some("sofr".into());

        verify_provider_contract(&swap, &minimal_market(), as_of);
    }

    #[test]
    fn usd_swap_receive_fixed_satisfies_contract() {
        let as_of = d(2025, 1, 1);
        let start = d(2025, 1, 15);
        let end = d(2030, 1, 15);

        let mut swap = crate::cashflows::rates_support::usd_irs_swap(
            "TEST-IRS-REC",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            0.04,
            start,
            end,
            PayReceive::Receive,
        )
        .expect("valid swap");
        // The zero-lag benchmark resets on the adjusted accrual start.
        swap.adjust_float_accrual_dates = true;
        swap.float_leg.calendar_id = Some("sofr".into());
        swap.float_leg.fixing_calendar_id = Some("sofr".into());

        verify_provider_contract(&swap, &minimal_market(), as_of);
        verify_public_instrument_cashflow_surface(
            &swap,
            &minimal_market(),
            as_of,
            CashflowRepresentation::Projected,
        );
    }
}

// Repo Contract Tests

mod repo_contract {
    use super::*;
    use finstack_quant_valuations::instruments::rates::repo::Repo;

    #[test]
    fn repo_preserves_signed_flows_and_contractual_tag() {
        let as_of = d(2024, 1, 1);
        let repo = Repo::example().expect("example");

        verify_provider_contract(&repo, &minimal_market(), as_of);

        let schedule =
            CashflowProvider::cashflow_schedule(&repo, &minimal_market(), as_of).expect("schedule");
        assert_eq!(
            schedule.get_meta().representation,
            CashflowRepresentation::Contractual
        );
        let has_negative = schedule
            .get_flows()
            .iter()
            .any(|cf| cf.get_amount().amount() < 0.0);
        assert!(
            has_negative,
            "Repo schedule should preserve the negative initial cash outflow"
        );
    }
}

mod empty_schedule_contract {
    use super::*;
    use finstack_quant_valuations::instruments::commodity::commodity_future::CommodityFuture;
    use finstack_quant_valuations::instruments::commodity::commodity_future_option::CommodityFutureOption;
    use finstack_quant_valuations::instruments::equity::equity_future_option::EquityFutureOption;
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    use finstack_quant_valuations::instruments::equity::variance_swap::VarianceSwap;
    use finstack_quant_valuations::instruments::fx::fx_future::FxFuture;
    use finstack_quant_valuations::instruments::fx::fx_future_option::FxFutureOption;
    use finstack_quant_valuations::instruments::fx::fx_variance_swap::FxVarianceSwap;
    use finstack_quant_valuations::instruments::rates::ir_future::InterestRateFuture;
    use finstack_quant_valuations::instruments::rates::ir_future_option::InterestRateFutureOption;

    #[test]
    fn no_residual_products_emit_empty_no_residual_schedules() {
        let as_of = d(2025, 1, 1);
        let market = MarketContext::new();

        verify_empty_schedule_surface(
            &Equity::example().expect("example"),
            &market,
            as_of,
            CashflowRepresentation::NoResidual,
        );
        verify_empty_schedule_surface(
            &InterestRateFuture::example().expect("ir future example"),
            &market,
            as_of,
            CashflowRepresentation::NoResidual,
        );
        // Live CommodityFuture variation margin is contingent; contractual schedule is unavailable while trading is live.
        let mut commodity_future = CommodityFuture::example().expect("commodity future example");
        assert!(commodity_future.cashflow_schedule(&market, as_of).is_err());
        // After final settlement with variation margin discharged, no residual flows remain.
        commodity_future.terms.settlement_price = commodity_future.terms.quoted_price;
        commodity_future.variation_margin_status =
            Some(finstack_quant_valuations::instruments::PaymentDisposition::Discharged);
        let post_settlement = commodity_future
            .terms
            .settlement_date
            .next_day()
            .expect("next day");
        verify_empty_schedule_surface(
            &commodity_future,
            &market,
            post_settlement,
            CashflowRepresentation::NoResidual,
        );
        // Live FxFuture variation margin is contingent; contractual schedule is unavailable before final settlement.
        let mut fx_future = FxFuture::example().expect("fx future example");
        assert!(fx_future.cashflow_schedule(&market, as_of).is_err());
        fx_future.terms.settlement_price = fx_future.terms.quoted_price;
        fx_future.variation_margin_status =
            Some(finstack_quant_valuations::instruments::PaymentDisposition::Discharged);
        fx_future.delivery_payment_status =
            Some(finstack_quant_valuations::instruments::PaymentDisposition::Discharged);
        let fx_post_settlement = fx_future
            .terms
            .settlement_date
            .next_day()
            .expect("next day");
        verify_empty_schedule_surface(
            &fx_future,
            &market,
            fx_post_settlement,
            CashflowRepresentation::NoResidual,
        );
    }

    #[test]
    fn contingent_variance_is_unavailable_before_inception() {
        let as_of = d(2023, 12, 29);
        let market = MarketContext::new();
        let equity = VarianceSwap::example().unwrap();
        let fx = FxVarianceSwap::example().unwrap();
        assert!(equity.cashflow_schedule(&market, as_of).is_err());
        assert!(fx.cashflow_schedule(&market, as_of).is_err());
        assert!(equity.get_settlements(&market, as_of, as_of, true).is_err());
        assert!(fx.get_settlements(&market, as_of, as_of, true).is_err());
    }

    #[test]
    fn unmodeled_contingent_payoffs_reject_schedule_and_cash_views() {
        let as_of = d(2025, 1, 1);
        let market = MarketContext::new();

        let option =
            InterestRateFutureOption::example().expect("interest-rate future option example");
        assert!(option.cashflow_schedule(&market, as_of).is_err());
        assert!(option.get_settlements(&market, as_of, as_of, true).is_err());
        let option = EquityFutureOption::example().expect("equity future option example");
        assert!(option.cashflow_schedule(&market, as_of).is_err());
        assert!(option.get_settlements(&market, as_of, as_of, true).is_err());
        let option = FxFutureOption::example().expect("FX future option example");
        assert!(option.cashflow_schedule(&market, as_of).is_err());
        assert!(option.get_settlements(&market, as_of, as_of, true).is_err());
        let option = CommodityFutureOption::example().expect("commodity future option example");
        assert!(option.cashflow_schedule(&market, as_of).is_err());
        assert!(option.get_settlements(&market, as_of, as_of, true).is_err());
    }
}

// Term Loan Contract Tests

mod term_loan_contract {
    use super::*;
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;

    #[test]
    fn example_term_loan_satisfies_contract() {
        // TermLoan only exposes example() constructor; use builder for production
        let as_of = d(2025, 1, 1);
        let loan = TermLoan::example().unwrap();

        verify_provider_contract(&loan, &minimal_market(), as_of);
    }
}
