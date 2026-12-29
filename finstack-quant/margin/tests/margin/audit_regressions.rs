//! Economic boundary regressions from the margin pipeline audit.

use finstack_quant_core::{
    currency::Currency, market_data::term_structures::DiscountCurve, money::Money,
    types::CreditRating,
};
use finstack_quant_margin::calculators::VmCalculator;
use finstack_quant_margin::calculators::im::{
    HaircutImCalculator, ScheduleAssetClass, ScheduleImCalculator, ScheduleNettingPosition,
    SimmCalculator,
};
use finstack_quant_margin::types::{
    CollateralAssetClass, CsaSpec, EligibleCollateralSchedule, MarginCallType, NettingSetId,
    SimmSensitivities,
};
use finstack_quant_margin::{
    SimmVersion,
    metrics::MarginUtilization,
    regulatory::{
        frtb::{
            CorrelationScenario, DrcPosition, DrcSector, DrcSeniority, FrtbRiskClass,
            FrtbSensitivities,
        },
        sa_ccr::{
            SaCcrAssetClass, SaCcrEngine, SaCcrNettingSetConfig, SaCcrSupervisoryCategory,
            SaCcrTrade,
        },
    },
    xva::{cva::compute_fva, types::ExposureProfile},
};

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("finite fixture")
}

#[test]
fn vm_cashflows_follow_desk_direction_on_both_sides() {
    let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
    let calc = VmCalculator::new(csa);
    let date = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 10)
        .expect("date");
    for (exposure, expected) in [
        (1_000_000.0, MarginCallType::VariationMarginCollect),
        (-1_000_000.0, MarginCallType::VariationMarginPost),
    ] {
        let calls = calc
            .generate_margin_calls(&[(date, usd(exposure))], usd(0.0))
            .expect("calls");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].call_type, expected);
        assert_eq!(calls[0].amount, usd(1_000_000.0));
        assert_eq!(calls[0].call_date, date);
        assert_eq!(
            calls[0].settlement_date,
            time::macros::date!(2025 - 01 - 13)
        );
    }
}

#[test]
fn negative_exposure_excess_is_returned_with_rounding_down() {
    let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
    csa.vm_params.mta = usd(0.0);
    csa.vm_params.rounding = usd(10_000.0);
    let date = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 10)
        .expect("date");
    let result = VmCalculator::new(csa)
        .calculate(usd(-1_000_000.0), usd(-1_155_000.0), date)
        .expect("call");
    assert_eq!(result.collect_amount, usd(150_000.0));
    assert_eq!(result.post_amount, usd(0.0));
}

#[test]
fn csa_rejects_cross_currency_independent_amount_at_calculation() {
    let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry");
    csa.vm_params.independent_amount = Money::new(1_000_000.0, Currency::EUR).expect("money");
    assert!(csa.validate().is_err());
    let date = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 10)
        .expect("date");
    assert!(
        VmCalculator::new(csa)
            .calculate(usd(0.0), usd(0.0), date)
            .is_err()
    );
}

#[test]
fn utilization_zero_requirement_survives_json_roundtrip() {
    let original = MarginUtilization::new(usd(10.0), usd(0.0)).expect("utilization");
    let json = serde_json::to_string(&original).expect("serialize");
    let restored: MarginUtilization = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(restored, original);
    assert!(restored.is_adequate());
}

#[test]
fn haircut_enforces_maturity_rating_and_contractual_fx_addon() {
    let date = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 10)
        .expect("date");
    let calc = HaircutImCalculator::from_schedule(
        EligibleCollateralSchedule::us_treasuries().expect("registry"),
    );
    assert!(
        calc.calculate_for_collateral(
            usd(1e6),
            &CollateralAssetClass::GovernmentBonds,
            false,
            date
        )
        .is_err()
    );
    let calc = calc
        .with_collateral_terms(10.0, Some(CreditRating::AAA))
        .expect("terms");
    let plain = calc
        .calculate_for_collateral(
            usd(1e6),
            &CollateralAssetClass::GovernmentBonds,
            false,
            date,
        )
        .expect("eligible");
    let fx = calc
        .calculate_for_collateral(usd(1e6), &CollateralAssetClass::GovernmentBonds, true, date)
        .expect("eligible");
    assert_eq!(plain.amount, usd(15_000.0));
    assert_eq!(
        fx.amount, plain.amount,
        "the Treasury schedule elects zero FX add-on"
    );
    assert!(
        calc.calculate_for_collateral(
            usd(-1e6),
            &CollateralAssetClass::GovernmentBonds,
            false,
            date
        )
        .is_err()
    );
    assert!(
        calc.calculate_for_collateral(usd(1e6), &CollateralAssetClass::Equity, false, date)
            .is_err()
    );
}

#[test]
fn heterogeneous_schedule_uses_trade_rates_before_one_ngr() {
    let date = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 10)
        .expect("date");
    let trades = [
        ScheduleNettingPosition::new(usd(100.0), usd(1e6), ScheduleAssetClass::InterestRate, 1.0),
        ScheduleNettingPosition::new(usd(-100.0), usd(1e6), ScheduleAssetClass::Equity, 1.0),
    ];
    let result = ScheduleImCalculator::from_registry_id("bcbs_iosco")
        .expect("registry")
        .calculate_netting_set_with_ngr(&trades, date)
        .expect("IM")
        .expect("nonempty");
    assert_eq!(result.amount, usd(64_000.0)); // BCBS-IOSCO, 1% IR and 15% equity, NGR zero.
}

#[test]
fn simm_preserves_ir_direction_and_does_not_erase_unrelated_equities() {
    let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry");
    let mut same = SimmSensitivities::new(Currency::USD);
    same.add_ir_delta(Currency::USD, "5Y", 1000.0);
    same.add_ir_delta(Currency::EUR, "5Y", 1000.0);
    let mut opposite = same.clone();
    opposite.add_ir_delta(Currency::EUR, "5Y", -2000.0);
    let date = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 10)
        .expect("date");
    let positive = calc
        .calculate_from_sensitivities(&same, Currency::USD, date)
        .expect("IM")
        .amount
        .amount();
    let hedged = calc
        .calculate_from_sensitivities(&opposite, Currency::USD, date)
        .expect("IM")
        .amount
        .amount();
    // ISDA v2.6 D.1 and D.2. Both weights are 60 bp, intercurrency correlation 32%.
    assert!(
        (positive - 97488.46085563152).abs() < 1e-7,
        "positive: {}",
        positive
    );
    assert!(
        (hedged - 69971.4227381436).abs() < 1e-7,
        "hedged: {}",
        hedged
    );
    assert!(hedged < positive);
    assert!(
        calc.calculate_from_sensitivities(&same, Currency::EUR, date)
            .is_err()
    );
    let mut equity = SimmSensitivities::new(Currency::USD);
    equity.add_equity_delta("AAPL", 100_000.0);
    equity.add_equity_delta("MSFT", -100_000.0);
    let result = calc
        .calculate_from_sensitivities(&equity, Currency::USD, date)
        .expect("indicative IM");
    // G.1 residual equities at 50%, no cross-name offset.
    assert!(
        (result.amount.amount() - 7071067.811865475).abs() < 1e-7,
        "result.amount.amount(): {}",
        result.amount.amount()
    );

    assert!(result.approximation);
}

#[test]
fn opening_exposure_is_not_halved_in_funding_integral() {
    let date = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 10)
        .expect("date");
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date)
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let mut profile = ExposureProfile {
        as_of: date,
        currency: finstack_quant_core::currency::Currency::USD,
        basis: finstack_quant_margin::xva::types::ExposureBasis::External {
            source_id: "opening-exposure-pin".into(),
            policy_id: "unsecured".into(),
        },
        dates: vec![date, time::macros::date!(2026 - 01 - 10)],
        times: vec![0.0, 1.0],
        mtm_values: vec![1e6; 2],
        epe: vec![1e6; 2],
        ene: vec![0.0; 2],
        diagnostics: finstack_quant_margin::xva::types::ExposureDiagnostics {
            total_time_points: 2,
            ..Default::default()
        },
    };
    let fva = compute_fva(&profile, &curve, 100.0, 0.0).expect("FVA");
    assert!((fva - 10_000.0).abs() < 1e-8);
    profile.dates.remove(0);
    profile.times.remove(0);
    profile.mtm_values.remove(0);
    profile.epe.remove(0);
    profile.ene.remove(0);
    profile.diagnostics.total_time_points = 1;
    assert!(compute_fva(&profile, &curve, 100.0, 0.0).is_err());
}

#[test]
fn drc_respects_subordination_maturity_and_direction_of_offsets() {
    let long = DrcPosition {
        maturity_years: 1.0,
        issuer: "ACME".into(),
        jtd_amount: 1e6,
        rating_bucket: 4,
        sector: DrcSector::Corporate,
        seniority: DrcSeniority::Subordinated,
        pnl_adjustment: 0.0,
    };
    assert_eq!(
        drc_charge(std::slice::from_ref(&long)).expect("DRC"),
        60_000.0
    );
    let mut short = long.clone();
    short.jtd_amount = -1e6;
    short.seniority = DrcSeniority::SeniorUnsecured;
    assert!(
        (drc_charge(&[long.clone(), short]).expect("DRC") - 34285.71428571429).abs() < 1e-8,
        "a senior short cannot fully offset a junior long"
    );
    let mut short_dated = long;
    short_dated.maturity_years = 0.1;
    assert_eq!(drc_charge(&[short_dated]).expect("DRC"), 15_000.0);
}

#[test]
fn frtb_equity_small_cap_vega_and_curvature_match_basel() {
    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.add_equity_vega("SMALL", 9, "1Y", 1e6)
        .expect("valid equity vega");
    assert_eq!(
        vega_charge(FrtbRiskClass::Equity, &sens, CorrelationScenario::Medium),
        1e6
    );
    sens.add_equity_curvature("A", 1, 100.0, 0.0)
        .expect("valid equity curvature");
    sens.add_equity_curvature("B", 1, 100.0, 0.0)
        .expect("valid equity curvature");
    // MAR21.5, squared 15% name correlation and the high scenario.
    for (scenario, expected) in [
        (CorrelationScenario::Medium, 143.0034964607509),
        (CorrelationScenario::High, 143.39630399699988),
    ] {
        let actual = curvature_charge(FrtbRiskClass::Equity, &sens, scenario);
        assert!((actual - expected).abs() < 1e-9);
    }
}

#[test]
fn saccr_categories_mpor_and_unmargined_cap_match_prescribed_stages() {
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("date");
    let end = finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::January, 1)
        .expect("date");
    let config = SaCcrNettingSetConfig::unmargined(NettingSetId::bilateral("A", "CSA"), 0.0, as_of);
    let mut trade = SaCcrTrade {
        trade_id: "POWER".into(),
        asset_class: SaCcrAssetClass::Commodity,
        supervisory_category: Some(SaCcrSupervisoryCategory::CommodityElectricity),
        option_maturity_date: None,
        notional: 1e6,
        start_date: as_of,
        end_date: end,
        underlier: "POWER_NORTH".into(),
        hedging_set: "ENERGY".into(),
        direction: 1.0,
        supervisory_delta: 1.0,
        mtm: 0.0,
        is_option: false,
        option_type: None,
    };
    let engine = SaCcrEngine::default();
    let power = engine
        .calculate_ead(std::slice::from_ref(&trade), &config)
        .expect("power");
    assert!((power.add_on_aggregate - 400_000.0).abs() < 1e-8);
    trade.asset_class = SaCcrAssetClass::Credit;
    trade.supervisory_category = Some(SaCcrSupervisoryCategory::CreditBbb);
    let credit = engine
        .calculate_ead(std::slice::from_ref(&trade), &config)
        .expect("credit");
    let expected = 5267.222153922887; // CRE52.54, BBB credit 54 bp at one year
    assert!((credit.add_on_aggregate - expected).abs() < 1e-8);
    let mut margined =
        SaCcrNettingSetConfig::margined(config.netting_set_id, 0.0, 1e6, 0.0, 0.0, 10, as_of);
    assert_eq!(
        engine.calculate_ead(&[], &margined).expect("empty").ead,
        0.0
    );
    margined.mpor_days = 1;
    assert!(engine.calculate_ead(&[trade], &margined).is_err());
}

#[test]
fn frtb_basis_and_equity_repo_keep_distinct_risk_factors() {
    let mut sens = FrtbSensitivities::new(Currency::USD);
    sens.add_csr_nonsec_delta("BANK", 3, "5Y", "bond", 100.0)
        .expect("valid CSR delta");
    sens.add_csr_nonsec_delta("BANK", 3, "5Y", "cds", -100.0)
        .expect("valid CSR delta");
    let charge = delta_charge(FrtbRiskClass::CsrNonSec, &sens, CorrelationScenario::Medium);
    assert!((charge - 22.360679774997898).abs() < 1e-8); // MAR21.54, 99.9% bond/CDS basis
    sens.add_equity_repo_delta("BANK", 1, 100.0)
        .expect("valid equity repo delta");
    let repo = delta_charge(FrtbRiskClass::Equity, &sens, CorrelationScenario::Medium);
    assert!((repo - 55.0).abs() < 1e-8);
}

#[test]
fn schedule_rejects_invalid_maturity_at_every_entry_point() {
    let calc = ScheduleImCalculator::from_registry_id("bcbs_iosco").expect("registry");
    let date = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 1)
        .expect("date");
    for maturity in [-1.0, f64::NAN, f64::INFINITY] {
        assert!(calc.clone().with_maturity(maturity).is_err());
        assert!(
            calc.rate(ScheduleAssetClass::InterestRate, maturity)
                .is_err()
        );
        assert!(
            calc.calculate_for_notional(usd(1e6), ScheduleAssetClass::InterestRate, maturity, date)
                .is_err()
        );
    }
}

fn frtb_result(
    class: FrtbRiskClass,
    sens: &FrtbSensitivities,
    scenario: CorrelationScenario,
) -> finstack_quant_margin::regulatory::frtb::FrtbSbaResult {
    finstack_quant_margin::regulatory::frtb::FrtbSbaEngine::new(vec![scenario], vec![class])
        .expect("selection")
        .calculate(sens)
        .expect("validated sensitivity fixture")
}
fn delta_charge(
    class: FrtbRiskClass,
    sens: &FrtbSensitivities,
    scenario: CorrelationScenario,
) -> f64 {
    frtb_result(class, sens, scenario).delta_by_risk_class[&class]
}
fn vega_charge(
    class: FrtbRiskClass,
    sens: &FrtbSensitivities,
    scenario: CorrelationScenario,
) -> f64 {
    frtb_result(class, sens, scenario).vega_by_risk_class[&class]
}
fn curvature_charge(
    class: FrtbRiskClass,
    sens: &FrtbSensitivities,
    scenario: CorrelationScenario,
) -> f64 {
    frtb_result(class, sens, scenario).curvature_by_risk_class[&class]
}
fn drc_charge(positions: &[DrcPosition]) -> finstack_quant_core::Result<f64> {
    let mut sens = FrtbSensitivities::new(Currency::USD);
    for position in positions {
        sens.add_drc_position(position.clone())?;
    }
    Ok(
        finstack_quant_margin::regulatory::frtb::FrtbSbaEngine::default()
            .calculate(&sens)?
            .drc,
    )
}

#[test]
fn vm_margin_calls_land_on_csa_business_days() {
    use time::macros::date;
    // USD regulatory CSA: `usny` calendar, one-business-day settlement lag.
    let calc = VmCalculator::new(CsaSpec::usd_regulatory("USD-OIS").expect("registry"));
    let calls = calc
        .generate_margin_calls(
            &[
                // Juneteenth, a `usny` holiday: the call is made on Thursday.
                (date!(2024 - 06 - 19), usd(1_000_000.0)),
                // Saturday: the call is made on Monday.
                (date!(2024 - 06 - 22), usd(3_000_000.0)),
            ],
            usd(0.0),
        )
        .expect("calls");
    assert_eq!(calls[0].amount, usd(1_000_000.0));
    assert_eq!(calls[1].amount, usd(2_000_000.0));
    let dates: Vec<_> = calls
        .iter()
        .map(|call| (call.call_date, call.settlement_date))
        .collect();
    assert_eq!(
        dates,
        [
            (date!(2024 - 06 - 20), date!(2024 - 06 - 21)),
            (date!(2024 - 06 - 24), date!(2024 - 06 - 25)),
        ]
    );

    let result = calc
        .calculate(usd(1_000_000.0), usd(0.0), date!(2024 - 06 - 19))
        .expect("vm");
    assert_eq!(result.date, date!(2024 - 06 - 20));
    assert_eq!(result.settlement_date, date!(2024 - 06 - 21));
}

#[test]
fn vm_net_margin_without_transfer_is_positive_zero() {
    let calc = VmCalculator::new(CsaSpec::usd_regulatory("USD-OIS").expect("registry"));
    let date = finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 10)
        .expect("date");
    // Under the 500,000 regulatory MTA: no post, no collect.
    let result = calc.calculate(usd(100_000.0), usd(0.0), date).expect("vm");
    assert!(!result.requires_call());
    let wire = serde_json::to_value(result.net_margin()).expect("serializes");
    assert_eq!(wire["amount"], "0", "{wire}");
}

/// SA-CCR and schedule IM name the same five derivative asset classes with
/// the same wire labels, so one book's classification feeds both. The
/// project's label for foreign exchange is `fx` (SIMM risk class, FRTB risk
/// class, schedule IM).
#[test]
fn sa_ccr_and_schedule_im_share_asset_class_labels() {
    use std::str::FromStr;
    for (sa_ccr, schedule) in [
        (
            SaCcrAssetClass::InterestRate,
            ScheduleAssetClass::InterestRate,
        ),
        (SaCcrAssetClass::Fx, ScheduleAssetClass::Fx),
        (SaCcrAssetClass::Credit, ScheduleAssetClass::Credit),
        (SaCcrAssetClass::Equity, ScheduleAssetClass::Equity),
        (SaCcrAssetClass::Commodity, ScheduleAssetClass::Commodity),
    ] {
        let label = serde_json::to_value(sa_ccr).expect("serialize");
        let label = label.as_str().expect("string label");
        assert_eq!(label, schedule.as_str(), "{sa_ccr:?}");
        assert_eq!(ScheduleAssetClass::from_str(label), Ok(schedule));
        assert_eq!(
            serde_json::from_value::<SaCcrAssetClass>(serde_json::json!(label)).expect("parse"),
            sa_ccr
        );
    }
    assert!(
        serde_json::from_value::<SaCcrAssetClass>(serde_json::json!("foreign_exchange")).is_err()
    );
}
