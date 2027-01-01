//! Coupon, strike and inflation terms share one wire vocabulary:
//!
//! - the margin over a floating or CMS index is `spread_bp` / `cms_spread_bp`
//!   (a `Decimal` in basis points);
//! - the fixing lag is `reset_lag_days`;
//! - a flat contractual rate is `fixed_rate: Decimal`;
//! - the index multiplier is `gearing`;
//! - structured-credit floors are `index_floor_bp` / `all_in_floor_bp`;
//! - explicit schedules are `start_date` plus `payment_dates`, and the CMS swap
//!   schedule vectors carry no `cms_` prefix;
//! - an option strike is `strike`, and a CMS tenor is a `Tenor`;
//! - the commodity swap fixed price is an `f64` per unit;
//! - the base reference CPI is `base_cpi`, and the contractual inflation lag
//!   and interpolation are `lag` / `interpolation`.
//!
//! Each retired spelling is rejected by `deny_unknown_fields`. Fixed USD
//! regression pins check the economics of each input, and exact
//! legacy wire snapshots separately guard the string encoding where available.

use super::pricing_cases::{FACILITY, PvReference, SENIOR_NOTE, price_case, pricing_cases};
use serde_json::Value;

/// USD regression pins for the pricing catalogue. Each entry's comment states its
/// basis.
const PINNED_PV: &[(&str, PvReference)] = &[
    ("asset_backed_facility", FACILITY),
    // QuantLib 1.43 SOFR fixing/index dates, Fed payment dates, unadjusted
    // ACT/360 accruals, 20% Black volatility (`coupon_reference.py`).
    ("cap_floor", PvReference::Usd(493_124.898_443_061_8)),
    // QuantLib 1.43 Fed calendar, T+2, adjusted ACT/360 swap accruals.
    // Offline Decimal projection and Hagan duration correction, Black at 20%.
    // CMS spread option pins the converged 256-point Gauss-Legendre integral
    // with a 5e-7 USD quadrature tolerance (decoupled from production's
    // 20-point Gauss-Hermite truncation order, which sits ~1.35e-7 below).
    (
        "cms_option",
        PvReference::WireAndUsd("147751.59786593716", 147_751.597_865_937_16),
    ),
    (
        "cms_spread_option",
        // Rec 11 dated flat-yield par annuity (2BD USD-SOFR-OIS payment lag).
        PvReference::UsdTol(14_334.326_411_810_7, 5e-7),
    ),
    (
        "cms_swap",
        PvReference::WireAndUsd("-99620.37154930248", -99_620.371_549_302_48),
    ),
    // Twelve monthly USD 5k settlements through the Dec 31 stub on
    // weekends_only modified_following payment dates (60-digit Decimal:
    // 57,239.012329849495), then the Jan 3 to July 1 ACT/360 net deposit
    // cashflows (separate contract).
    (
        "commodity_swap",
        PvReference::WireAndUsd("57239.0123298495", 57_239.012_329_849_5),
    ),
    (
        "deposit",
        PvReference::WireAndUsd("725.21946906583275", 725.219_469_065_845_9),
    ),
    // Receive-fixed 3x6 FRA settled at start date, ACT/360 (`coupon_reference.py`).
    (
        "forward_rate_agreement",
        PvReference::Usd(13_774.892_753_729_828),
    ),
    (
        // October CPI at 14/31, Jan 15 ACT/365F projection, 20% Black
        // on annualized CPI ratios to the lagged Oct 15 fixing.
        "inflation_cap_floor",
        PvReference::Usd(3_742.853_206_916_297_4),
    ),
    // Decimal TIPS PV (`facility_reference.py`). Semiannual 1.25% real coupons plus
    // par, three-month lag, CPI 14/31 into each April or October, base
    // 100. The catalogue zero-volatility maturity floor is out of the money.
    (
        "inflation_linked_bond",
        PvReference::Usd(3_359_979.722_766_133),
    ),
    (
        "inflation_swap",
        PvReference::WireAndUsd("-4080.8032", -4_080.803_2),
    ),
    // JPY equity carry with 60 bp total dividend and quanto adjustment,
    // 4,000 units at contractual FX, USD discounting.
    ("quanto_option", PvReference::Usd(257_243.971_268_777_15)),
    // Independent 52-digit Gaussian replay of 32 antithetic Philox pairs,
    // scenario registry-pr020, streams 0–31. Keys are 0x55820e6748e5df0c
    // and 0x8ec4c7a2307d3be7. At each contractual fixing, apply the
    // centered OU shock and convexity term to gross SOFR accumulation
    // (ANALYTIC-24). Divide net growth by ACT/360 to the unadjusted
    // six-month maturity, e.g. June 30 to December 30. Accrue the coupon
    // to payment, e.g. December 31. Jointly sample the ACT/365F short
    // rate integral by Gaussian Cholesky and discount each payment there.
    // The same draws with additive basis reproduce the former USD values
    // 1_006_976.485_460_157_2 and 886_842.096_526_202_9. These are seeded
    // path checks and do not measure sampling accuracy.
    ("snowball", PvReference::Usd(1_007_091.728_625_394_6)),
    ("tarn", PvReference::Usd(886_815.428_475_843_5)),
    ("structured_credit", SENIOR_NOTE),
    (
        "yoy_inflation_swap",
        PvReference::WireAndUsd("-13354.316264726407", -13_354.316_264_726_41),
    ),
];

// The original Black implementation emitted these exact USD amounts.
// ANALYTIC-01/02 changed the arithmetic. Check the archived amounts through
// the Money codec independently of the USD price controls above. price_case
// also requires exact price equality on replay of the current instrument.
#[test]
fn archived_black_amounts_retain_their_decimal_encoding() {
    for amount in ["3742.8532069163152", "257243.97126877715"] {
        let wire = serde_json::json!({"amount": amount, "currency": "USD"});
        let money: finstack_quant_core::money::Money =
            serde_json::from_value(wire.clone()).expect("archived USD");
        assert_eq!(serde_json::to_value(money).expect("encoded USD"), wire);
    }
}

#[test]
fn migrated_examples_reprice_to_reference() {
    let cases = pricing_cases();
    for &(ty, expected) in PINNED_PV {
        expected.check(ty, price_case(&cases, ty, &[]));
    }
}

/// A pricing case, the instrument patches that set a non-zero input, and the
/// reference PV for that economic input.
type RescaleCheck = (&'static str, Vec<(Value, Value)>, PvReference);

/// Inputs whose unit changed (a decimal margin or floor now quoted in basis
/// points) reprice to the reviewed PV for the same economic input, when the
/// example's zero default is replaced by a non-zero value.
#[test]
fn rescaled_inputs_reprice_to_reference() {
    use serde_json::json;
    let cases = pricing_cases();
    let spec = |key: &str| json!(["instrument", "spec", key]);
    let checks: Vec<RescaleCheck> = vec![
        (
            // 15bp margin over the cap index (was the decimal `spread` 0.0015).
            "cap_floor",
            vec![(spec("spread_bp"), json!("15"))],
            PvReference::Usd(550_838.243_547_780_7),
        ),
        (
            // 25bp over the CMS rate and a 10bp floating funding margin (were
            // the decimal `cms_spread` 0.0025 and funding `spread` 0.001).
            "cms_swap",
            vec![
                (spec("cms_spread_bp"), json!("25")),
                (
                    spec("funding_leg"),
                    json!({
                        "type": "floating",
                        "spread_bp": "10",
                        "periods": [
                            {"accrual_start": "2025-03-20", "accrual_end": "2025-06-20", "payment_date": "2025-06-20", "reset_date": "2025-03-20", "accrual_year_fraction": 0.25},
                            {"accrual_start": "2025-06-20", "accrual_end": "2025-09-20", "payment_date": "2025-09-22", "reset_date": "2025-06-20", "accrual_year_fraction": 0.25},
                            {"accrual_start": "2025-09-20", "accrual_end": "2025-12-20", "payment_date": "2025-12-22", "reset_date": "2025-09-20", "accrual_year_fraction": 0.25},
                            {"accrual_start": "2025-12-20", "accrual_end": "2026-03-20", "payment_date": "2026-03-20", "reset_date": "2025-12-20", "accrual_year_fraction": 0.25}
                        ],
                        "day_count": "act_360",
                        "forward_curve_id": "USD-SOFR-3M"
                    }),
                ),
            ],
            // The funding leg accrues its explicit 0.25 fractions, distinct
            // from the 92/92/91/90-day projection-factor spans.
            // Rec 11 dated flat-yield par annuity (2BD USD-SOFR-OIS payment lag).
            PvReference::WireAndUsd("-19240.475525582093", -19_240.475_525_582_093),
        ),
        (
            // A floating pool asset at SOFR + 450bp with a 5000bp index floor
            // (was the decimal `index_floor` 0.5); the floor binds every period.
            "structured_credit",
            vec![
                (
                    json!([
                        "instrument",
                        "spec",
                        "pool",
                        "assets",
                        0,
                        "forward_curve_id"
                    ]),
                    json!("USD-SOFR-3M"),
                ),
                (
                    json!(["instrument", "spec", "pool", "assets", 0, "reset_lag_days"]),
                    json!(2),
                ),
                (
                    json!(["instrument", "spec", "pool", "assets", 0, "spread_bp"]),
                    json!(450.0),
                ),
                (
                    json!(["instrument", "spec", "pool", "assets", 0, "index_floor_bp"]),
                    json!(5000.0),
                ),
            ],
            // Senior-note schedule (`facility_reference.py`), 54.5% asset coupon with
            // the floor binding. All senior interest is covered.
            PvReference::Usd(109_039_473.364_704_4),
        ),
    ];
    for (ty, extra, expected) in checks {
        expected.check(ty, price_case(&cases, ty, &extra));
    }
}

/// Serialize `instrument`, insert `retired` with `value` into the object at
/// `pointer` (JSON pointer, `""` for the root), and require a rejection that
/// names the retired key.
fn assert_rejects_at<T: serde::Serialize + serde::de::DeserializeOwned>(
    instrument: &T,
    pointer: &str,
    retired: &str,
    value: Value,
) {
    let mut json = serde_json::to_value(instrument).expect("serialize");
    json.pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .unwrap_or_else(|| panic!("{pointer} must be an object"))
        .insert(retired.to_string(), value);
    let err = serde_json::from_value::<T>(json)
        .err()
        .unwrap_or_else(|| panic!("retired key {retired} must be rejected"));
    assert!(err.to_string().contains(retired), "{retired}: {err}");
}

#[test]
// schema-rejection-test: CapFloor `spread`, CmsSwap `cms_spread`, AssetBackedFacility `margin_bp`
fn retired_margin_keys_are_rejected() {
    use finstack_quant_valuations::instruments::fixed_income::asset_backed_facility::AssetBackedFacility;
    use finstack_quant_valuations::instruments::rates::cap_floor::CapFloor;
    use finstack_quant_valuations::instruments::rates::cms_swap::CmsSwap;
    use serde_json::json;
    assert_rejects_at(
        &CapFloor::example().expect("cap"),
        "",
        "spread",
        json!("0.001"),
    );
    assert_rejects_at(
        &CmsSwap::example().expect("example"),
        "",
        "cms_spread",
        json!(0.001),
    );
    assert_rejects_at(
        &AssetBackedFacility::example().expect("facility"),
        "",
        "margin_bp",
        json!(600.0),
    );
}

#[test]
// schema-rejection-test: CmsSwap funding-leg `spread`
fn retired_cms_funding_spread_is_rejected() {
    use finstack_quant_valuations::instruments::rates::cms_swap::CmsSwap;
    use serde_json::json;
    let mut json = serde_json::to_value(CmsSwap::example().expect("example")).expect("serialize");
    let leg = json["funding_leg"].as_object_mut().expect("funding leg");
    leg.insert("type".into(), json!("floating"));
    leg.remove("rate");
    leg.insert("spread_bp".into(), json!("10"));
    leg.insert("spread".into(), json!(0.001));
    leg.insert("forward_curve_id".into(), json!("USD-SOFR-3M"));
    let err = serde_json::from_value::<CmsSwap>(json).expect_err("spread is retired");
    assert!(err.to_string().contains("unknown field `spread`"), "{err}");
}

#[test]
// schema-rejection-test: CmsSwap `cms_fixing_dates`, `cms_payment_dates`, `cms_accrual_fractions`, `cms_day_count`
fn retired_cms_schedule_prefix_is_rejected() {
    use finstack_quant_valuations::instruments::rates::cms_swap::CmsSwap;
    use serde_json::json;
    for (retired, value) in [
        ("cms_fixing_dates", json!(["2025-03-20"])),
        ("cms_payment_dates", json!(["2025-06-20"])),
        ("cms_accrual_fractions", json!([0.25])),
        ("cms_day_count", json!("act_365f")),
    ] {
        assert_rejects_at(&CmsSwap::example().expect("example"), "", retired, value);
    }
}

#[test]
// schema-rejection-test: ForwardRateAgreement `reset_lag`, Deposit `quote_rate`
fn retired_lag_and_rate_keys_are_rejected() {
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;
    use finstack_quant_valuations::instruments::rates::fra::ForwardRateAgreement;
    use serde_json::json;
    assert_rejects_at(
        &ForwardRateAgreement::example().expect("fra"),
        "",
        "reset_lag",
        json!(2),
    );
    assert_rejects_at(
        &Deposit::example().expect("deposit"),
        "",
        "quote_rate",
        json!("0.045"),
    );
}

#[test]
// schema-rejection-test: Snowball `leverage`, `coupon_dates`; Tarn `coupon_dates`
fn retired_structured_note_keys_are_rejected() {
    use finstack_quant_valuations::instruments::exotics::snowball::Snowball;
    use finstack_quant_valuations::instruments::exotics::tarn::Tarn;
    use serde_json::json;
    let dates = json!(["2026-06-30", "2026-12-31"]);
    assert_rejects_at(
        &Snowball::example().expect("example"),
        "",
        "leverage",
        json!(1.0),
    );
    assert_rejects_at(
        &Snowball::example().expect("example"),
        "",
        "coupon_dates",
        dates.clone(),
    );
    assert_rejects_at(
        &Tarn::example().expect("example"),
        "",
        "coupon_dates",
        dates,
    );
}

#[test]
// schema-rejection-test: PoolAsset/RepLine `index_floor`, ReinvestmentAssumptions `coupon_floor`
fn retired_structured_credit_floor_keys_are_rejected() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
        AssetType, PoolAsset, ReinvestmentAssumptions, RepLine,
    };
    use serde_json::json;
    let maturity = time::macros::date!(2030 - 01 - 15);
    let balance = Money::new(1_000_000.0, Currency::USD).expect("money");
    let asset = PoolAsset::floating_rate_loan(
        "L",
        balance,
        "USD-SOFR-3M",
        400.0,
        maturity,
        DayCount::Act360,
        2,
    );
    assert_rejects_at(&asset, "", "index_floor", json!(0.01));
    let line = RepLine::new(
        "R",
        balance,
        0.07,
        maturity,
        DayCount::Act360,
        AssetType::FirstLienLoan {},
    );
    assert_rejects_at(&line, "", "index_floor", json!(0.01));
    let assumptions = ReinvestmentAssumptions {
        spread_bp: 350.0,
        price_pct: 99.0,
        maturity_months: 60,
        forward_curve_id: Some("USD-SOFR-3M".into()),
        reset_lag_days: Some(2),
        all_in_floor_bp: Some(100.0),
        day_count: DayCount::Act360,
    };
    assert_rejects_at(&assumptions, "", "coupon_floor", json!(0.01));
}

#[test]
// schema-rejection-test: QuantoOption `equity_strike`, InflationLinkedBond `base_index`
fn retired_strike_and_base_index_keys_are_rejected() {
    use finstack_quant_valuations::instruments::fixed_income::inflation_linked_bond::InflationLinkedBond;
    use finstack_quant_valuations::instruments::fx::quanto_option::QuantoOption;
    use serde_json::json;
    assert_rejects_at(
        &QuantoOption::example().expect("example"),
        "",
        "equity_strike",
        json!({"amount": "35000", "currency": "JPY"}),
    );
    assert_rejects_at(
        &InflationLinkedBond::example().expect("example"),
        "",
        "base_index",
        json!(100.0),
    );
}

#[test]
// schema-rejection-test: `lag_override`, `interpolation_override` on the inflation derivatives
fn retired_inflation_override_keys_are_rejected() {
    use finstack_quant_valuations::instruments::rates::inflation_cap_floor::InflationCapFloor;
    use finstack_quant_valuations::instruments::rates::inflation_swap::{
        InflationSwap, YoYInflationSwap,
    };
    use serde_json::json;
    for (retired, value) in [
        ("lag_override", json!({"months": 3})),
        ("interpolation_override", json!("linear")),
    ] {
        assert_rejects_at(
            &InflationSwap::example().expect("example"),
            "",
            retired,
            value.clone(),
        );
        assert_rejects_at(
            &YoYInflationSwap::example().expect("example"),
            "",
            retired,
            value.clone(),
        );
        assert_rejects_at(
            &InflationCapFloor::example().expect("example"),
            "",
            retired,
            value,
        );
    }
}

/// A CMS reference tenor must be a whole number of months: a week-based
/// tenor has no reference swap and is rejected with the field's wire path.
#[test]
fn cms_tenor_must_be_month_based() {
    use finstack_quant_core::dates::{Tenor, TenorUnit};
    use finstack_quant_valuations::instruments::rates::cms_swap::CmsSwap;
    let mut swap = CmsSwap::example().expect("example");
    swap.cms_tenor = Tenor::new(2, TenorUnit::Weeks).expect("tenor");
    let err = swap.validate().expect_err("week tenor is rejected");
    assert!(err.to_string().contains("CmsSwap cms_tenor"), "{err}");
}
