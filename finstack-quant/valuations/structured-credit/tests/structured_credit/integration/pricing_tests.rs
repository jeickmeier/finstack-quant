//! Integration tests for full pricing and metrics computation.
//!
//! Tests end-to-end pricing workflow with market data and metric requests.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use time::Month;

fn test_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn maturity_date() -> Date {
    Date::from_calendar_date(2030, Month::December, 31).unwrap()
}

fn create_simple_pool() -> AssetPool {
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "A1",
        Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
        0.06,
        Date::from_calendar_date(2029, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "A2",
        Money::new(3_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        Date::from_calendar_date(2028, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    pool
}

fn create_simple_clo_pool() -> AssetPool {
    let mut pool = AssetPool::new("CLO_POOL", DealType::Clo, Currency::USD);
    pool.assets.push(
        PoolAsset::fixed_rate_bond(
            "L1",
            Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
            0.06,
            Date::from_calendar_date(2029, Month::January, 1).unwrap(),
            finstack_quant_core::dates::DayCount::Thirty360,
        )
        .with_rating(finstack_quant_core::types::CreditRating::BB),
    );
    pool.assets.push(
        PoolAsset::fixed_rate_bond(
            "L2",
            Money::new(3_000_000.0, Currency::USD).expect("valid money fixture"),
            0.08,
            Date::from_calendar_date(2028, Month::January, 1).unwrap(),
            finstack_quant_core::dates::DayCount::Thirty360,
        )
        .with_rating(finstack_quant_core::types::CreditRating::B),
    );
    pool
}

fn create_simple_cmbs_pool() -> AssetPool {
    let mut pool = AssetPool::new("CMBS_POOL", DealType::Cmbs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "CMBS-LOAN-1",
        Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
        0.05,
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));
    pool
}

fn create_simple_tranches() -> TrancheStructure {
    let senior = Tranche::new(
        "SENIOR",
        0.0,
        100.0,
        TrancheSeniority::Senior,
        Money::new(8_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(35, 3),
        },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    TrancheStructure::new(vec![senior]).unwrap()
}

fn flat_discount_curve(rate: f64, base: Date) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        "USD-OIS",
        base,
        &[(0.0, rate), (1.0, rate), (5.0, rate)],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("discount curve")
}

// Offline 58-digit Python Decimal projection with NYSE Following dates,
// 3.5% ACT/360 on opening note par and 4% ACT/365F continuous discounting.
// ABS assumes monthly 1.5% ABS speed from month 12, 2% CDR and 45%
// recovery after 12 months, running live waterfall periods through the
// recovery tail (no $100 cleanup threshold, Rec 14).
const ABS_PV: f64 = 7_783_778.910_527_535;
const ABS_CLEAN: f64 = 7_759_667.799_416_424;
const ABS_ACCRUED: f64 = 24_111.111_111_111_11;

// Basic Pricing Tests

#[test]
fn test_structured_credit_value_computation() {
    // Arrange
    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    // Act
    let result = sc.value(&market, test_date());

    // Assert
    assert!(result.is_ok());
    let value = result.unwrap();
    assert!((value.amount() - ABS_PV).abs() < 1e-6);
}

#[test]
fn test_structured_credit_dirty_price() {
    // Arrange
    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    // Act
    let result = sc.price_with_metrics(
        &market,
        test_date(),
        &[MetricId::DirtyPrice, MetricId::DirtyPricePct],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    let result = result.expect("Structured credit clean/dirty pricing should succeed");
    assert!((result.get_measures()["dirty_price"] - ABS_PV).abs() < 1e-6);
    assert!((result.get_measures()["dirty_price_pct"] - 97.297_236_381_594_19).abs() < 1e-10);
}

#[test]
fn test_structured_credit_clean_price() {
    // Arrange
    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    // Act
    let result = sc.price_with_metrics(
        &market,
        test_date(),
        &[
            MetricId::DirtyPrice,
            MetricId::CleanPrice,
            MetricId::Accrued,
        ],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    let result = result.expect("Structured credit clean/dirty pricing should succeed");

    let dirty = result.get_measures()["dirty_price"];
    let clean = result.get_measures()["clean_price"];
    let accrued = result.get_measures()["accrued"];

    assert!((clean - ABS_CLEAN).abs() < 1e-6);
    assert!((accrued - ABS_ACCRUED).abs() < 1e-6);
    assert!((dirty - ABS_PV).abs() < 1e-6);
}

// Tranche Cashflow Tests

#[test]
fn test_structured_credit_tranche_cashflows_generated() {
    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    let cashflows = (sc)
        .tranche_cashflows("SENIOR", &market, test_date())
        .expect("tranche cashflows should be generated");

    assert!((cashflows.total_principal.amount() - 7_807_042.449_254_346).abs() < 1e-6);
    assert!((cashflows.total_writedown.amount() - 192_957.550_745_654_1).abs() < 1e-6);
}

#[test]
fn test_structured_credit_tranche_value_computation() {
    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    let pv = sc
        .value_tranche("SENIOR", &market, test_date())
        .expect("tranche PV should be computed");

    assert!((pv.amount() - ABS_PV).abs() < 1e-6);
}

// Metrics Suite Tests

#[test]
fn test_structured_credit_full_metric_suite() {
    // Arrange
    let mut sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_CLO".into(),
            pool: AssetPool {
                deal_type: DealType::Clo,
                ..create_simple_pool()
            },
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");
    // The quoted spread and yield require a market price. Use a clean par
    // quotation independent of the present value of the projected pool.
    sc.instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);

    // Act: Request comprehensive metrics
    let result = sc.price_with_metrics(
        &market,
        test_date(),
        &[
            MetricId::Accrued,
            MetricId::DirtyPrice,
            MetricId::CleanPrice,
            MetricId::WAL,
            MetricId::DurationMac,
            MetricId::DurationMod,
            MetricId::ZSpread,
            MetricId::Cs01,
            MetricId::SpreadDuration,
            MetricId::Ytm,
            MetricId::WAM,
            MetricId::CPR,
            MetricId::CDR,
        ],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(
        result.is_ok(),
        "Full metric suite should compute: {:?}",
        result.err()
    );

    let result = result.unwrap();
    assert_eq!(
        result.get_measures().len(),
        14,
        "13 metrics plus the deal's CS01 component"
    );
    // Same offline 58-digit Python Decimal projection on quarterly dates with
    // 20% CPR, 2% CDR, 60% recovery after 12 months, and live recovery tail
    // (no $100 cleanup threshold, Rec 14).
    for (key, expected, tolerance) in [
        ("accrued", 71_555.555_555_555_55, 1e-6),
        ("dirty_price", 7_843_798.770_566_287, 1e-6),
        ("clean_price", 7_772_243.215_010_732, 1e-6),
        ("wal", 2.374_607_167_268_633, 1e-10),
        ("duration_mac", 2.284_739_872_853_827_7, 1e-10),
        ("duration_mod", 2.269_450_618_626_904, 1e-10),
        ("z_spread", -0.012_877_176_935_16, 1e-10),
        ("cs01", -1_806.239_269_858_347, 1e-6),
        ("cs01::TEST_CLO", -1_806.239_269_858_347, 1e-6),
        ("spread_duration", 2.237_783_358_395_066, 1e-10),
        ("ytm", 0.026_947_939_032_353_6, 1e-6),
        ("wam", 3.626_712_328_767_123_2, 1e-10),
        ("cpr", 0.20, 1e-10),
        ("cdr", 0.02, 1e-10),
    ] {
        let actual = result.get_measures()[key];
        assert!(
            (actual - expected).abs() < tolerance,
            "{key}: {actual} vs {expected}"
        );
    }
}

#[test]
fn test_prepayment01_default01_nonzero_for_curve_specs() {
    // Regression: PSA/SDA curve specs ignore the flat `cpr`/`cdr` fields, so
    // bumping those fields produced identically-zero Prepayment01/Default01.
    // The calculators now bump `speed_multiplier` for curve-shaped specs.
    use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec};

    let mut sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS_CURVE_BUMPS".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");
    sc.credit_model.prepayment_spec = PrepaymentModelSpec::psa(1.5).expect("valid model");
    sc.credit_model.default_spec = DefaultModelSpec::sda_age(1.0).expect("valid model");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    let result = sc
        .price_with_metrics(
            &market,
            test_date(),
            &[MetricId::Prepayment01, MetricId::Default01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("curve-spec sensitivity metrics should compute");

    // Independent 58-digit Python Decimal schedule starting in seasoning month
    // 12, with 9% CPR and 0.6% CDR plateaus from month 30 and live recovery tail
    // (no $100 cleanup threshold, Rec 14).
    assert!((result.value.amount() - 7_852_225.025_109_591).abs() < 1e-8);
    assert!((result.get_measures()["prepayment01"] - 26.027_171_550_975).abs() < 1e-8);
    assert!((result.get_measures()["default01"] - (-1_035.346_121_864_79)).abs() < 1e-8);
}

#[test]
fn test_scenario_price_shock_scales_structured_credit_pv_and_dollar_risk_once() {
    use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec};
    use finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides;

    let mut baseline = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS_SCENARIO_RISK".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");
    baseline.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.06).expect("valid model");
    baseline.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.02).expect("valid model");
    baseline.credit_model.recovery_spec =
        finstack_quant_cashflows::builder::RecoveryModelSpec::constant(
            0.40,
            baseline.credit_model.recovery_spec.get_lag_months(),
        )
        .expect("valid recovery");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");
    let metrics = [
        MetricId::Prepayment01,
        MetricId::Default01,
        MetricId::Recovery01,
        MetricId::Severity01,
    ];
    let baseline_result = baseline
        .price_with_metrics(
            &market,
            test_date(),
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("baseline structured-credit metrics");

    let mut shocked = baseline;
    shocked.scenario_pricing_overrides =
        ScenarioPricingOverrides::default().with_scenario_price_shock_decimal(-0.10);
    let shocked_result = shocked
        .price_with_metrics(
            &market,
            test_date(),
            &metrics,
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("shocked structured-credit metrics");

    // Independent 42-digit Decimal projection of both monthly bullets.
    // Contractual ACT/360 note accrual starts on 2024-12-01. Apply 2% CDR
    // before 6% CPR, level 40% recovery after 12 months and continuous
    // 4% discounting on NYSE payment dates through 2030-01-02.
    // USD tolerances cover cancellation in central differences of USD 7m
    // PVs. The sensitivity checks retain the 1e-10 relative bound.
    // Independent 58-digit Python Decimal projection with live recovery tail
    // (no $100 cleanup threshold, Rec 14).
    assert!((baseline_result.value.amount() - 7_648_128.474_682_803).abs() < 1e-8);
    assert!((shocked_result.value.amount() - 6_883_315.627_214_523).abs() < 1e-8);
    let checks = [
        (
            MetricId::Prepayment01,
            69.589_807_620_262,
            62.630_826_858_236,
        ),
        (
            MetricId::Default01,
            -1_288.391_299_269_071,
            -1_159.552_169_342_164,
        ),
        (
            MetricId::Recovery01,
            4_417.346_909_953_491,
            3_975.612_218_958_142,
        ),
        (
            MetricId::Severity01,
            -4_417.346_909_953_491,
            -3_975.612_218_958_142,
        ),
    ];
    for (metric, base, stressed) in checks {
        for (result, expected) in [(&baseline_result, base), (&shocked_result, stressed)] {
            let actual = result.get_measures()[metric.as_str()];
            assert!(
                (actual - expected).abs() <= 1e-10 * f64::abs(base),
                "{}: got {actual}, expected {expected}",
                metric.as_str()
            );
        }
    }
}

#[test]
fn test_structured_credit_registry_exposes_clo_warf() {
    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_CLO_WARF".into(),
            pool: create_simple_clo_pool()
                .with_rating_factor_table(crate::structured_credit::rating_factors()),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    let result = sc
        .price_with_metrics(
            &market,
            test_date(),
            &[MetricId::CloWarf],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("CLO metric request should succeed");

    assert!(
        result.get_measures().contains_key("clo_warf"),
        "CLO WARF should be computed through the metric registry"
    );
}

#[test]
fn test_structured_credit_registry_exposes_cmbs_dscr() {
    let mut sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Cmbs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_CMBS_DSCR".into(),
            pool: create_simple_cmbs_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");
    sc.pool.assets[0].noi =
        Some(Money::new(625_000.0, Currency::USD).expect("valid money fixture"));

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    let result = sc
        .price_with_metrics(
            &market,
            test_date(),
            &[MetricId::CmbsDscr],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("CMBS metric request should succeed");

    // Interest-only debt service on the 5% fixed loan: 10mm * 0.05 = 500k.
    let dscr = result.get_measures()["cmbs_dscr"];
    assert!((dscr - 1.25).abs() < 1e-12, "{dscr}");
}

#[test]
fn test_structured_credit_registry_wal_matches_cashflow_wal() {
    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS_WAL".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");
    let valuation = sc
        .price_with_metrics(
            &market,
            test_date(),
            &[MetricId::WAL],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("WAL metric request should succeed");
    // Independent monthly principal ledger for the two bullets, including
    // the January 2025 rolled receipt. 1.5% ABS, 2% CDR, 45% recovery
    // after 12 months, NYSE following dates. Once the pool pays off in
    // January 2029, pending recoveries settle at their own release dates.
    // Act/365F years, allowing only floating-point summation noise.
    let expected = 2.128_670_299_919_182;
    let actual = valuation.get_measures()["wal"];

    assert!(
        (actual - expected).abs() < 1e-10,
        "Registry WAL {} should match the deterministic reporting benchmark {}",
        actual,
        expected
    );
}

#[test]
fn test_structured_credit_empty_metrics_request() {
    // Arrange
    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_CLO".into(),
            pool: AssetPool {
                deal_type: DealType::Clo,
                ..create_simple_pool()
            },
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    // Act: Request NO metrics
    let result = sc.price_with_metrics(
        &market,
        test_date(),
        &[],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok());
    let result = result.unwrap();
    assert!(result.get_measures().is_empty());
}

#[test]
fn test_structured_credit_metric_dependency_resolution() {
    // Arrange: CleanPrice depends on DirtyPrice and Accrued
    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    // Act: Request only CleanPrice (dependencies should auto-compute)
    let result = sc.price_with_metrics(
        &market,
        test_date(),
        &[MetricId::CleanPrice],
        finstack_quant_valuations_core::instruments::PricingOptions::default(),
    );

    // Assert
    assert!(result.is_ok());
    let result = result.unwrap();
    assert!(result.get_measures().contains_key("clean_price"));
}

// Performance and Edge Cases

#[test]
fn test_structured_credit_pool_balance_cleanup() {
    // Arrange: AssetPool with very small remaining balance
    let mut pool = AssetPool::new("SMALL_POOL", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "A1",
        Money::new(50.0, Currency::USD).expect("valid money fixture"), // Below cleanup threshold
        0.06,
        maturity_date(),
        finstack_quant_core::dates::DayCount::Thirty360,
    ));

    let tranches = create_simple_tranches();
    let sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "SMALL_ABS".into(),
            pool,
            tranches,
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    // Act
    let result = sc.get_settlements(&market, test_date(), test_date(), true);

    // Assert: Should handle small balances gracefully
    assert!(result.is_ok());
}

#[test]
fn test_sensitivity01_in_native_units() {
    // Same offline reference as the scenario test above, here exercising
    // default CDR and the standalone CPR and recovery quotes. Independent
    // scenario marks also cover the 20 bp and five percentage point moves.
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;

    let mut sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST_ABS_UNIT_RECON".into(),
            pool: create_simple_pool(),
            tranches: create_simple_tranches(),
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("valid structured-credit dates");
    sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.06).expect("valid model");
    sc.credit_model.recovery_spec = finstack_quant_cashflows::builder::RecoveryModelSpec::constant(
        0.40,
        sc.credit_model.recovery_spec.get_lag_months(),
    )
    .expect("valid recovery");

    let market = MarketContext::new()
        .insert(flat_discount_curve(0.04, test_date()))
        .expect("insert market curve");

    let result = sc
        .price_with_metrics(
            &market,
            test_date(),
            &[MetricId::Prepayment01, MetricId::Recovery01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("sensitivity metrics should compute");
    // USD per bp of CPR and USD per percentage point of recovery (live recovery tail, Rec 14).
    assert!((result.value.amount() - 7_648_128.474_682_803).abs() < 1e-8);
    assert!(
        (result.get_measures()[MetricId::Prepayment01.as_str()] - 69.589_807_620_262).abs() < 1e-8
    );
    assert!(
        (result.get_measures()[MetricId::Recovery01.as_str()] - 4_417.346_909_953_491).abs() < 1e-8
    );

    let mut higher_cpr = sc.clone();
    higher_cpr.credit_model.prepayment_spec =
        PrepaymentModelSpec::constant_cpr(0.062).expect("valid model");
    let pv = higher_cpr.value(&market, test_date()).expect("6.2% CPR");
    assert!((pv.amount() - 7_649_518.133_094_146).abs() < 1e-8);

    sc.credit_model.recovery_spec = finstack_quant_cashflows::builder::RecoveryModelSpec::constant(
        0.45,
        sc.credit_model.recovery_spec.get_lag_months(),
    )
    .expect("valid recovery");
    let pv = sc.value(&market, test_date()).expect("45% recovery");
    assert!((pv.amount() - 7_670_215.209_232_571).abs() < 1e-8);
}
