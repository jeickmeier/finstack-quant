//! Independent historical SIMM v2.6 and Basel MAR21.93 regression vectors.
//! ISDA source: September 2023 methodology, paragraphs 33, 39, 69, 74, 79.

use finstack_quant_core::{FxHashMap, currency::Currency};
use finstack_quant_margin::SimmVersion;
use finstack_quant_margin::calculators::im::SimmCalculator;
use finstack_quant_margin::regulatory::frtb::{
    CorrelationScenario, FrtbRiskClass, FrtbSensitivities,
};
use finstack_quant_margin::types::SimmCreditSector;

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-10 * expected.abs().max(1.0),
        "{actual} != {expected}"
    );
}

#[test]
fn official_ir_weights_and_currency_concentration() {
    let calculator = SimmCalculator::new(SimmVersion::V2_6).expect("embedded registry");
    // USD regular, JPY low-volatility and BRL high-volatility; section D.1.
    for (currency, expected) in [
        (Currency::USD, 6000.0),
        (Currency::JPY, 2300.0),
        (Currency::BRL, 9700.0),
    ] {
        close(
            ir_delta(
                &calculator,
                &FxHashMap::from_iter([((currency, "5Y".to_owned()), 100.0)]),
            ),
            expected,
        );
    }
    // USD threshold 330 USD million per bp; raw DV01 is four times threshold.
    close(
        ir_delta(
            &calculator,
            &FxHashMap::from_iter([((Currency::USD, "5Y".to_owned()), 1_320_000_000.0)]),
        ),
        158_400_000_000.0,
    );
}

#[test]
fn credit_concentration_uses_raw_name_sensitivity() {
    let calculator = SimmCalculator::new(SimmVersion::V2_6).expect("embedded registry");
    // Financial bucket: RW 90bp, raw CS01 threshold USD170k/bp.
    close(
        credit_delta(
            &calculator,
            &FxHashMap::from_iter([(
                (
                    SimmCreditSector::Financial,
                    "BANK".to_owned(),
                    "5Y".to_owned(),
                ),
                100_000.0,
            )]),
        ),
        9_000_000.0,
    );
}

#[test]
fn fx_concentration_and_weights_use_percent_sensitivity_units() {
    let calculator = SimmCalculator::new(SimmVersion::V2_6).expect("embedded registry");
    // EUR/USD: 7.4 percentage-point RW; EUR category-one CT=USD3.3bn/%.
    close(
        fx_delta(
            &calculator,
            &FxHashMap::from_iter([(Currency::EUR, 10_000_000.0)]),
        ),
        74_000_000.0,
    );
    close(
        fx_delta(
            &calculator,
            &FxHashMap::from_iter([(Currency::BRL, 10_000_000.0)]),
        ),
        147_000_000.0,
    );
    // The calculation currency itself has no FX exposure.
    close(
        fx_delta(
            &calculator,
            &FxHashMap::from_iter([(Currency::USD, 10_000_000.0)]),
        ),
        0.0,
    );
}

#[test]
fn girr_vega_uses_one_percent_decay_for_both_maturities() {
    let mut sensitivities = FrtbSensitivities::new(Currency::USD);
    sensitivities
        .girr_vega
        .insert((Currency::USD, "5Y".into(), "1Y".into()), 100.0);
    sensitivities
        .girr_vega
        .insert((Currency::USD, "5Y".into(), "5Y".into()), 100.0);
    let expected = 198.02976741653376; // MAR21.89, same 5Y expiry, 1Y versus 5Y underlier
    close(
        vega_charge(
            FrtbRiskClass::Girr,
            &sensitivities,
            CorrelationScenario::Medium,
        ),
        expected,
    );
}

#[test]
fn curvature_scales_expiries_before_factor_netting_and_ir_uses_hvr() {
    use finstack_quant_margin::types::{SimmCurvatureSensitivity, SimmRiskClass};
    let calc = SimmCalculator::new(finstack_quant_margin::SimmVersion::default())
        .expect("embedded registry");
    let mut inputs: Vec<_> = [("2W", 1000.0), ("1Y", -1000.0)]
        .into_iter()
        .map(|(expiry, vega)| SimmCurvatureSensitivity {
            risk_class: SimmRiskClass::Equity,
            bucket: "residual".into(),
            factor: "ACME".into(),
            risk_tenor: None,
            expiry_tenor: expiry.into(),
            volatility_weighted_vega: vega,
        })
        .collect();
    // ISDA B.11, 2W and 1Y factors, z(99.5%) squared. IR includes 47% HVR.
    let expected = 3190.2037081622548;
    close(curvature(&calc, &inputs).expect("curvature"), expected);
    inputs.reverse();
    close(curvature(&calc, &inputs).expect("permuted"), expected);
    for input in &mut inputs {
        input.risk_class = SimmRiskClass::InterestRate;
        input.bucket = "USD".into();
        input.factor = "OIS".into();
        input.risk_tenor = Some("5Y".into());
    }
    close(
        curvature(&calc, &inputs).expect("IR curvature"),
        14441.845668457468,
    );
    // The same expiries on a second curve. Paragraph 11 squares the 0.993 sub-curve correlation.
    let mut two_curves = inputs.clone();
    two_curves.extend(inputs.iter().cloned().map(|mut input| {
        input.factor = "SOFR".into();
        input
    }));
    close(
        curvature(&calc, &two_curves).expect("two IR curves"),
        28797.985741009477,
    );
    inputs[0].expiry_tenor = "7Y".into();
    assert!(curvature(&calc, &inputs).is_err());
}

fn vega_charge(
    class: FrtbRiskClass,
    sens: &FrtbSensitivities,
    scenario: CorrelationScenario,
) -> f64 {
    finstack_quant_margin::regulatory::frtb::FrtbSbaEngine::new(vec![scenario], vec![class])
        .expect("selection")
        .calculate(sens)
        .expect("validated sensitivity fixture")
        .vega_by_risk_class[&class]
}

fn simm_test_date() -> finstack_quant_core::dates::Date {
    finstack_quant_core::dates::Date::from_calendar_date(2025, time::Month::January, 15)
        .expect("valid date")
}

fn ir_delta(calc: &SimmCalculator, values: &FxHashMap<(Currency, String), f64>) -> f64 {
    let mut sens = finstack_quant_margin::types::SimmSensitivities::new(Currency::USD);
    sens.ir_delta = values.clone();
    calc.calculate_from_sensitivities(&sens, Currency::USD, simm_test_date())
        .expect("valid IR fixture")
        .amount
        .amount()
}
fn credit_delta(
    calc: &SimmCalculator,
    values: &FxHashMap<(SimmCreditSector, String, String), f64>,
) -> f64 {
    let mut sens = finstack_quant_margin::types::SimmSensitivities::new(Currency::USD);
    sens.credit_qualifying_delta = values.clone();
    calc.calculate_from_sensitivities(&sens, Currency::USD, simm_test_date())
        .expect("valid credit fixture")
        .amount
        .amount()
}
fn fx_delta(calc: &SimmCalculator, values: &FxHashMap<Currency, f64>) -> f64 {
    let mut sens = finstack_quant_margin::types::SimmSensitivities::new(Currency::USD);
    sens.fx_delta = values.clone();
    calc.calculate_from_sensitivities(&sens, Currency::USD, simm_test_date())
        .expect("valid FX fixture")
        .amount
        .amount()
}
fn curvature(
    calc: &SimmCalculator,
    values: &[finstack_quant_margin::types::SimmCurvatureSensitivity],
) -> finstack_quant_core::Result<f64> {
    let mut sens = finstack_quant_margin::types::SimmSensitivities::new(Currency::USD);
    sens.curvature = values.to_vec();
    Ok(calc
        .calculate_from_sensitivities(&sens, Currency::USD, simm_test_date())?
        .amount
        .amount())
}
