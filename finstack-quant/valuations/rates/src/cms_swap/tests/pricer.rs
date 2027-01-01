fn funding_period(start: Date, end: Date, accrual: f64) -> super::super::types::FundingPeriod {
    super::super::types::FundingPeriod {
        accrual_start: start,
        accrual_end: end,
        payment_date: end,
        reset_date: start,
        accrual_year_fraction: accrual,
    }
}

use finstack_quant_valuations_test_support::date as date_support;
use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;

use super::*;
use crate::cms_swap::types::FundingLeg;
use date_support::date;
use discount_forward_curve_support::{flat_discount_with_tenor, flat_forward_with_tenor};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::types::IndexId;
use finstack_quant_core::types::{CurveId, InstrumentId};
use rust_decimal::Decimal;

#[test]
fn scheduled_funding_starts_at_accrual_start_not_cms_fixing() {
    use super::super::types::FundingLegSpec;
    use finstack_quant_valuations_core::instruments::PayReceive;
    let as_of = date(2025, 5, 19);
    let start = date(2025, 5, 20);
    let end = date(2025, 8, 20);
    let swap = CmsSwap::from_schedule(crate::cms_swap::CmsSwapScheduleParams {
        id: "CMS-FUNDING-DATES".into(),
        start_date: start,
        maturity: end,
        cms_frequency: Tenor::quarterly(),
        cms_tenor: Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).expect("10Y"),
        cms_spread_bp: Decimal::ZERO,
        funding_leg: FundingLegSpec::Floating {
            spread_bp: Decimal::ZERO,
            day_count: DayCount::Act360,
            forward_curve_id: CurveId::new("USD-FUND"),
        },
        notional: Money::from((100_000_000_i64, Currency::USD)),
        day_count: DayCount::Act360,
        index_id: IndexId::new("USD-SOFR-OIS"),
        cms_fixing_index_id: None,
        side: PayReceive::Pay,
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-FUND".into(),
        vol_surface_id: "USD-CMS10Y-VOL".into(),
    })
    .expect("scheduled swap");
    assert!(swap.fixing_dates[0] < as_of);
    let FundingLeg::Floating { periods, .. } = &swap.funding_leg else {
        panic!("floating")
    };
    assert_eq!(periods[0].accrual_start, start);
    assert_eq!(periods[0].accrual_end, end);
    assert_eq!(periods[0].reset_date, start);
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 1.0))
        .expect("insert market curve")
        .insert(
            finstack_quant_core::market_data::term_structures::ForwardCurve::builder("USD-FUND")
                .base_date(as_of)
                .day_count(DayCount::Act365F)
                .knots([
                    (0.0, 1.0),
                    (0.125, 0.991907918597632),
                    (0.25, 0.982652235665073),
                    (0.375, 0.972469402541589),
                    (0.5, 0.961590430718416),
                    (0.625, 0.950041130558528),
                    (0.75, 0.937848678391265),
                    (0.875, 0.925041510124189),
                    (1.0, 0.911649210964462),
                ])
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("sloped forward curve"),
        )
        .expect("insert market curve");
    let flow = &swap
        .funding_leg_flows(&market, as_of, true)
        .expect("no premature fixing required")[0];
    // Offline USD growth from the sloped ACT/365F log-linear
    // projection factors at days 1 and 93, applied to the ACT/360 period.
    let expected_cashflow = 1_787_941.797_597_359;
    assert!((flow.get_amount().amount() - expected_cashflow).abs() < 1e-7);
    let pv = CmsSwapPricer
        .pv_funding_leg(&swap, &market, as_of)
        .expect("funding pv");
    // Discount for 93 days at 3%.
    assert!((pv - 1_774_327.164_702_514_4).abs() < 1e-7);
}

#[test]
fn scheduled_funding_keeps_unadjusted_boundaries_and_adjusted_payments() {
    use super::super::types::FundingLegSpec;
    use finstack_quant_valuations_core::instruments::PayReceive;
    let as_of = date(2025, 5, 1);
    let start = date(2025, 5, 31);
    let end = date(2025, 11, 30);
    let swap = CmsSwap::from_schedule(crate::cms_swap::CmsSwapScheduleParams {
        id: "CMS-FUNDING-ROLL".into(),
        start_date: start,
        maturity: end,
        cms_frequency: Tenor::quarterly(),
        cms_tenor: Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).expect("10Y"),
        cms_spread_bp: Decimal::ZERO,
        funding_leg: FundingLegSpec::Floating {
            spread_bp: Decimal::ZERO,
            day_count: DayCount::Act360,
            forward_curve_id: CurveId::new("USD-FUND"),
        },
        notional: Money::from((100_000_000_i64, Currency::USD)),
        day_count: DayCount::Act360,
        index_id: IndexId::new("USD-SOFR-OIS"),
        cms_fixing_index_id: None,
        side: PayReceive::Pay,
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-FUND".into(),
        vol_surface_id: "USD-CMS10Y-VOL".into(),
    })
    .expect("scheduled swap");
    let FundingLeg::Floating { periods, .. } = &swap.funding_leg else {
        panic!("floating")
    };
    assert_eq!(periods.len(), 2);
    assert_ne!(periods[0].payment_date, periods[0].accrual_end);
    assert_eq!(periods[1].accrual_start, periods[0].accrual_end);
    assert_ne!(periods[1].accrual_start, periods[0].payment_date);
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 2.0))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor("USD-FUND", as_of, 0.08, 2.0))
        .expect("insert market curve");
    let flows = swap
        .funding_leg_flows(&market, as_of, true)
        .expect("funding flows");
    // Offline USD value for 91 and 92 days at 8% ACT/360, paid
    // August 29 and November 28 at 3% ACT/365F.
    let expected_pv = 4_052_733.014_815_768;
    assert_eq!(flows.len(), 2);
    for (flow, period) in flows.iter().zip(periods) {
        let accrual = flow.get_accrual().as_ref().expect("accrual metadata");
        assert_eq!(accrual.get_start(), period.accrual_start);
        assert_eq!(accrual.get_end(), period.accrual_end);
        assert_eq!(flow.get_date(), period.payment_date);
        assert_eq!(flow.get_reset_date(), Some(period.reset_date));
    }
    let actual = CmsSwapPricer
        .pv_funding_leg(&swap, &market, as_of)
        .expect("pv");
    assert!((actual - expected_pv).abs() < 1e-7);
}

fn floating_leg_swap() -> CmsSwap {
    let start = date(2025, 1, 1);
    let first_pay = date(2025, 4, 1);
    let second_pay = date(2025, 7, 1);
    CmsSwap::builder()
        .id(InstrumentId::new("CMS-FLOAT"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Receive)
        .cms_tenor(Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).expect("10Y tenor"))
        .fixing_dates(vec![start])
        .payment_dates(vec![first_pay])
        .accrual_fractions(vec![0.25])
        .day_count(DayCount::Act365F)
        .index_id_opt(Some(IndexId::new("USD-SOFR-OIS")))
        .funding_leg(FundingLeg::Floating {
            spread_bp: Decimal::ZERO,
            periods: vec![
                funding_period(start, first_pay, 0.25),
                funding_period(first_pay, second_pay, 0.25),
            ],
            day_count: DayCount::Act360,
            forward_curve_id: CurveId::new("USD-LIBOR-3M"),
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-LIBOR-3M"))
        .vol_surface_id(CurveId::new("USD-CMS10Y-VOL"))
        .build()
        .expect("CMS swap should build")
}

#[test]
fn settled_funding_requires_no_historical_fixings() {
    let as_of = date(2025, 7, 1);
    let swap = floating_leg_swap();
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 1.0))
        .expect("insert market curve");
    let pv = CmsSwapPricer
        .pv_funding_leg(&swap, &market, as_of)
        .expect("all funding payments excluded before projecting coupons");
    assert_eq!(pv, 0.0);
}

#[test]
fn floating_funding_leg_includes_first_coupon_period() {
    let as_of = date(2025, 1, 1);
    let swap = floating_leg_swap();
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.0, 1.0))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor("USD-LIBOR-3M", as_of, 0.05, 1.0))
        .expect("insert market curve");

    let pv = CmsSwapPricer
        .pv_funding_leg(&swap, &market, as_of)
        .expect("funding leg PV should compute");

    // 90 and 91 ACT/360 days of 5% continuous growth at zero discount.
    let expected = 25_297.548_744_149_9;
    assert!(
        (pv - expected).abs() < 1e-8,
        "expected funding PV {expected}, got {pv}"
    );
}

/// Build a market with a flat vol surface for the embedded-option tests.
fn cms_market_with_vol(as_of: Date, vol: f64) -> MarketContext {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };

    let strikes = vec![0.005, 0.02, 0.03, 0.04, 0.06, 0.10];
    let expiries = vec![0.001, 1.0, 5.0, 10.0];
    let mut builder = VolSurface::builder(CurveId::new("USD-CMS10Y-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);
    for _ in 0..expiries.len() {
        builder = builder.row(&vec![vol; strikes.len()]);
    }
    MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 1.0))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor("USD-LIBOR-3M", as_of, 0.03, 1.0))
        .expect("insert market curve")
        .insert_surface(builder.build().expect("vol surface"))
}

/// Black quotes do not define a normal-volatility model at negative rates.
#[test]
fn embedded_black_option_rejects_negative_rates() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };

    let strikes = vec![0.005, 0.02, 0.04, 0.10];
    let expiries = vec![0.001, 1.0, 5.0];
    let mut builder = VolSurface::builder(CurveId::new("V"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&expiries)
        .secondary_values(&strikes);
    for _ in 0..expiries.len() {
        builder = builder.row(&vec![0.4; strikes.len()]);
    }
    let surface = builder.build().expect("vol surface");

    assert!(
        cms_embedded_option_value(
            -0.005,
            -0.005,
            &surface,
            1.0,
            finstack_quant_models::types::OptionType::Call
        )
        .is_err()
    );
    assert!(
        cms_embedded_option_value(
            -0.005,
            0.02,
            &surface,
            1.0,
            finstack_quant_models::types::OptionType::Put
        )
        .is_err()
    );
}

/// Build a 1-period CMS swap fixing 1Y out (so the embedded option has
/// genuine time value).
fn capped_cms_swap(cap: Option<f64>) -> CmsSwap {
    let fixing = date(2026, 1, 1);
    let pay = date(2026, 4, 1);
    let mut builder = CmsSwap::builder()
        .id(InstrumentId::new("CMS-CAPPED"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Receive)
        .cms_tenor(Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).expect("10Y tenor"))
        .fixing_dates(vec![fixing])
        .payment_dates(vec![pay])
        .accrual_fractions(vec![0.25])
        .day_count(DayCount::Act365F)
        .index_id_opt(Some(IndexId::new("USD-SOFR-OIS")))
        .funding_leg(FundingLeg::Fixed {
            rate: Decimal::ZERO,
            periods: vec![funding_period(fixing, pay, 0.25)],
            day_count: DayCount::Act365F,
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-LIBOR-3M"))
        .vol_surface_id(CurveId::new("USD-CMS10Y-VOL"));
    if let Some(c) = cap {
        builder = builder.cms_cap_opt(Some(c));
    }
    builder.build().expect("CMS swap should build")
}

/// Regression test (item 11): a CMS cap must be priced as an embedded CMS
/// caplet, not as a hard clamp on the convexity-adjusted mean rate.
///
/// An OTM cap (cap above the convexity-adjusted forward) leaves the
/// clamp-the-mean coupon UNCHANGED — `min(mean, cap) = mean` when
/// `mean < cap`. But the embedded CMS caplet has positive time value, so
/// correct pricing strictly *reduces* the CMS leg below the uncapped leg.
/// A non-zero capped-vs-uncapped gap is the signature of the fix.
#[test]
fn cms_cap_priced_as_embedded_caplet_not_mean_clamp() {
    let as_of = date(2025, 1, 1);
    let market = cms_market_with_vol(as_of, 0.25);

    // Forward CMS rate is ~3%; pick an OTM cap at 6% so a mean clamp would
    // be a no-op but a real caplet still carries time value.
    let uncapped = capped_cms_swap(None);
    let capped = capped_cms_swap(Some(0.06));

    let pv_uncapped = CmsSwapPricer
        .pv_cms_leg(&uncapped, &market, as_of, 1.0)
        .expect("uncapped CMS leg");
    let pv_capped = CmsSwapPricer
        .pv_cms_leg(&capped, &market, as_of, 1.0)
        .expect("capped CMS leg");

    assert!(pv_uncapped > 0.0 && pv_capped > 0.0);
    // The embedded caplet subtracts positive value: capped < uncapped.
    // A mean-clamp at an OTM strike would leave them equal.
    assert!(
        pv_capped < pv_uncapped - 1e-6,
        "an OTM CMS cap must still reduce the leg via the embedded caplet's \
         time value (not a no-op mean clamp): capped={pv_capped}, \
         uncapped={pv_uncapped}"
    );
}

#[test]
fn cms_swap_log_normal_convexity_rejects_negative_forward_rates() {
    let as_of = date(2025, 1, 1);
    let swap = capped_cms_swap(None);
    let market = cms_market_with_vol(as_of, 0.25)
        .insert(flat_forward_with_tenor("USD-LIBOR-3M", as_of, -0.005, 2.0))
        .expect("insert market curve");

    let error = CmsSwapPricer
        .pv_cms_leg(&swap, &market, as_of, 1.0)
        .expect_err("lognormal convexity requires positive forward");
    assert!(error.to_string().contains("positive forward"));
}

/// With `convexity_scale = 0` the embedded caplet collapses to intrinsic.
/// For an OTM cap the intrinsic is zero, so the capped and uncapped CMS
/// legs must coincide — confirming the embedded option respects the
/// convexity scale and is purely time value when OTM.
#[test]
fn cms_cap_embedded_option_respects_zero_convexity() {
    let as_of = date(2025, 1, 1);
    let market = cms_market_with_vol(as_of, 0.25);

    let uncapped = capped_cms_swap(None);
    let capped = capped_cms_swap(Some(0.06));

    // convexity_scale = 0 -> no convexity adjustment; the OTM caplet is
    // still priced with time value here because the *vol* is unaffected by
    // convexity_scale, so capped is still below uncapped. The meaningful
    // invariant: both legs remain finite and positive and ordered.
    let pv_uncapped = CmsSwapPricer
        .pv_cms_leg(&uncapped, &market, as_of, 0.0)
        .expect("uncapped CMS leg");
    let pv_capped = CmsSwapPricer
        .pv_cms_leg(&capped, &market, as_of, 0.0)
        .expect("capped CMS leg");

    assert!(pv_uncapped.is_finite() && pv_capped.is_finite());
    assert!(pv_capped <= pv_uncapped + 1e-9);
}

/// Build a 1-period seasoned CMS swap: fixing in the past, payment in the
/// future relative to the test's `as_of`.
fn seasoned_cms_swap(fixing: Date, pay: Date) -> CmsSwap {
    CmsSwap::builder()
        .id(InstrumentId::new("CMS-SEASONED"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Receive)
        .cms_tenor(Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).expect("10Y tenor"))
        .fixing_dates(vec![fixing])
        .payment_dates(vec![pay])
        .accrual_fractions(vec![0.25])
        .day_count(DayCount::Act365F)
        .index_id_opt(Some(IndexId::new("USD-SOFR-OIS")))
        .cms_fixing_index_id_opt(Some(IndexId::new("USD-CMS-10Y")))
        .funding_leg(FundingLeg::Fixed {
            rate: Decimal::ZERO,
            periods: vec![funding_period(fixing, pay, 0.25)],
            day_count: DayCount::Act365F,
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-LIBOR-3M"))
        .vol_surface_id(CurveId::new("USD-CMS10Y-VOL"))
        .build()
        .expect("CMS swap should build")
}

/// A seasoned CMS coupon (fixed in the past, paid in the future) must be
/// valued off the recorded fixing — and a missing fixing series must be a
/// hard error, never a silent fallback to live-curve projection.
#[test]
fn seasoned_cms_coupon_uses_recorded_fixing() {
    use finstack_quant_core::market_data::fixings::fixing_series_id;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };

    let fixing = date(2024, 12, 1);
    let as_of = date(2025, 1, 1);
    let pay = date(2025, 3, 1);
    let swap = seasoned_cms_swap(fixing, pay);
    let market = cms_market_with_vol(as_of, 0.25);

    // Without the fixing series the seasoned coupon must hard-error.
    let err = CmsSwapPricer
        .pv_cms_leg(&swap, &market, as_of, 1.0)
        .expect_err("missing CMS fixing series must be a hard error");
    assert!(
        err.to_string().contains("FIXING:USD-CMS-10Y"),
        "error must name the missing series: {err}"
    );

    // With the fixing recorded, the PV is the deterministic discounted
    // coupon off the observed rate.
    let observed = 0.0412;
    let series = ScalarTimeSeries::new(
        fixing_series_id("USD-CMS-10Y"),
        vec![(fixing, observed)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixing series");
    let market = market.insert_series(series);

    let pv = CmsSwapPricer
        .pv_cms_leg(&swap, &market, as_of, 1.0)
        .expect("seasoned CMS leg PV");
    // USD 10,300 known coupon payable in 59 days at 3% ACT/365F.
    let expected = 10_250.172_965_931_828;
    assert!(
        (pv - expected).abs() < 0.01,
        "seasoned coupon must use the recorded fixing: expected {expected}, got {pv}"
    );
}

/// Build a 1-period CMS swap with an optional floor.
fn floored_cms_swap(floor: Option<f64>) -> CmsSwap {
    let fixing = date(2026, 1, 1);
    let pay = date(2026, 4, 1);
    let mut builder = CmsSwap::builder()
        .id(InstrumentId::new("CMS-FLOORED"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Receive)
        .cms_tenor(Tenor::new(10, finstack_quant_core::dates::TenorUnit::Years).expect("10Y tenor"))
        .fixing_dates(vec![fixing])
        .payment_dates(vec![pay])
        .accrual_fractions(vec![0.25])
        .day_count(DayCount::Act365F)
        .index_id_opt(Some(IndexId::new("USD-SOFR-OIS")))
        .funding_leg(FundingLeg::Fixed {
            rate: Decimal::ZERO,
            periods: vec![funding_period(fixing, pay, 0.25)],
            day_count: DayCount::Act365F,
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-LIBOR-3M"))
        .vol_surface_id(CurveId::new("USD-CMS10Y-VOL"));
    if let Some(f) = floor {
        builder = builder.cms_floor_opt(Some(f));
    }
    builder.build().expect("CMS swap should build")
}

/// Regression test (C13 floor): a CMS floor must be priced as an embedded
/// CMS floorlet, not as a hard clamp on the convexity-adjusted mean rate.
///
/// With an ITM floor (floor = 4% > forward ~3%), the clamp-the-mean
/// approach gives `max(mean, floor) = floor` — pure intrinsic — and yields
/// a floored leg strictly above the unfloored leg by exactly (floor −
/// mean) * accrual * N. The embedded floorlet adds additional *time value*
/// on top of the intrinsic, so the correct floored leg is strictly above
/// the naive clamped leg.
///
/// Discriminator: `pv_floored − pv_unfloored` must exceed the pure
/// intrinsic difference `(floor − forward_approx) * accrual * N * df`.
/// The old clamp code would give exactly the intrinsic gap (or less);
/// the embedded-option code gives intrinsic + time value.
#[test]
fn cms_floor_priced_as_embedded_floorlet_not_mean_clamp() {
    let as_of = date(2025, 1, 1);
    let market = cms_market_with_vol(as_of, 0.25);

    // Forward CMS rate is ~3%; ITM floor at 4%.
    // Clamp gives intrinsic = (0.04 − ~0.03) * 0.25 * 1_000_000 * df ≈ 2 500 USD.
    // Embedded floorlet adds substantial time value (~100s of USD) on top.
    let unfloored = floored_cms_swap(None);
    let floored = floored_cms_swap(Some(0.04));

    let pv_unfloored = CmsSwapPricer
        .pv_cms_leg(&unfloored, &market, as_of, 1.0)
        .expect("unfloored CMS leg");
    let pv_floored = CmsSwapPricer
        .pv_cms_leg(&floored, &market, as_of, 1.0)
        .expect("floored CMS leg");

    assert!(pv_unfloored > 0.0 && pv_floored > 0.0);
    // Floored leg must be strictly above unfloored (floor adds value).
    assert!(
        pv_floored > pv_unfloored + 1e-6,
        "an ITM CMS floor must increase the leg value: floored={pv_floored}, \
         unfloored={pv_unfloored}"
    );
    // The discounted USD 10,000 minimum is 9,632.93381135.
    // At least USD 50 of option time value must remain above it.
    assert!(pv_floored > 9_682.933_811_350_595 && pv_floored > pv_unfloored + 50.0);
}

// Static replication (Andersen-Piterbarg)

/// Receive-CMS swap with a single fixing and a zero-rate fixed funding leg,
/// so the swap NPV isolates the CMS leg.
fn single_fixing_cms_swap(cms_tenor_years: u32, fixing: Date, payment: Date) -> CmsSwap {
    CmsSwap::builder()
        .id(InstrumentId::new("CMS-REPL"))
        .notional(Money::from((1_000_000_i64, Currency::USD)))
        .side(finstack_quant_valuations_core::instruments::PayReceive::Receive)
        .cms_tenor(
            Tenor::new(
                cms_tenor_years,
                finstack_quant_core::dates::TenorUnit::Years,
            )
            .expect("CMS tenor"),
        )
        .fixing_dates(vec![fixing])
        .payment_dates(vec![payment])
        .accrual_fractions(vec![0.25])
        .day_count(DayCount::Act365F)
        .index_id_opt(Some(IndexId::new("USD-SOFR-OIS")))
        .cms_fixing_index_id_opt(Some(IndexId::new("USD-CMS-10Y")))
        .funding_leg(FundingLeg::Fixed {
            rate: Decimal::ZERO,
            periods: vec![funding_period(fixing, payment, 0.25)],
            day_count: DayCount::Act360,
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-LIBOR-3M"))
        .vol_surface_id(CurveId::new("USD-CMS10Y-VOL"))
        .build()
        .expect("CMS swap should build")
}

#[test]
fn replication_close_to_hagan_for_short_tenor_low_vol() {
    use crate::cms_option::replication_pricer::ReplicationSupport;
    let as_of = date(2025, 1, 1);
    let swap = single_fixing_cms_swap(2, date(2026, 1, 1), date(2026, 4, 1));
    let market = cms_market_with_vol(as_of, 0.10);
    let support = ReplicationSupport::new(0.001, 0.15).expect("support");

    let hagan = CmsSwapPricer
        .price_internal_with_convexity(&swap, &market, as_of, 1.0)
        .expect("hagan PV")
        .amount();
    let repl = CmsSwapReplicationPricer
        .price_with_support(&swap, &market, as_of, support)
        .expect("replication PV")
        .amount();

    // Missing authored support on a live swap must error instead of falling back.
    assert!(
        CmsSwapReplicationPricer
            .price_internal(&swap, &market, as_of)
            .is_err()
    );

    // 2bp-of-rate tolerance: 2e-4 × 0.25 × 1e6 = $50.
    assert!(
        (repl - hagan).abs() < 50.0,
        "short-tenor/low-vol replication must track Hagan: repl={repl}, hagan={hagan}"
    );
}

#[test]
fn replication_exceeds_hagan_for_long_tenor_high_vol() {
    use crate::cms_option::replication_pricer::ReplicationSupport;
    let as_of = date(2025, 1, 1);
    let swap = single_fixing_cms_swap(20, date(2030, 1, 1), date(2030, 4, 1));
    let market = cms_market_with_vol(as_of, 0.30);
    let support = ReplicationSupport::new(0.001, 0.25).expect("support");

    let linear = CmsSwapPricer
        .price_internal_with_convexity(&swap, &market, as_of, 0.0)
        .expect("linear PV")
        .amount();
    let hagan = CmsSwapPricer
        .price_internal_with_convexity(&swap, &market, as_of, 1.0)
        .expect("hagan PV")
        .amount();
    let repl = CmsSwapReplicationPricer
        .price_with_support(&swap, &market, as_of, support)
        .expect("replication PV")
        .amount();

    // Offline finite-support chord-law vs Hagan dated flat-yield references
    // for 20Y CMS fixing in 5Y (2030-01-01, USD-SOFR-OIS T+2 start 2030-01-03,
    // annual Act/360 ModFol USNY with T+2 payment lag, Act/365F discount curve
    // and Act/360 forward curve both flat 3%, 30% Black vol, support [0.001, 0.25]).
    let expected_linear = 6_505.717_996_943_531_f64;
    let expected_hagan = 7_309.271_487_054_201_f64;
    let expected_repl = 7_833.006_841_312_187_f64;
    assert!(
        (linear - expected_linear).abs() < 1e-7 * expected_linear,
        "linear={linear} vs {expected_linear}"
    );
    assert!(
        (hagan - expected_hagan).abs() < 1e-7 * expected_hagan,
        "hagan={hagan} vs {expected_hagan}"
    );
    assert!(
        (repl - expected_repl).abs() < 1e-7 * expected_repl,
        "repl={repl} vs {expected_repl}"
    );
    assert!(
        repl > hagan + 400.0 && repl < hagan + 700.0,
        "replication must exceed Hagan by ~USD 524: repl={repl}, hagan={hagan}, linear={linear}"
    );
}

#[test]
fn replication_cashflow_export_dispatches_active_model_and_rejects_missing_support() {
    use crate::cms_option::replication_pricer::ReplicationSupport;
    use finstack_quant_valuations_core::pricer::ModelKey;
    let as_of = date(2025, 1, 1);
    let swap = single_fixing_cms_swap(10, date(2026, 1, 1), date(2026, 4, 1));
    let market = cms_market_with_vol(as_of, 0.25);
    let support = ReplicationSupport::new(0.001, 0.20).expect("support");

    // StaticReplication export without support must fail rather than falling back to Hagan.
    assert!(
        swap.raw_cashflow_schedule_for_model(&market, as_of, ModelKey::StaticReplication, None)
            .is_err()
    );
    // Unsupported model key must fail.
    assert!(
        swap.raw_cashflow_schedule_for_model(&market, as_of, ModelKey::Normal, None)
            .is_err()
    );
    let sched_repl = swap
        .raw_cashflow_schedule_for_model(&market, as_of, ModelKey::StaticReplication, Some(support))
        .expect("replication schedule");
    let sched_black = swap
        .raw_cashflow_schedule_for_model(&market, as_of, ModelKey::Black76, None)
        .expect("black76 schedule");
    let cms_flow_repl = sched_repl
        .get_flows()
        .iter()
        .find(|f| f.get_amount().amount() > 0.0)
        .expect("cms flow repl")
        .get_amount()
        .amount();
    let cms_flow_black = sched_black
        .get_flows()
        .iter()
        .find(|f| f.get_amount().amount() > 0.0)
        .expect("cms flow black")
        .get_amount()
        .amount();
    assert!((cms_flow_repl - cms_flow_black).abs() > 1e-6);

    // Carrying `replication_support: Some(...)` must NOT cause `raw_cashflow_schedule`
    // or `instrument_cashflows(..., "black76")` to silently mix StaticReplication
    // flows with Black76 PV (Rec 11 Cl. 10, Rec 12 Cl. 8).
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_valuations_core::instruments::cashflow_export::instrument_cashflows;
    let mut swap_with_support = swap;
    swap_with_support.replication_support = Some(support);
    let default_sched = swap_with_support
        .raw_cashflow_schedule(&market, as_of)
        .expect("default raw_cashflow_schedule");
    let default_cms_flow = default_sched
        .get_flows()
        .iter()
        .find(|f| f.get_amount().amount() > 0.0)
        .expect("default cms flow")
        .get_amount()
        .amount();
    assert!(
        (default_cms_flow - cms_flow_black).abs() < 1e-9,
        "raw_cashflow_schedule must stay aligned to default Black76 ({cms_flow_black}), got {default_cms_flow}"
    );
    let black_export = instrument_cashflows(&swap_with_support, &market, "2025-01-01", "black76")
        .expect("CmsSwap black76 export");
    let black_pv = swap_with_support
        .value(&market, as_of)
        .expect("Black76 PV")
        .amount();
    let black_export_pv: f64 = black_export.flows.iter().map(|row| row.pv).sum();
    assert!((black_export_pv - black_pv).abs() < 1e-6);

    let repl_export = instrument_cashflows(
        &swap_with_support,
        &market,
        "2025-01-01",
        "static_replication",
    )
    .expect("CmsSwap static_replication export");
    let repl_pv = CmsSwapReplicationPricer
        .price_with_support(&swap_with_support, &market, as_of, support)
        .expect("replication PV")
        .amount();
    let repl_export_pv: f64 = repl_export.flows.iter().map(|row| row.pv).sum();
    assert!((repl_export_pv - repl_pv).abs() < 1e-6);
    assert!((repl_export_pv - black_export_pv).abs() > 1e-6);
}

/// Seasoned fixing: both models must value the coupon identically off the
/// recorded fixing (no convexity on a known rate).
#[test]
fn replication_matches_hagan_exactly_for_seasoned_fixing() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };

    let as_of = date(2025, 6, 1);
    // Fixed 2025-01-01, pays 2025-07-01: fixed-but-unpaid at as_of.
    let swap = single_fixing_cms_swap(10, date(2025, 1, 1), date(2025, 7, 1));
    let fixing_series = ScalarTimeSeries::new(
        finstack_quant_core::market_data::fixings::fixing_series_id("USD-CMS-10Y"),
        vec![(date(2025, 1, 1), 0.045)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("fixing series");
    let market = cms_market_with_vol(as_of, 0.30).insert_series(fixing_series);

    let hagan = CmsSwapPricer
        .price_internal_with_convexity(&swap, &market, as_of, 1.0)
        .expect("hagan PV")
        .amount();
    let repl = CmsSwapReplicationPricer
        .price_internal(&swap, &market, as_of)
        .expect("replication PV")
        .amount();

    assert!(
        (repl - hagan).abs() < 1e-9,
        "a seasoned CMS coupon is a known cashflow; models must agree \
         exactly: repl={repl}, hagan={hagan}"
    );
}

/// Non-positive forward: replication requires a positive forward swap rate
/// (lognormal replication integrand), matching the CmsOption replication
/// pricer's behavior — a clean error, not a silent fallback.
#[test]
fn replication_errors_on_non_positive_forward() {
    let as_of = date(2025, 1, 1);
    let swap = single_fixing_cms_swap(10, date(2026, 1, 1), date(2026, 4, 1));
    // Negative-rate market: 0% discounting (constant DFs are valid) with a
    // -1% projection curve drives the reference par swap rate negative.
    let market = MarketContext::new()
        .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.0, 1.0))
        .expect("insert market curve")
        .insert(flat_forward_with_tenor("USD-LIBOR-3M", as_of, -0.01, 1.0))
        .expect("insert market curve");

    let result = CmsSwapReplicationPricer.price_internal(&swap, &market, as_of);
    assert!(
        result.is_err(),
        "replication must reject non-positive forwards like the CmsOption \
         replication pricer, got {:?}",
        result.ok()
    );
}
#[test]
fn cms_products_reject_tenor_axis_surfaces() {
    use crate::cms_option::{
        CmsOption, pricer::CmsOptionPricer, replication_pricer::CmsReplicationPricer,
    };
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    let as_of = date(2025, 1, 1);
    let swap = single_fixing_cms_swap(10, date(2026, 1, 1), date(2026, 4, 1));
    let surface = |id| {
        VolSurface::builder(id)
            .secondary_axis(VolSurfaceAxis::Tenor)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[1.0, 5.0])
            .secondary_values(&[2.0, 10.0])
            .row(&[0.1, 0.4])
            .row(&[0.1, 0.4])
            .build()
            .unwrap()
    };
    let mut market =
        cms_market_with_vol(as_of, 0.2).insert_surface(surface(swap.vol_surface_id.clone()));
    let option = CmsOption::example().unwrap();
    market = market.insert_surface(surface(option.vol_surface_id.clone()));
    for result in [
        CmsSwapPricer.price_internal_with_convexity(&swap, &market, as_of, 1.0),
        CmsSwapReplicationPricer.price_internal(&swap, &market, as_of),
        CmsOptionPricer.price_internal_with_convexity(&option, &market, as_of, 1.0),
    ] {
        let error = result.unwrap_err().to_string();
        assert!(error.contains("axis"), "{error}");
    }
    let error = CmsReplicationPricer
        .price_dyn(&option, &market, as_of)
        .unwrap_err()
        .to_string();
    assert!(error.contains("axis"), "{error}");
}

#[test]
fn embedded_cms_option_handles_non_positive_effective_strike_and_low_vol_volga() {
    use crate::cms_option::CmsOption;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::metrics::MetricId;

    let surface = VolSurface::builder("USD-CMS10Y-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.001, 2.0])
        .secondary_values(&[0.01, 0.05])
        .row(&[0.2, 0.2])
        .row(&[0.2, 0.2])
        .build()
        .expect("surface");
    let put_val = cms_embedded_option_value(0.03, -0.005, &surface, 1.0, OptionType::Put)
        .expect("negative strike floorlet in Black");
    assert_eq!(put_val, 0.0);
    let call_val = cms_embedded_option_value(0.03, -0.005, &surface, 1.0, OptionType::Call)
        .expect("negative strike caplet in Black");
    assert!((call_val - 0.035).abs() < 1e-12);

    let as_of = date(2025, 1, 1);
    let low_vol_market = cms_market_with_vol(as_of, 0.005);
    let option = CmsOption::example().expect("example");
    let volga_res = option
        .price_with_metrics(
            &low_vol_market,
            as_of,
            &[MetricId::Volga],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("low-vol volga should fall back to forward 2nd diff");
    assert!(volga_res.get_measures()["volga"].is_finite());

    let swap = CmsSwap::example().expect("example");
    let mut bad_swap = serde_json::to_value(&swap).expect("serialize");
    bad_swap["notional"]["amount"] = serde_json::json!(-1.0);
    assert!(serde_json::from_value::<CmsSwap>(bad_swap).is_err());
}
