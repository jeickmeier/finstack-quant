//! Contract tests for `CashflowProvider` implementations.
//!
//! These representative instrument tests verify the public provider surface.
//! The non-overridable lifecycle itself is tested once in the cashflows crate,
//! where `CashflowProvider` is blanket-implemented for every raw schedule source.
//!
//! # Contract Properties Verified
//!
//! 1. `cashflow_schedule` succeeds with minimal valid market context
//! 2. `dated_cashflows` is the cash-settlement view of `cashflow_schedule`
//! 3. Returned flows are sorted by date (non-decreasing)
//! 4. All flows have the same currency as the instrument's notional (if provided)
//! 5. All flows satisfy `date >= as_of` (future-only)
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
/// 2. `dated_cashflows` is the cash-settlement view of `cashflow_schedule`
/// 3. Flows are sorted by date (non-decreasing)
/// 4. All flows satisfy `date >= as_of` (future-only)
/// 5. PIK and other non-cash state rows are excluded from dated settlements
/// 6. Currency consistency with notional (if provided)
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
    let flows = provider.dated_cashflows(market, as_of).unwrap_or_else(|e| {
        panic!(
            "[{}] dated_cashflows failed with valid market context: {}",
            type_name, e
        )
    });
    let flattened_schedule_flows: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|cf| cf.get_kind().is_cash_settlement())
        .map(|cf| (cf.get_date(), cf.get_amount()))
        .collect();
    assert_eq!(
        flows, flattened_schedule_flows,
        "[{}] dated_cashflows must be the cash-settlement view of cashflow_schedule",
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

    // Contract: All flows must be future-only (date >= as_of)
    for cf in schedule.get_flows() {
        assert!(
            cf.get_date() >= as_of,
            "[{}] Flow on {} is before as_of {}; public schedule must be future-only",
            type_name,
            cf.get_date(),
            as_of
        );
    }

    // Contract: Currency consistency (if notional provided)
    if let Some(notional) = provider.notional().expect("valid notional") {
        let expected_currency = notional.currency();
        for (date, money) in &flows {
            assert_eq!(
                money.currency(),
                expected_currency,
                "[{}] Flow on {} has currency {:?}, expected {:?} (from notional)",
                type_name,
                date,
                money.currency(),
                expected_currency
            );
        }
    }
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
        .dated_cashflows(market, as_of)
        .expect("public instrument trait should expose dated_cashflows");
    assert_eq!(schedule.get_meta().representation, expected_representation);
    assert_eq!(
        flows.len(),
        schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind().is_cash_settlement())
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
        .dated_cashflows(market, as_of)
        .expect("public instrument trait should expose dated_cashflows");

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
    use finstack_quant_valuations::instruments::fixed_income::bond::Bond;

    #[test]
    fn fixed_bond_satisfies_contract() {
        let as_of = d(2025, 1, 1);
        let issue = d(2025, 1, 15);
        let maturity = d(2030, 1, 15);

        let bond = Bond::fixed(
            "TEST-FIXED-BOND",
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            issue,
            maturity,
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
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

        let bond = Bond::floating(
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
            },
        )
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

        let swap = crate::cashflows::rates_support::usd_irs_swap(
            "TEST-IRS-PAY",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            0.04,
            start,
            end,
            PayReceive::Pay,
        )
        .expect("valid swap");

        verify_provider_contract(&swap, &minimal_market(), as_of);
    }

    #[test]
    fn usd_swap_receive_fixed_satisfies_contract() {
        let as_of = d(2025, 1, 1);
        let start = d(2025, 1, 15);
        let end = d(2030, 1, 15);

        let swap = crate::cashflows::rates_support::usd_irs_swap(
            "TEST-IRS-REC",
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            0.04,
            start,
            end,
            PayReceive::Receive,
        )
        .expect("valid swap");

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
    use finstack_quant_valuations::instruments::equity::equity_future::EquityFuture;
    use finstack_quant_valuations::instruments::equity::equity_future_option::EquityFutureOption;
    use finstack_quant_valuations::instruments::equity::equity_total_return_future::EquityTotalReturnFuture;
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    use finstack_quant_valuations::instruments::equity::variance_swap::VarianceSwap;
    use finstack_quant_valuations::instruments::equity::vol_index_future::VolatilityIndexFuture;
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
        verify_empty_schedule_surface(
            &EquityFuture::example().expect("equity future example"),
            &market,
            as_of,
            CashflowRepresentation::NoResidual,
        );
        verify_empty_schedule_surface(
            &VolatilityIndexFuture::example().expect("vol index future example"),
            &market,
            as_of,
            CashflowRepresentation::NoResidual,
        );
        verify_empty_schedule_surface(
            &CommodityFuture::example().expect("commodity future example"),
            &market,
            as_of,
            CashflowRepresentation::NoResidual,
        );
        verify_empty_schedule_surface(
            &FxFuture::example().expect("fx future example"),
            &market,
            as_of,
            CashflowRepresentation::NoResidual,
        );
        verify_empty_schedule_surface(
            &EquityTotalReturnFuture::example().expect("TRF example"),
            &market,
            as_of,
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
        assert!(equity.dated_cashflows(&market, as_of).is_err());
        assert!(fx.dated_cashflows(&market, as_of).is_err());
    }

    #[test]
    fn placeholder_products_emit_empty_placeholder_schedules() {
        let as_of = d(2025, 1, 1);
        let market = MarketContext::new();

        verify_empty_schedule_surface(
            &InterestRateFutureOption::example().expect("interest-rate future option example"),
            &market,
            as_of,
            CashflowRepresentation::Placeholder,
        );
        verify_empty_schedule_surface(
            &EquityFutureOption::example().expect("equity future option example"),
            &market,
            as_of,
            CashflowRepresentation::Placeholder,
        );
        verify_empty_schedule_surface(
            &FxFutureOption::example().expect("FX future option example"),
            &market,
            as_of,
            CashflowRepresentation::Placeholder,
        );
        verify_empty_schedule_surface(
            &CommodityFutureOption::example().expect("commodity future option example"),
            &market,
            as_of,
            CashflowRepresentation::Placeholder,
        );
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
