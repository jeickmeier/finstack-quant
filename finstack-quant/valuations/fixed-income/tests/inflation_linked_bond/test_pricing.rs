//! Pricing and NPV tests for Inflation-Linked Bonds
//!
//! Tests cover:
//! - Present value (NPV) calculations
//! - Discounting with real and nominal curves
//! - Price sensitivity to inflation assumptions
//! - Currency consistency
//! - Matured bonds (zero value)

use super::common::*;
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_valuations_core::instruments::Instrument;

#[test]
fn adjusted_final_payment_remains_live_after_raw_maturity() {
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, InflationCurve};
    use finstack_quant_valuations_fixed_income::inflation_linked_bond::InflationLinkedBond;
    use rust_decimal::Decimal;

    let base = d(2025, 1, 1);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([(0.0, 1.0), (2.0, 0.904_837_418_035_959_5)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert_surface(zero_floor_vol())
        .insert(discount)
        .expect("insert market curve")
        .insert(
            InflationCurve::builder("US-CPI")
                .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
                .base_date(base)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Flat)
                .knots([(0.0, 300.0), (2.0, 300.0)])
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    let market = market.insert_inflation_index(
        fixing_snapshot(
            "US-CPI",
            (1..=12).map(|month| (d(2025, month, 1), 300.0)).collect(),
            finstack_quant_valuations_test_support::inflation::usd_cpi_series(),
            d(2026, 1, 1),
        )
        .unwrap(),
    );
    // USD 1,012,500 due at the adjusted date, independently discounted
    // for 0-4 days at 5% continuous ACT/365F. Settled payments drop out.
    for (convention, payment, prices) in [
        (
            BusinessDayConvention::Following,
            d(2026, 2, 2),
            [
                1_011_945.357_450_192_3,
                1_012_083.989_597_033_6,
                1_012_222.640_735_880_7,
                1_012_361.310_869_335_4,
                0.0,
                0.0,
            ],
        ),
        (
            BusinessDayConvention::ModifiedFollowing,
            d(2026, 1, 30),
            [1_012_361.310_869_335_4, 0.0, 0.0, 0.0, 0.0, 0.0],
        ),
    ] {
        let mut bond = InflationLinkedBond::example().unwrap();
        bond.issue_date = d(2025, 1, 31);
        bond.maturity = d(2026, 1, 31); // Saturday.
        bond.base_date = bond.issue_date;
        bond.base_cpi = 300.0;
        bond.real_coupon = Decimal::try_from(0.025).unwrap();
        bond.day_count = DayCount::ActActIsma;
        bond.calendar_id = Some("usny".into());
        bond.business_day_convention = convention;
        for (as_of, expected) in [
            d(2026, 1, 29),
            d(2026, 1, 30),
            d(2026, 1, 31),
            d(2026, 2, 1),
            d(2026, 2, 2),
            d(2026, 2, 3),
        ]
        .into_iter()
        .zip(prices)
        {
            let actual = bond.value(&market, as_of).unwrap().amount();
            assert!(
                (actual - expected).abs() < 1e-6,
                "{convention:?}, {as_of}: {actual} vs {expected}"
            );
            assert_eq!(
                bond.last_payment_date(&market, as_of).unwrap(),
                Some(payment)
            );
        }
    }
}

#[test]
fn test_npv_returns_correct_currency() {
    // Arrange
    let tips = sample_tips(); // USD
    let uk_gilt = sample_uk_linker(); // GBP

    let (ctx_usd, _) = market_context_with_index();
    let (ctx_gbp, _) = uk_market_context();
    let as_of = d(2025, 1, 2);

    // Act
    let pv_usd = tips.value(&ctx_usd, as_of).unwrap();
    let pv_gbp = uk_gilt.value(&ctx_gbp, as_of).unwrap();

    // Assert
    assert_eq!(pv_usd.currency(), Currency::USD);
    assert_eq!(pv_gbp.currency(), Currency::GBP);
}

#[test]
fn test_npv_increases_with_inflation() {
    // Arrange
    let mut ilb = sample_tips();
    let as_of = d(2025, 1, 2);
    ilb.issue_date = as_of;

    // Context with low inflation
    let ctx_low = {
        let disc =
            finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 0.95), (10.0, 0.90)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap();

        let curve =
            finstack_quant_core::market_data::term_structures::InflationCurve::builder("US-CPI-U")
                .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
                .base_date(as_of)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Flat)
                .knots([
                    (0.0, 300.0),
                    (5.0, 303.0), // ~0.2% p.a.
                ])
                .build()
                .unwrap();

        finstack_quant_core::market_data::context::MarketContext::new()
            .insert_surface(zero_floor_vol())
            .insert(disc)
            .expect("insert market curve")
            .insert(curve)
            .expect("insert market curve")
            .insert_inflation_index(simple_index("US-CPI-U", as_of, 300.0, Currency::USD))
    };

    // Context with high inflation
    let ctx_high = {
        let disc =
            finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 0.95), (10.0, 0.90)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap();

        let curve =
            finstack_quant_core::market_data::term_structures::InflationCurve::builder("US-CPI-U")
                .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
                .base_date(as_of)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Flat)
                .knots([
                    (0.0, 300.0),
                    (5.0, 330.0), // ~10% p.a.
                ])
                .build()
                .unwrap();

        finstack_quant_core::market_data::context::MarketContext::new()
            .insert_surface(zero_floor_vol())
            .insert(disc)
            .expect("insert market curve")
            .insert(curve)
            .expect("insert market curve")
            .insert_inflation_index(simple_index("US-CPI-U", as_of, 300.0, Currency::USD))
    };

    // Act
    let pv_low = ilb.value(&ctx_low, as_of).unwrap();
    let pv_high = ilb.value(&ctx_high, as_of).unwrap();

    // Assert - higher inflation → higher cashflows → higher PV
    assert!(pv_high.amount() > pv_low.amount());
}

#[test]
fn test_npv_decreases_with_higher_discount_rate() {
    // Arrange
    let mut ilb = sample_tips();
    let as_of = d(2025, 1, 2);
    ilb.issue_date = as_of;

    // Same inflation, different discount curves
    let inflation_curve =
        finstack_quant_core::market_data::term_structures::InflationCurve::builder("US-CPI-U")
            .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .knots([(0.0, 300.0), (5.0, 315.0)])
            .build()
            .unwrap();

    // Low discount rate
    let disc_low =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.99), (10.0, 0.98)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

    // High discount rate
    let disc_high =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.80), (10.0, 0.65)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .unwrap();

    let ctx_low = finstack_quant_core::market_data::context::MarketContext::new()
        .insert_surface(zero_floor_vol())
        .insert_inflation_index(simple_index("US-CPI-U", as_of, 300.0, Currency::USD))
        .insert(disc_low)
        .expect("insert market curve")
        .insert(inflation_curve)
        .expect("insert market curve");

    // Rebuild inflation curve for second context
    let inflation_curve2 =
        finstack_quant_core::market_data::term_structures::InflationCurve::builder("US-CPI-U")
            .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .knots([(0.0, 300.0), (5.0, 315.0)])
            .build()
            .unwrap();

    let ctx_high = finstack_quant_core::market_data::context::MarketContext::new()
        .insert_surface(zero_floor_vol())
        .insert_inflation_index(simple_index("US-CPI-U", as_of, 300.0, Currency::USD))
        .insert(disc_high)
        .expect("insert market curve")
        .insert(inflation_curve2)
        .expect("insert market curve");

    // Act
    let pv_low_rate = ilb.value(&ctx_low, as_of).unwrap();
    let pv_high_rate = ilb.value(&ctx_high, as_of).unwrap();

    // Assert - higher discount rate → lower PV
    assert!(pv_low_rate.amount() > pv_high_rate.amount());
}

#[test]
fn test_npv_at_maturity() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.maturity = d(2025, 1, 2);
    ilb.issue_date = d(2024, 1, 2);

    let (ctx, _) = market_context_with_index();
    let as_of = ilb.maturity;

    // Act
    let pv = ilb.value(&ctx, as_of).unwrap();

    // Assert - holder-view position value: the final principal payment
    // (notional * index_ratio) settles on `as_of` (= maturity) and is
    // excluded from PV, so the matured position is worth 0.
    assert_eq!(pv.amount(), 0.0);
}

#[test]
fn test_npv_after_maturity() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.maturity = d(2025, 1, 2);
    ilb.issue_date = d(2024, 1, 2);

    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 6, 1); // After maturity

    // Act
    let pv = ilb.value(&ctx, as_of).unwrap();

    // Assert - matured bond has zero value
    assert_eq!(pv.amount(), 0.0);
}

#[test]
fn test_npv_with_deflation_protection() {
    // Arrange
    let mut ilb = sample_tips();
    ilb.deflation_protection =
        finstack_quant_valuations_fixed_income::inflation_linked_bond::DeflationProtection::AllPayments;
    ilb.base_cpi = 300.0;
    ilb.issue_date = d(2025, 1, 2);
    ilb.maturity = d(2026, 1, 2);

    let as_of = d(2025, 1, 2);

    // Context with deflation
    let disc = finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (5.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let index = simple_index("US-CPI-U", as_of, 290.0, Currency::USD);

    let ctx = finstack_quant_core::market_data::context::MarketContext::new()
        .insert_surface(zero_floor_vol())
        .insert(disc)
        .expect("insert market curve")
        .insert(
            finstack_quant_core::market_data::term_structures::InflationCurve::builder("US-CPI-U")
                .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
                .base_date(as_of)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(InterpStyle::LogLinear)
                .extrapolation(ExtrapolationPolicy::Flat)
                .knots([(0.0, 290.0), (2.0, 290.0)])
                .build()
                .unwrap(),
        )
        .expect("insert market curve")
        .insert_inflation_index(index);

    // Act
    let pv = ilb.value(&ctx, as_of).unwrap();

    // Assert - with deflation protection, value should not fall below par equivalent
    assert!(pv.amount() > 0.0);
}

#[test]
fn test_npv_consistency_with_schedule() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act
    let pv = ilb.value(&ctx, as_of).unwrap();
    assert_eq!(pv.currency(), Currency::USD);
    assert!(pv.amount() > 500_000.0);
    assert!(pv.amount() < 3_000_000.0);

    // Routing invariant: the instrument and core NPV APIs agree on the same schedule.
    let flows = ilb.get_settlements(&ctx, as_of, as_of, true).unwrap();
    let disc = ctx.get_discount(ilb.discount_curve_id.as_str()).unwrap();
    let expected_pv =
        finstack_quant_core::cashflow::npv(disc.as_ref(), disc.base_date(), &flows, false).unwrap();

    // Assert
    relative_eq(
        pv.amount(),
        expected_pv.amount(),
        REL_TOL,
        "NPV consistency",
    );
}

#[test]
fn test_npv_different_valuation_dates() {
    // Arrange
    let ilb = sample_tips();
    let (ctx, _) = market_context_with_index();

    // Act - value at different dates
    let pv_early = ilb.value(&ctx, d(2021, 1, 1)).unwrap();
    let pv_mid = ilb.value(&ctx, d(2025, 1, 1)).unwrap();
    let pv_late = ilb.value(&ctx, d(2029, 1, 1)).unwrap();

    // Assert - as time passes, fewer cashflows remain → value changes
    // (Can't assert strict ordering due to pull-to-par and rate changes)
    assert!(pv_early.amount() > 0.0);
    assert!(pv_mid.amount() > 0.0);
    assert!(pv_late.amount() > 0.0);
}

#[test]
fn test_npv_with_quoted_price_doesnt_affect_npv() {
    // Arrange
    let mut ilb1 = sample_tips();
    let mut ilb2 = sample_tips();

    ilb1.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);
    ilb2.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(110.0);

    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act
    let pv1 = ilb1.value(&ctx, as_of).unwrap();
    let pv2 = ilb2.value(&ctx, as_of).unwrap();

    // Assert - NPV should be calculated from curves, not quoted price
    relative_eq(
        pv1.amount(),
        pv2.amount(),
        EPSILON,
        "quoted price independence",
    );
}

#[test]
fn test_npv_scales_with_notional() {
    // Arrange
    let mut ilb_1m = sample_tips();
    let mut ilb_2m = sample_tips();

    ilb_1m.notional = finstack_quant_core::money::Money::new(1_000_000.0, Currency::USD)
        .expect("valid money fixture");
    ilb_2m.notional = finstack_quant_core::money::Money::new(2_000_000.0, Currency::USD)
        .expect("valid money fixture");

    let (ctx, _) = market_context_with_index();
    let as_of = d(2025, 1, 2);

    // Act
    let pv_1m = ilb_1m.value(&ctx, as_of).unwrap();
    let pv_2m = ilb_2m.value(&ctx, as_of).unwrap();

    // QuantLib 1.43 ACT/ACT ISDA accruals and following weekends.
    // Offline 14/31 TIPS interpolation at lagged Oct/Nov 2024 CPI with US TIPS
    // Appendix B 6->5 legal rounding applied to the known 2025-01-15 coupon
    // (1.12838 vs unrounded 1.1283800023995072, delta = -0.0000150712 USD),
    // four-point Gaussian integration of Hagan–West forwards, USD.
    assert!(
        (pv_1m.amount() - 1_222_161.608_722_503).abs() < 1e-7,
        "{pv_1m}"
    );
    assert!(
        (pv_2m.amount() - 2_444_323.217_445_006).abs() < 1e-7,
        "{pv_2m}"
    );
}

#[test]
fn test_uk_gilt_npv() {
    // Arrange
    let ilb = sample_uk_linker();
    let (ctx, _) = uk_market_context();
    let as_of = d(2025, 1, 2);

    // Act
    let pv = ilb.value(&ctx, as_of).unwrap();

    // Assert
    assert_eq!(pv.currency(), Currency::GBP);
    assert!(pv.amount() > 0.0);
}

/// Regression test for the real/nominal double-count defect.
///
/// `base_value` discounts the inflation-PROJECTED (nominal) cashflow schedule,
/// so `discount_curve_id` must be a NOMINAL curve. With a NON-FLAT setup — CPI
/// projected at 2%/yr and nominal discounting at 3%/yr — the PV of a
/// zero-real-coupon 2y linker must satisfy the hand-computed identity
///
/// ```text
/// PV = notional × IndexRatio(T) × DF_nom(T)
///    = 1_000_000 × 1.0404 × 1.03⁻² ≈ 980_676.78
/// ```
///
/// The old shipped defaults named REAL curves, so a real curve wired in here
/// double-counted inflation (~+2% per year of maturity); flat-curve tests
/// could not see the error because projection and discounting both collapse.
#[test]
fn test_pv_matches_projected_index_ratio_times_nominal_df() {
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::InflationLag;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, InflationCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_valuations_fixed_income::inflation_linked_bond::{
        DeflationProtection, IndexationMethod, InflationLinkedBond,
    };

    // 2-year window containing no Feb 29 so ACT/365F gives t(maturity) = 730/365 = 2.0
    // exactly, landing on the curve knots and keeping the expectation hand-computable.
    let as_of = d(2025, 1, 1);
    let maturity = d(2027, 1, 1);

    let bond = InflationLinkedBond::builder()
        .id(InstrumentId::new("ILB-NOMINAL-PV"))
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .real_coupon(rust_decimal::Decimal::ZERO)
        .frequency(Tenor::annual())
        .day_count(DayCount::Act365F)
        .issue_date(as_of)
        .maturity(maturity)
        .base_cpi(100.0)
        .base_date(as_of)
        .indexation_method(IndexationMethod::Tips)
        .lag(InflationLag::None)
        .deflation_protection(DeflationProtection::MaturityOnly)
        .floor_vol_surface_id(finstack_quant_core::types::CurveId::new("CPI-ZERO-VOL"))
        .business_day_convention(BusinessDayConvention::Following)
        .stub(StubKind::None)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .inflation_index_id(CurveId::new("US-CPI"))
        .inflation_series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .attributes(Attributes::new())
        .build()
        .unwrap();

    let df_2y = 0.942_595_909_133_754_4;
    // Day count set explicitly: the builder would otherwise infer ACT/360 from
    // the "USD-OIS" id, shifting t(maturity) off the 2.0 knot.
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.970_873_786_407_767), (2.0, df_2y)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let inflation = InflationCurve::builder("US-CPI")
        .series(finstack_quant_valuations_test_support::inflation::usd_cpi_series())
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 100.0), (1.0, 102.0), (2.0, 104.04)])
        .build()
        .unwrap();
    let ctx = MarketContext::new()
        .insert_surface(zero_floor_vol())
        .insert(discount)
        .expect("insert market curve")
        .insert(inflation)
        .expect("insert market curve")
        .insert_inflation_index(simple_index("US-CPI", as_of, 100.0, Currency::USD));

    let instrument: &dyn Instrument = &bond;
    let value = instrument.value(&ctx, as_of).unwrap();
    assert_eq!(value.currency(), Currency::USD);
    let pv = value.amount();

    // USD 1,040,400 projected principal, discounted two years at 3% annually.
    let expected = 980_676.783_862_758_1;

    relative_eq(
        pv,
        expected,
        1e-7,
        "PV must equal notional × IndexRatio(T) × DF_nom(T)",
    );

    // Discriminators: projection actually happened (PV above the unprojected
    // discounted notional) and discounting actually happened (PV below the
    // undiscounted projected principal).
    assert!(pv > 943_595.909_133_754_4, "projection missing: {pv}");
    assert!(pv < 1_039_400.0, "discounting missing: {pv}");
}
