//! Swaption Greek consistency and independent point references.

use crate::swaption::common::*;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;

#[test]
fn test_delta_gamma_consistency() {
    let (as_of, expiry, swap_start, swap_end) = standard_dates();
    let market = create_flat_market(as_of, 0.05, 0.30);

    // Compute delta and gamma
    let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);
    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta, MetricId::Gamma],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let delta = *result.get_measures().get("delta").unwrap();
    let gamma = *result.get_measures().get("gamma").unwrap();

    // QuantLib 1.43 BlackCalculator, 2026-12-16. USD Greeks
    // with respect to decimal swap rates at 30% volatility.
    assert_approx_eq(delta, 2_465_161.598_000_789_5, 1e-10, "Delta");
    assert_approx_eq(gamma, 104_119_489.766_187_67, 1e-10, "Gamma");
}

#[test]
fn test_metric_stability_across_maturities() {
    let as_of = time::macros::date!(2024 - 01 - 01);
    let swap_start = time::macros::date!(2025 - 01 - 01);
    let swap_end = time::macros::date!(2030 - 01 - 01);
    let market = create_flat_market(as_of, 0.05, 0.30);

    let metrics = vec![MetricId::Delta, MetricId::Vega, MetricId::Dv01];

    // Test across different expiries
    for months in [3, 6, 12] {
        let expiry = as_of
            .checked_add(time::Duration::days(months * 30))
            .unwrap();
        let swaption = create_standard_payer_swaption(expiry, swap_start, swap_end, 0.05);

        let result = swaption
            .price_with_metrics(
                &market,
                as_of,
                &metrics,
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        // All metrics should be finite and reasonable
        for (name, value) in result.get_measures() {
            assert!(
                value.is_finite(),
                "{} should be finite for {}M expiry, got: {}",
                name,
                months,
                value
            );
        }
    }
}
/// Positive-time Greeks on either side of the former 1/252 cutoff.
/// Offline 2026-12-16, QuantLib 1.43 VanillaSwap (ACT/360 curves,
/// quarterly versus semiannual 30/360) with BlackCalculator or
/// analytic Bachelier Greeks at the fixed market annuity. Each row
/// gives the model, displacement, volatility, days, strike, payer
/// and receiver deltas, gamma and vega per vol point, all in USD.
/// Strikes are par and ±2bp. Relative tolerance covers rounding.
#[test]
fn positive_time_greeks_match_fixed_annuity_references() {
    use finstack_quant_models::types::OptionType;
    use finstack_quant_models::volatility::sabr::SabrParameters;
    use finstack_quant_valuations_rates::VolatilityModel;
    use time::macros::date;

    let as_of = date!(2025 - 01 - 02);
    for (model, shift, sigma, days, strike, payer, receiver, expected_gamma, expected_vega) in [
        (
            VolatilityModel::Normal,
            0.0,
            0.005,
            1,
            0.05116437715685492,
            3390608.7189674787,
            -969598.1901827361,
            4963403741.628113,
            679.9183207709744,
        ),
        (
            VolatilityModel::Normal,
            0.0,
            0.005,
            1,
            0.05136437715685492,
            2180103.4545751074,
            -2180103.4545751074,
            6646508928.176343,
            910.4806750926497,
        ),
        (
            VolatilityModel::Normal,
            0.0,
            0.005,
            1,
            0.05156437715685492,
            969598.1901827361,
            -3390608.7189674787,
            4963403741.628113,
            679.9183207709744,
        ),
        (
            VolatilityModel::Normal,
            0.0,
            0.005,
            2,
            0.05116356951942463,
            3075868.953888007,
            -1283793.588533183,
            4060854001.5793395,
            1112.5627401587233,
        ),
        (
            VolatilityModel::Normal,
            0.0,
            0.005,
            2,
            0.051363569519424626,
            2179831.271210595,
            -2179831.271210595,
            4699204770.858426,
            1287.453361879021,
        ),
        (
            VolatilityModel::Normal,
            0.0,
            0.005,
            2,
            0.051563569519424625,
            1283793.588533183,
            -3075868.953888007,
            4060854001.5793395,
            1112.5627401587233,
        ),
        (
            VolatilityModel::Normal,
            0.0,
            0.005,
            3,
            0.051164585145202654,
            2922580.991387794,
            -1436424.4753173692,
            3480502503.2916083,
            1430.3434945034005,
        ),
        (
            VolatilityModel::Normal,
            0.0,
            0.005,
            3,
            0.05136458514520265,
            2179502.7333525815,
            -2179502.7333525815,
            3836306344.3427453,
            1576.5642510997584,
        ),
        (
            VolatilityModel::Normal,
            0.0,
            0.005,
            3,
            0.05156458514520265,
            1436424.4753173692,
            -2922580.991387794,
            3480502503.2916083,
            1430.3434945034005,
        ),
        (
            VolatilityModel::Black,
            0.0,
            0.2,
            1,
            0.05116437715685492,
            2822149.6837160774,
            -1538057.2254341375,
            3012031158.4303036,
            43.54323023718591,
        ),
        (
            VolatilityModel::Black,
            0.0,
            0.2,
            1,
            0.05136437715685492,
            2189208.2197517366,
            -2170998.6893984783,
            3234935498.4076934,
            46.765632160000806,
        ),
        (
            VolatilityModel::Black,
            0.0,
            0.2,
            1,
            0.05156437715685492,
            1557400.5696132216,
            -2802806.3395369933,
            3025411507.113375,
            43.73666236743815,
        ),
        (
            VolatilityModel::Black,
            0.0,
            0.2,
            2,
            0.05116356951942463,
            2645342.2896391805,
            -1714320.2527820095,
            2204804709.731157,
            63.74522373383426,
        ),
        (
            VolatilityModel::Black,
            0.0,
            0.2,
            2,
            0.051363569519424626,
            2192705.687254704,
            -2166956.855166486,
            2287163874.7326374,
            66.1263885491942,
        ),
        (
            VolatilityModel::Black,
            0.0,
            0.2,
            2,
            0.051563569519424625,
            1740914.3392652436,
            -2618748.2031559465,
            2214002863.8498344,
            64.01116039010411,
        ),
        (
            VolatilityModel::Black,
            0.0,
            0.2,
            3,
            0.051164585145202654,
            2566193.0811609845,
            -1792812.3855441785,
            1820839115.9587975,
            78.96916211372772,
        ),
        (
            VolatilityModel::Black,
            0.0,
            0.2,
            3,
            0.05136458514520265,
            2195268.1598985335,
            -2163737.3068066295,
            1867117528.6983683,
            80.976240853396,
        ),
        (
            VolatilityModel::Black,
            0.0,
            0.2,
            3,
            0.05156458514520265,
            1825045.4225413043,
            -2533960.0441638585,
            1828271094.460439,
            79.29148444851168,
        ),
        (
            VolatilityModel::ShiftedBlack,
            0.02,
            0.2,
            1,
            0.05116437715685492,
            2649682.4415187067,
            -1710524.4676315081,
            2243005598.380769,
            62.59367467002117,
        ),
        (
            VolatilityModel::ShiftedBlack,
            0.02,
            0.2,
            1,
            0.05136437715685492,
            2189208.2197517324,
            -2170998.6893984824,
            2328338782.430621,
            64.97499621680204,
        ),
        (
            VolatilityModel::ShiftedBlack,
            0.02,
            0.2,
            1,
            0.05156437715685492,
            1729352.136177769,
            -2630854.772972446,
            2249752323.7982664,
            62.78194987369306,
        ),
        (
            VolatilityModel::ShiftedBlack,
            0.02,
            0.2,
            2,
            0.05116356951942463,
            2520209.623803586,
            -1839452.9186176043,
            1614593194.6978836,
            90.11215464897012,
        ),
        (
            VolatilityModel::ShiftedBlack,
            0.02,
            0.2,
            2,
            0.051363569519424626,
            2192705.6872547064,
            -2166956.8551664837,
            1646174672.5010734,
            91.87475034254138,
        ),
        (
            VolatilityModel::ShiftedBlack,
            0.02,
            0.2,
            2,
            0.051563569519424625,
            1865650.8237672143,
            -2494011.718653976,
            1619287149.84022,
            90.37412925228871,
        ),
        (
            VolatilityModel::ShiftedBlack,
            0.02,
            0.2,
            3,
            0.051164585145202654,
            2463158.2392073646,
            -1895847.2274977984,
            1325992844.257167,
            111.01075524914245,
        ),
        (
            VolatilityModel::ShiftedBlack,
            0.02,
            0.2,
            3,
            0.05136458514520265,
            2195268.1598985326,
            -2163737.3068066305,
            1343855878.7078526,
            112.50623009578318,
        ),
        (
            VolatilityModel::ShiftedBlack,
            0.02,
            0.2,
            3,
            0.05156458514520265,
            1927747.9952030051,
            -2431257.471502158,
            1329803203.480507,
            111.32975459893956,
        ),
    ] {
        let market = match model {
            VolatilityModel::Normal => create_normal_market(as_of, 0.05, sigma),
            VolatilityModel::Black | VolatilityModel::ShiftedBlack => {
                create_flat_market(as_of, 0.05, sigma)
            }
        };
        let expiry = as_of + time::Duration::days(days);
        let maturity = expiry.replace_year(2030).unwrap();
        for (side, expected_delta) in [(OptionType::Call, payer), (OptionType::Put, receiver)] {
            let mut option = create_standard_payer_swaption(expiry, expiry, maturity, strike);
            option.vol_model = model;
            option.option_type = side;
            if shift > 0.0 {
                option.sabr_params = Some(
                    SabrParameters::new(0.20, 1.0, 0.0, 0.0, Some(shift))
                        .expect("valid SABR parameters"),
                );
            }
            let result = option
                .price_with_metrics(
                    &market,
                    as_of,
                    &[MetricId::Delta, MetricId::Gamma, MetricId::Vega],
                    Default::default(),
                )
                .unwrap();
            for (name, expected) in [
                ("delta", expected_delta),
                ("gamma", expected_gamma),
                ("vega", expected_vega),
            ] {
                let actual = result.get_measures().get(name).unwrap();
                assert!(
                    (actual - expected).abs() <= expected.abs().max(1.0) * 1e-10,
                    "{model:?}/{shift}/{days}/{strike}/{side:?} {name}: actual={actual}, expected={expected}"
                );
            }
        }
    }
}

#[test]
fn live_zero_volatility_greeks_are_unavailable_and_expired_cash_risk_is_zero() {
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_rates::VolatilityModel;
    use rust_decimal::Decimal;
    use time::macros::date;
    let as_of = date!(2025 - 01 - 02);
    let expiry = date!(2025 - 01 - 03);
    let market = create_normal_market(as_of, 0.0, 0.0);
    for side in [OptionType::Call, OptionType::Put] {
        let mut option = create_standard_payer_swaption(expiry, expiry, date!(2030 - 01 - 03), 0.0);
        option.vol_model = VolatilityModel::Normal;
        option.option_type = side;
        for strike in [Decimal::new(-1, 2), Decimal::ZERO, Decimal::new(1, 2)] {
            option.underlying_fixed_leg.rate = strike;
            let inputs = option.greek_inputs(&market, as_of).unwrap().unwrap();
            assert_eq!(inputs.forward, 0.0);
            for metric in [MetricId::Delta, MetricId::Gamma, MetricId::Vega] {
                let result =
                    option.price_with_metrics(&market, as_of, &[metric], Default::default());
                assert!(result.unwrap_err().to_string().contains("unavailable"));
            }
        }
        let expired = option
            .price_with_metrics(
                &market,
                expiry + time::Duration::days(1),
                &[MetricId::Delta, MetricId::Gamma, MetricId::Vega],
                Default::default(),
            )
            .unwrap();
        for name in ["delta", "gamma", "vega"] {
            assert_eq!(*expired.get_measures().get(name).unwrap(), 0.0);
        }
    }
}
