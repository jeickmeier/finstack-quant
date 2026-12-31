//! Published value tests for PSA and SDA credit models.
//!
//! These tests verify that prepayment (PSA) and default (SDA) model implementations
//! produce correct values according to industry standards.
//!
//! # PSA (Public Securities Association) Prepayment Model
//!
//! - 100% PSA: Linear ramp from 0% CPR at month 0 to 6% CPR at month 30, then flat
//! - SMM (Single Monthly Mortality) = 1 - (1 - CPR)^(1/12)
//!
//! # SDA (Standard Default Assumption) Model
//!
//! - 100 SDA (PSA/BMA standard): 0.02%/month linear ramp to 0.60% annual CDR
//!   at month 30, flat plateau months 30-60, linear decline to 0.03% annual
//!   CDR by month 120, constant thereafter
//! - MDR (Monthly Default Rate) follows similar conversion to SMM

use crate::helpers::{FACTOR_TOLERANCE, RATE_TOLERANCE};

// The monthly reference tables use 60-digit Decimal twelfth roots of
// the BMA annual survival rates documented above. FACTOR_TOLERANCE permits
// rounding in the power and subtraction on the unit interval.
#[test]
fn psa_smm_published_values() {
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;
    let model = PrepaymentModelSpec::psa(1.0).expect("valid model");
    assert!(model.smm(0).is_err());
    assert!((model.smm(15).unwrap() - 0.002535048613836719).abs() < FACTOR_TOLERANCE);
    assert!((model.smm(30).unwrap() - 0.005143012831822946).abs() < FACTOR_TOLERANCE);
    assert!((model.smm(60).unwrap() - 0.005143012831822946).abs() < FACTOR_TOLERANCE);
    let model = PrepaymentModelSpec::psa(1.5).expect("valid model");
    assert!((model.smm(30).unwrap() - 0.007828420342483178).abs() < FACTOR_TOLERANCE);
}

#[test]
fn sda_mdr_published_values() {
    use finstack_quant_cashflows::builder::DefaultModelSpec;
    let model = DefaultModelSpec::sda_age(1.0).expect("valid model");
    assert!(model.mdr(0, None).is_err());
    assert!((model.mdr(15, None).unwrap() - 0.0002503444102988054).abs() < FACTOR_TOLERANCE);
    assert!((model.mdr(30, None).unwrap() - 0.0005013802940021463).abs() < FACTOR_TOLERANCE);
    assert!((model.mdr(60, None).unwrap() - 0.0005013802940021463).abs() < FACTOR_TOLERANCE);
    assert!((model.mdr(90, None).unwrap() - 0.00026287974883722903).abs() < FACTOR_TOLERANCE);
    assert!((model.mdr(120, None).unwrap() - 2.5003438158998326e-05).abs() < FACTOR_TOLERANCE);
    assert!((model.mdr(200, None).unwrap() - 2.5003438158998326e-05).abs() < FACTOR_TOLERANCE);
}

#[test]
fn cpr_smm_conversion_roundtrip_precision() {
    use finstack_quant_cashflows::builder::{annual_to_monthly, monthly_to_annual};

    for (annual, monthly) in [
        (0.0, 0.0),
        (0.01, 0.0008371773591205595),
        (0.03, 0.002535048613836719),
        (0.06, 0.005143012831822946),
        (0.1, 0.008741610954696706),
        (0.15, 0.013451947011868888),
        (0.2, 0.018423470126248325),
        (0.5, 0.05612568731830651),
    ] {
        let smm = annual_to_monthly(annual).unwrap();
        assert!((smm - monthly).abs() < FACTOR_TOLERANCE);
        assert!((monthly_to_annual(monthly).unwrap() - annual).abs() < FACTOR_TOLERANCE);
        assert!((monthly_to_annual(smm).unwrap() - annual).abs() < FACTOR_TOLERANCE);
    }
}

#[test]
fn monthly_to_annual_rejects_invalid_smm() {
    use finstack_quant_cashflows::builder::monthly_to_annual;

    assert!(
        monthly_to_annual(-0.01).is_err(),
        "negative SMM should be rejected"
    );
    assert!(
        monthly_to_annual(1.01).is_err(),
        "SMM above 100% should be rejected"
    );
}

#[test]
fn psa_matches_industry_standard_ramp() {
    let model =
        finstack_quant_cashflows::builder::PrepaymentModelSpec::psa(1.0).expect("valid model");
    for (month, smm) in [
        (1, 0.00016681963994563066),
        (2, 0.00033394601074220005),
        (3, 0.0005013802940021463),
        (4, 0.0006691236782786633),
        (5, 0.0008371773591205595),
        (6, 0.001005542539127662),
        (7, 0.0011742204280067716),
        (8, 0.001343212242628178),
        (9, 0.0015125192070827396),
        (10, 0.0016821425527395345),
        (11, 0.0018520835183040915),
        (12, 0.0020223433498772077),
        (13, 0.0021929233010143582),
        (14, 0.0023638246327857054),
        (15, 0.002535048613836719),
        (16, 0.0027065965204494074),
        (17, 0.002878469636604174),
        (18, 0.003050669254042304),
        (19, 0.0032231966723290867),
        (20, 0.0033960531989175873),
        (21, 0.00356924014921307),
        (22, 0.003742758846638082),
        (23, 0.003916610622698211),
        (24, 0.00409079681704852),
        (25, 0.004265318777560666),
        (26, 0.004440177860390717),
        (27, 0.004615375430047675),
        (28, 0.004790912859462706),
        (29, 0.004966791530059098),
        (30, 0.005143012831822946),
    ] {
        assert!(
            (model.smm(month).unwrap() - smm).abs() < FACTOR_TOLERANCE,
            "month {month}"
        );
    }
}

#[test]
fn psa_multiplier_scales_correctly() {
    for (multiplier, smm) in [
        (0.5, 0.002535048613836719),
        (1.0, 0.005143012831822946),
        (2.0, 0.010596241035319002),
    ] {
        let model = finstack_quant_cashflows::builder::PrepaymentModelSpec::psa(multiplier)
            .expect("valid model");
        assert!((model.smm(30).unwrap() - smm).abs() < FACTOR_TOLERANCE);
    }
}

#[test]
fn psa_terminal_rate_is_flat() {
    let model =
        finstack_quant_cashflows::builder::PrepaymentModelSpec::psa(1.0).expect("valid model");
    for month in [31, 50, 100, 200, 360] {
        assert!((model.smm(month).unwrap() - 0.005143012831822946).abs() < FACTOR_TOLERANCE);
    }
}

#[test]
fn sda_matches_industry_standard_curve() {
    let model =
        finstack_quant_cashflows::builder::DefaultModelSpec::sda_age(1.0).expect("valid model");
    for (month, mdr) in [
        (1, 1.6668194639688966e-05),
        (2, 3.333944600662849e-05),
        (3, 5.0013755273140406e-05),
        (4, 6.669112361223091e-05),
        (5, 8.337155219759102e-05),
        (6, 0.00010005504220359721),
        (7, 0.00011674159480531186),
        (8, 0.0001334312111784838),
        (9, 0.0001501238924995489),
        (10, 0.00016681963994563066),
        (11, 0.0001835184546945405),
        (12, 0.00020022033792477869),
        (13, 0.00021692529081553447),
        (14, 0.00023363331454668695),
        (15, 0.0002503444102988054),
        (16, 0.00026705857925315),
        (17, 0.00028377582259167213),
        (18, 0.0003004961414970152),
        (19, 0.0003172195371525149),
        (20, 0.00033394601074220005),
        (21, 0.0003506755634507929),
        (22, 0.00036740819646370983),
        (23, 0.0003841439109670617),
        (24, 0.0004008827081476547),
        (25, 0.00041762458919299063),
        (26, 0.00043436955529126755),
        (27, 0.00045111760763138034),
        (28, 0.0004678687474029212),
        (29, 0.00048462297579618033),
        (30, 0.0005013802940021463),
        (61, 0.0004934201825177744),
        (62, 0.0004854607683135238),
        (63, 0.00047750205126169496),
        (64, 0.000469544031234624),
        (65, 0.00046158670810468263),
        (66, 0.0004536300817442781),
        (67, 0.00044567415202585324),
        (68, 0.00043771891882188633),
        (69, 0.0004297643820048913),
        (70, 0.00042181054144741734),
        (71, 0.00041385739702204946),
        (72, 0.00040590494860140794),
        (73, 0.00039795319605814855),
        (74, 0.00039000213926496254),
        (75, 0.00038205177809457657),
        (76, 0.00037410211241975283),
        (77, 0.0003661531421132887),
        (78, 0.00035820486704801725),
        (79, 0.0003502572870968067),
        (80, 0.0003423104021325608),
        (81, 0.00033436421202821847),
        (82, 0.0003264187166567542),
        (83, 0.0003184739158911777),
        (84, 0.0003105298096045339),
        (85, 0.0003025863976699033),
        (86, 0.00029464367996040144),
        (87, 0.00028670165634917926),
        (88, 0.00027876032670942294),
        (89, 0.000270819690914354),
        (90, 0.00026287974883722903),
        (91, 0.00025494050035133995),
        (92, 0.0002470019453300139),
        (93, 0.00023906408364661325),
        (94, 0.00023112691517453547),
        (95, 0.00022319043978721325),
        (96, 0.00021525465735811446),
        (97, 0.0002073195677607421),
        (98, 0.0001993851708686343),
        (99, 0.0001914514665553643),
        (100, 0.0001835184546945405),
        (101, 0.0001755861351598064),
        (102, 0.0001676545078248405),
        (103, 0.00015972357256335642),
        (104, 0.00015179332924910284),
        (105, 0.00014386377775586353),
        (106, 0.0001359349179574572),
        (107, 0.00012800674972773764),
        (108, 0.0001200792729405936),
        (109, 0.0001121524874699489),
        (110, 0.00010422639318976226),
        (111, 9.630098997402739e-05),
        (112, 8.837627769677298e-05),
        (113, 8.045225623206262e-05),
        (114, 7.252892545399486e-05),
        (115, 6.460628523670315e-05),
        (116, 5.668433545435582e-05),
        (117, 4.876307598115614e-05),
        (118, 4.0842506691342204e-05),
        (119, 3.2922627459186985e-05),
        (120, 2.5003438158998326e-05),
    ] {
        assert!(
            (model.mdr(month, None).unwrap() - mdr).abs() < FACTOR_TOLERANCE,
            "month {month}"
        );
    }
    for month in 31..=60 {
        assert!((model.mdr(month, None).unwrap() - 0.0005013802940021463).abs() < FACTOR_TOLERANCE);
    }
    for month in [121, 200, 360] {
        assert!(
            (model.mdr(month, None).unwrap() - 2.5003438158998326e-05).abs() < FACTOR_TOLERANCE
        );
    }
}

#[test]
fn sda_multiplier_scales_correctly() {
    use finstack_quant_cashflows::builder::DefaultModelSpec;
    let model = DefaultModelSpec::sda_age(1.0).expect("valid model");
    assert!((model.mdr(30, None).unwrap() - 0.0005013802940021463).abs() < FACTOR_TOLERANCE);
    assert!((model.mdr(150, None).unwrap() - 2.5003438158998326e-05).abs() < FACTOR_TOLERANCE);
    let model = DefaultModelSpec::sda_age(2.0).expect("valid model");
    assert!((model.mdr(30, None).unwrap() - 0.001005542539127662).abs() < FACTOR_TOLERANCE);
    assert!((model.mdr(150, None).unwrap() - 5.0013755273140406e-05).abs() < FACTOR_TOLERANCE);
}

// CMBS Lockout Boundary Tests

#[test]
fn lockout_boundary_months() {
    // The lockout boundary is inclusive: seasoning == lockout_months is still
    // locked out (SMM = 0); lockout_months + 1 prepays at the configured CPR.
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;

    let spec = PrepaymentModelSpec::lockout(60, 0.10).expect("valid model");

    let smm_at_lockout = spec.smm(60).unwrap();
    assert!(
        smm_at_lockout.abs() < RATE_TOLERANCE,
        "seasoning == lockout_months should be locked out (0 SMM), got {}",
        smm_at_lockout
    );

    let smm_after_lockout = spec.smm(61).unwrap();
    assert!(
        smm_after_lockout > 0.0,
        "seasoning == lockout_months + 1 should prepay, got {}",
        smm_after_lockout
    );
    assert!((smm_after_lockout - 0.008741610954696706).abs() < FACTOR_TOLERANCE);
}

// Over-Unity Multiplier Validation Tests

#[test]
fn psa_over_unity_multiplier_caps_cpr_at_unit() {
    // 6% terminal CPR * 20x multiplier caps at 100% CPR (1.0), giving 100% SMM.
    use finstack_quant_cashflows::builder::PrepaymentModelSpec;

    let spec = PrepaymentModelSpec::psa(20.0).expect("valid model");
    spec.validate().expect("high PSA multiplier is valid");
    let smm = spec.smm(30).expect("high PSA caps CPR at 1.0");
    assert!(
        (smm - 1.0).abs() < 1e-12,
        "expected capped SMM 1.0, got {smm}"
    );
}

#[test]
fn sda_over_unity_multiplier_gives_descriptive_error() {
    // 0.60% peak CDR * 200x multiplier = 120% CDR > 100%.
    use finstack_quant_cashflows::builder::DefaultModelSpec;

    let err = DefaultModelSpec::sda_age(200.0).expect_err("CDR above 1.0 should be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("CDR") && msg.contains("exceeds 1.0"),
        "error should describe the over-unity CDR, got: {msg}"
    );
}

#[test]
fn non_finite_speed_multiplier_rejected() {
    use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec};

    for mult in [f64::NAN, f64::INFINITY, -1.0] {
        assert!(
            PrepaymentModelSpec::psa(mult).is_err(),
            "PSA multiplier {mult} should be rejected"
        );
        assert!(
            DefaultModelSpec::sda_age(mult).is_err(),
            "SDA multiplier {mult} should be rejected"
        );
    }
}

#[test]
fn defaulted_notional_is_not_counted_as_positive_npv_cashflow() {
    use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use time::Month;

    let base = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let default_date = Date::from_calendar_date(2025, Month::June, 1).unwrap();
    let recovery_date = Date::from_calendar_date(2025, Month::December, 1).unwrap();

    let schedule = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        vec![
            // A noncash write-down: zero cash and an explicit balance decrease.
            CashFlowParams::new(
                default_date,
                None,
                Money::zero(Currency::USD),
                CFKind::DefaultedNotional,
                0.0,
                None,
            )
            .with_principal(
                Money::new(-500.0, Currency::USD).expect("valid money fixture"),
                default_date,
            )
            .build()
            .expect("valid cashflow"),
            CashFlowParams::new(
                recovery_date,
                None,
                Money::new(200.0, Currency::USD).expect("valid money fixture"),
                CFKind::Recovery,
                0.0,
                None,
            )
            .build()
            .expect("valid cashflow"),
        ],
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: base,
            balance: finstack_quant_core::money::Money::new(1_000.0, Currency::USD)
                .expect("valid notional fixture"),
            through_date: recovery_date,
        }),
        finstack_quant_cashflows::builder::CashFlowMeta::new(
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
        ),
    )
    .expect("valid schedule fixture");

    let curve = DiscountCurve::flat("USD-OIS", base, 0.0, DayCount::Act365F).unwrap();

    let pv = finstack_quant_core::cashflow::npv(
        &curve,
        base,
        &schedule
            .get_settlements(finstack_quant_core::dates::Date::MIN, true)
            .unwrap(),
        false,
    )
    .unwrap();
    assert!(
        (pv.amount() - 200.0).abs() < 1e-10,
        "plain npv should include realized recovery but exclude default write-down markers, got {}",
        pv.amount()
    );
}

// Property-Based Tests

mod property_tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Property: PSA SMM is always non-negative for any month and multiplier >= 0
        #[test]
        fn psa_smm_non_negative(month in 1u32..500, multiplier in 0.0f64..10.0) {
            use finstack_quant_cashflows::builder::PrepaymentModelSpec;

            let model = PrepaymentModelSpec::psa(multiplier).expect("valid model");
            let smm = model.smm(month).unwrap();

            prop_assert!(
                smm >= 0.0,
                "PSA SMM should be non-negative: multiplier={}, month={}, smm={}",
                multiplier, month, smm
            );
        }

        /// Property: PSA SMM is monotonically non-decreasing in month during ramp (1-30)
        #[test]
        fn psa_smm_monotonic_during_ramp(month1 in 1u32..=30, month2 in 1u32..=30) {
            use finstack_quant_cashflows::builder::PrepaymentModelSpec;

            let model = PrepaymentModelSpec::psa(1.0).expect("valid model");
            let smm1 = model.smm(month1).unwrap();
            let smm2 = model.smm(month2).unwrap();

            if month1 > month2 { prop_assert!(smm2 <= smm1 + RATE_TOLERANCE); } else {
                prop_assert!(
                    smm1 <= smm2 + RATE_TOLERANCE,
                    "PSA SMM should be non-decreasing during ramp: smm({})={} vs smm({})={}",
                    month1, smm1, month2, smm2
                );
            }
        }

        /// Property: PSA SMM is constant after ramp (month >= 30)
        #[test]
        fn psa_smm_constant_after_ramp(month in 30u32..500) {
            use finstack_quant_cashflows::builder::PrepaymentModelSpec;

            let model = PrepaymentModelSpec::psa(1.0).expect("valid model");
            let smm_30 = model.smm(30).unwrap();
            let smm_month = model.smm(month).unwrap();

            prop_assert!(
                (smm_30 - smm_month).abs() < RATE_TOLERANCE,
                "PSA SMM should be constant after month 30: smm(30)={} vs smm({})={}",
                smm_30, month, smm_month
            );
        }

        /// Property: Higher PSA multiplier -> higher SMM (monotonicity in multiplier)
        #[test]
        fn psa_smm_monotonic_in_multiplier(mult1 in 0.0f64..5.0, mult2 in 0.0f64..5.0, month in 1u32..100) {
            use finstack_quant_cashflows::builder::PrepaymentModelSpec;

            let model1 = PrepaymentModelSpec::psa(mult1).expect("valid model");
            let model2 = PrepaymentModelSpec::psa(mult2).expect("valid model");

            let smm1 = model1.smm(month).unwrap();
            let smm2 = model2.smm(month).unwrap();

            if mult1 > mult2 { prop_assert!(smm2 <= smm1 + RATE_TOLERANCE); } else {
                prop_assert!(
                    smm1 <= smm2 + RATE_TOLERANCE,
                    "Higher multiplier should give higher SMM: mult1={}, mult2={}, smm1={}, smm2={}",
                    mult1, mult2, smm1, smm2
                );
            }
        }

        /// Property: CPR -> SMM -> CPR roundtrip preserves value
        #[test]
        fn cpr_smm_roundtrip(cpr in 0.0f64..0.99) {
            use finstack_quant_cashflows::builder::{annual_to_monthly, monthly_to_annual};

            let smm = annual_to_monthly(cpr).unwrap();
            let cpr_back = monthly_to_annual(smm).expect("valid SMM");

            prop_assert!(
                (cpr - cpr_back).abs() < FACTOR_TOLERANCE,
                "CPR roundtrip failed: {} -> {} -> {}",
                cpr, smm, cpr_back
            );
        }

        /// Property: SMM < CPR for all positive rates (monthly < annual)
        #[test]
        fn smm_less_than_cpr(cpr in 0.001f64..0.99) {
            use finstack_quant_cashflows::builder::annual_to_monthly;

            let smm = annual_to_monthly(cpr).unwrap();

            prop_assert!(
                smm < cpr,
                "SMM should be less than CPR: smm={}, cpr={}",
                smm, cpr
            );
        }

        /// Property: SDA MDR is always non-negative
        #[test]
        fn sda_mdr_non_negative(month in 1u32..500, multiplier in 0.0f64..10.0) {
            use finstack_quant_cashflows::builder::DefaultModelSpec;

            let model = DefaultModelSpec::sda_age(multiplier).expect("valid model");
            let mdr = model.mdr(month, None).unwrap();

            prop_assert!(
                mdr >= 0.0,
                "SDA MDR should be non-negative: multiplier={}, month={}, mdr={}",
                multiplier, month, mdr
            );
        }

        /// Property: SDA MDR reaches terminal rate after month 120
        #[test]
        fn sda_mdr_terminal_after_120(month in 120u32..500) {
            use finstack_quant_cashflows::builder::DefaultModelSpec;

            let model = DefaultModelSpec::sda_age(1.0).expect("valid model");
            let mdr = model.mdr(month, None).unwrap();
            prop_assert!((mdr - 2.5003438158998326e-05).abs() < FACTOR_TOLERANCE);
        }

        /// Property: Zero PSA multiplier gives zero SMM
        #[test]
        fn psa_zero_multiplier_gives_zero(month in 1u32..500) {
            use finstack_quant_cashflows::builder::PrepaymentModelSpec;

            let model = PrepaymentModelSpec::psa(0.0).expect("valid model");
            let smm = model.smm(month).unwrap();

            prop_assert!(
                smm.abs() < RATE_TOLERANCE,
                "Zero PSA multiplier should give zero SMM: month={}, smm={}",
                month, smm
            );
        }
    }
}
