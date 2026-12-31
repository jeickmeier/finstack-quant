//! Tests for structured credit constructors and behavioral overrides.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealFees, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use time::Month;

fn test_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

fn maturity_date() -> Date {
    Date::from_calendar_date(2030, Month::December, 31).unwrap()
}

fn create_pool_with_balance(balance: f64) -> AssetPool {
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    if balance > 0.0 {
        pool.assets.push(PoolAsset::fixed_rate_bond(
            "A1",
            Money::new(balance, Currency::USD).expect("valid money fixture"),
            0.06,
            Date::from_calendar_date(2029, Month::January, 1).unwrap(),
            finstack_quant_core::dates::DayCount::Thirty360,
        ));
    }
    pool
}

fn create_single_tranche() -> TrancheStructure {
    let tranche = Tranche::new(
        "SENIOR",
        0.0,
        100.0,
        finstack_quant_valuations_core::results::structured_credit::TrancheSeniority::Senior,
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(5, 2),
        },
        Date::from_calendar_date(2030, Month::January, 1).unwrap(),
    )
    .unwrap();
    TrancheStructure::new(vec![tranche]).unwrap()
}

/// The listing is the constructor's: each family builds from its own example, whose
/// identifiers and pool name that family.
#[test]
fn standard_deal_families_are_what_new_standard_accepts() {
    let families =
        finstack_quant_valuations_structured_credit::structured_credit::standard_deal_families()
            .expect("families");
    assert_eq!(
        families
            .iter()
            .map(|family| (family.deal_type, family.profile_id.as_str()))
            .collect::<Vec<_>>(),
        vec![
            (DealType::Abs, "abs_auto_standard"),
            (DealType::Clo, "clo_standard"),
            (DealType::Cmbs, "cmbs_standard"),
            (DealType::Rmbs, "rmbs_standard"),
        ]
    );
    for family in families {
        let name = family.deal_type.to_string().to_uppercase();
        assert_eq!(family.example.id.as_str(), format!("{name}-EXAMPLE"));
        assert_eq!(family.example.pool.deal_type, family.deal_type);
        assert_eq!(
            family.example.tranches.tranches[0].id.as_str(),
            format!("{name}NOTES-A")
        );
        let deal = StructuredCredit::new_standard(family.deal_type, family.example).expect("deal");
        assert_eq!(deal.deal_type, family.deal_type);
    }
}

/// A pool of another family is an error; auto and card pools are ABS.
#[test]
fn new_standard_rejects_a_pool_that_contradicts_the_family() {
    let params = |deal_type: DealType| {
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "DEAL".into(),
            pool: AssetPool {
                deal_type,
                ..create_pool_with_balance(100_000_000.0)
            },
            tranches: create_single_tranche(),
            closing_date: test_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        }
    };
    for (family, pool) in [
        (DealType::Clo, DealType::Abs),
        (DealType::Abs, DealType::Clo),
        (DealType::Abs, DealType::Rmbs),
        (DealType::Cmbs, DealType::Rmbs),
        (DealType::Rmbs, DealType::Auto),
    ] {
        let error = StructuredCredit::new_standard(family, params(pool))
            .expect_err("contradiction")
            .to_string();
        assert!(error.contains("contradicts"), "{error}");
    }
    for pool in [DealType::Abs, DealType::Auto, DealType::Card] {
        StructuredCredit::new_standard(DealType::Abs, params(pool)).expect("an ABS pool");
    }
}

#[test]
fn per_type_constructors_set_expected_assumptions() {
    let pool = create_pool_with_balance(1_000_000.0);
    let tranches = create_single_tranche();
    let closing = Date::from_calendar_date(2024, Month::January, 1).unwrap();
    let legal = maturity_date();

    // Expected annual CDRs are the `constructor.default_cdr` values of the
    // embedded registry's deal profiles
    // (`data/assumptions/structured_credit_assumptions.v1.json`).
    let (p, t) = (|| pool.clone(), || tranches.clone());
    // Equivalent monthly decimal rates for annual 2%, 2%, 0.5% and 0.6%
    // CDR. Computed offline from monthly survival, with 1e-12 for float noise.
    let cases = [
        (
            StructuredCredit::new_standard(finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs, finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams { id: "ABS".into(), pool: p(), tranches: t(), closing_date: closing, maturity: legal, discount_curve_id: "USD-OIS".into(), calendar_id: None }),
            DealType::Abs,
            Tenor::monthly(),
            Compounding::SEMI_ANNUAL,
            0.001_682_142_552_740,
        ),
        (
            StructuredCredit::new_standard(finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo, finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams { id: "CLO".into(), pool: AssetPool { deal_type: DealType::Clo, ..p() }, tranches: t(), closing_date: closing, maturity: legal, discount_curve_id: "USD-OIS".into(), calendar_id: None }),
            DealType::Clo,
            Tenor::quarterly(),
            Compounding::QUARTERLY,
            0.001_682_142_552_740,
        ),
        (
            StructuredCredit::new_standard(finstack_quant_valuations_structured_credit::structured_credit::DealType::Cmbs, finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams { id: "CMBS".into(), pool: AssetPool { deal_type: DealType::Cmbs, ..p() }, tranches: t(), closing_date: closing, maturity: legal, discount_curve_id: "USD-OIS".into(), calendar_id: None }),
            DealType::Cmbs,
            Tenor::monthly(),
            Compounding::SEMI_ANNUAL,
            0.000_417_624_589_193,
        ),
        (
            StructuredCredit::new_standard(finstack_quant_valuations_structured_credit::structured_credit::DealType::Rmbs, finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams { id: "RMBS".into(), pool: AssetPool { deal_type: DealType::Rmbs, ..p() }, tranches: t(), closing_date: closing, maturity: legal, discount_curve_id: "USD-OIS".into(), calendar_id: None }),
            DealType::Rmbs,
            Tenor::monthly(),
            Compounding::SEMI_ANNUAL,
            0.000_501_380_294_002,
        ),
    ];

    for (sc, deal_type, expected_frequency, expected_compounding, expected_mdr) in cases {
        let sc = sc.expect("valid structured-credit dates");

        assert_eq!(sc.deal_type, deal_type);
        assert_eq!(sc.frequency, expected_frequency);
        assert_eq!(sc.quote_compounding, expected_compounding);
        assert!((sc.credit_model.default_spec.mdr(1, None).unwrap() - expected_mdr).abs() < 1e-12);
    }
}

/// One CLO profile in the registry: the BSL fee convention (small senior
/// fee, larger subordinated fee), a senior-secured-loan recovery, and the
/// explicit starter credit-model specs `new_standard(DealType::Clo, ...)` applies.
#[test]
fn clo_registry_profile_is_the_single_source_of_clo_defaults() {
    let fees = DealFees::clo_standard(Currency::USD).expect("CLO starter fees");
    assert!(
        fees.senior_mgmt_fee_bp < fees.subordinated_mgmt_fee_bp,
        "senior {} bp must be below subordinated {} bp",
        fees.senior_mgmt_fee_bp,
        fees.subordinated_mgmt_fee_bp
    );
    let clo = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Clo,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "CLO".into(),
            pool: AssetPool {
                deal_type: DealType::Clo,
                ..create_pool_with_balance(100_000_000.0)
            },
            tranches: create_single_tranche(),
            closing_date: test_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");
    assert!(
        clo.credit_model.recovery_spec.get_rate(1).unwrap() >= 0.55,
        "senior secured loans recover at least 55%: {}",
        clo.credit_model.recovery_spec.get_rate(1).unwrap()
    );
    assert_eq!(
        clo.credit_model.prepayment_spec,
        finstack_quant_cashflows::builder::PrepaymentModelSpec::constant_cpr(0.20)
            .expect("valid CPR")
    );
    assert_eq!(
        clo.credit_model.default_spec,
        finstack_quant_cashflows::builder::DefaultModelSpec::constant_cdr(0.02).expect("valid CDR")
    );
    assert_eq!(
        clo.credit_model.recovery_spec,
        finstack_quant_cashflows::builder::RecoveryModelSpec::constant(0.60, 12)
            .expect("valid recovery")
    );
}

#[test]
fn test_example_has_expected_defaults() {
    let sc = StructuredCredit::example().expect("example");
    let waterfall = sc
        .create_waterfall()
        .expect("valid create_waterfall fixture");

    assert_eq!(sc.tranches.tranches.len(), 1);
    assert_eq!(waterfall.tiers.len(), 3);
    assert_eq!(sc.calendar_id.as_deref(), Some("nyse"));
}

#[test]
fn test_prepayment_spec_shapes_drive_monthly_rates() {
    let pool = create_pool_with_balance(1_000_000.0);
    let tranches = create_single_tranche();
    let mut sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST-ABS".into(),
            pool,
            tranches,
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");

    sc.credit_model.prepayment_spec = PrepaymentModelSpec::abs(0.02).expect("valid model");
    let abs_rate = sc.credit_model.prepayment_spec.smm(1).unwrap();
    assert!((abs_rate - 0.02).abs() < 1e-12);

    sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.12).expect("valid model");
    let cpr_rate = sc.credit_model.prepayment_spec.smm(1).unwrap();
    assert!((cpr_rate - 0.010_596_241_035_319).abs() < 1e-12);

    sc.credit_model.prepayment_spec = PrepaymentModelSpec::psa(2.0).expect("valid model");
    // 200% PSA in month three implies annual CPR of 1.2%.
    let psa_rate = sc.credit_model.prepayment_spec.smm(3).unwrap();
    assert!((psa_rate - 0.001_005_542_539_128).abs() < 1e-12);
}

#[test]
fn test_default_spec_shapes_drive_monthly_rates() {
    let pool = create_pool_with_balance(1_000_000.0);
    let tranches = create_single_tranche();
    let mut sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "TEST-ABS".into(),
            pool,
            tranches,
            closing_date: Date::from_calendar_date(2024, Month::January, 1).unwrap(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates");

    sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.12).expect("valid model");
    let cdr_rate = sc.credit_model.default_spec.mdr(1, None).unwrap();
    assert!((cdr_rate - 0.010_596_241_035_319).abs() < 1e-12);

    sc.credit_model.default_spec = DefaultModelSpec::sda_age(1.5).expect("valid model");

    // At 150% SDA the plateau and mid-decline CDRs are 0.9% and
    // 0.4725%. Compare their monthly equivalents calculated offline.
    let plateau = sc.credit_model.default_spec.mdr(31, None).unwrap();
    let decline = sc.credit_model.default_spec.mdr(90, None).unwrap();
    assert!((plateau - 0.000_753_111_656_632).abs() < 1e-12);
    assert!((decline - 0.000_394_605_297_878).abs() < 1e-12);
}

#[test]
fn standard_constructor_applies_calendar_and_rejects_unsupported_profiles() {
    use finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams;
    let params = StandardDealParams {
        id: "STANDARD".into(),
        pool: create_pool_with_balance(1_000_000.0),
        tranches: create_single_tranche(),
        closing_date: test_date(),
        maturity: maturity_date(),
        discount_curve_id: "USD-OIS".into(),
        calendar_id: Some("nyse".into()),
    };
    let deal = StructuredCredit::new_standard(DealType::Abs, params.clone()).unwrap();
    assert_eq!(deal.calendar_id.as_deref(), Some("nyse"));
    let mut no_calendar = params.clone();
    no_calendar.calendar_id = None;
    assert!(
        StructuredCredit::new_standard(DealType::Abs, no_calendar)
            .unwrap()
            .calendar_id
            .is_none()
    );
    for unsupported in [DealType::Cbo, DealType::Auto, DealType::Card] {
        assert!(StructuredCredit::new_standard(unsupported, params.clone()).is_err());
    }
    let mut invalid = params;
    invalid.maturity = invalid.closing_date;
    assert!(StructuredCredit::new_standard(DealType::Abs, invalid).is_err());
}

#[test]
fn standard_constructor_rejects_invalid_nested_collateral_before_pricing() {
    use finstack_quant_valuations_structured_credit::structured_credit::{
        AssetType, BalloonSpec, StandardDealParams,
    };

    let mut pool = create_pool_with_balance(1_000_000.0);
    pool.assets[0].asset_type = AssetType::CommercialMortgage { ltv: None };
    pool.assets[0].balloon = Some(BalloonSpec {
        extension_prob: 1.5,
        extension_months: 24,
        extension_rate: None,
        loss_prob: 0.0,
        severity_pct: 0.0,
        workout_months: 0,
    });
    let error = StructuredCredit::new_standard(
        DealType::Cmbs,
        StandardDealParams {
            id: "INVALID-COLLATERAL".into(),
            pool: AssetPool {
                deal_type: DealType::Cmbs,
                ..pool
            },
            tranches: create_single_tranche(),
            closing_date: test_date(),
            maturity: maturity_date(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect_err("constructor validates caller-supplied collateral terms");
    assert!(error.to_string().contains("extension_prob"), "{error}");
}
