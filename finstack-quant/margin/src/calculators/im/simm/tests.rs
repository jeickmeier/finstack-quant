use super::calculator::*;
use super::params::*;
use crate::calculators::traits::{ImCalculator, ImResult};
use crate::types::{
    ImMethodology, SimmCreditSector, SimmRiskClass, SimmSensitivities, ordered_tenor_pair,
};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

mod unit_tests {
    use super::*;
    use crate::calculators::im::inputs::TradeInputs;
    use crate::registry::validate_simm_params;
    use crate::types::SimmCurvatureSensitivity;
    fn test_date() -> Date {
        Date::from_calendar_date(2025, time::Month::January, 15).expect("date")
    }
    fn usd_tenors(values: &FxHashMap<String, f64>) -> FxHashMap<(Currency, String), f64> {
        values
            .iter()
            .map(|(tenor, amount)| ((Currency::USD, tenor.clone()), *amount))
            .collect()
    }
    fn single_credit(amount: f64) -> FxHashMap<(String, String), f64> {
        [(("NAME".to_string(), "5Y".to_string()), amount)]
            .into_iter()
            .collect()
    }

    #[test]
    fn simm_version_display() {
        assert_eq!(SimmVersion::V2_6.to_string(), "SIMM v2.6");
        assert_eq!(SimmVersion::V2_6.as_str(), "v2_6");
        assert!(
            "v2_5".parse::<SimmVersion>().is_err(),
            "v2.5 tables are not shipped, so the version is not selectable"
        );
        for noncanonical in ["SIMM 2.6", "2_6", "v2.6", " V2_6"] {
            assert!(noncanonical.parse::<SimmVersion>().is_err());
        }
    }

    #[test]
    fn validate_rejects_missing_ir_tenor_pair() {
        let mut params = SimmCalculator::new(SimmVersion::V2_6)
            .expect("registry should load")
            .params;
        let mut tenors = params.ir_delta_weights.keys();
        let a = tenors
            .next()
            .expect("embedded SIMM registry should define at least two IR tenors");
        let b = tenors
            .next()
            .expect("embedded SIMM registry should define at least two IR tenors");
        let pair = ordered_tenor_pair(a, b);
        params.ir_tenor_correlations.remove(&pair);
        let err =
            validate_simm_params(&params).expect_err("should reject missing ir_tenor_correlations");
        let msg = err.to_string();
        assert!(
            msg.contains("ir_tenor_correlations"),
            "error should name the map: {msg}"
        );
    }

    #[test]
    fn ir_delta_calculation() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        // Single-tenor: correlation matrix is 1.0 on diagonal so
        // result = sqrt((dv01 * weight)^2) = |dv01 * weight|
        let dv01_by_tenor: FxHashMap<String, f64> = [
            ("5Y".to_string(), 100_000.0), // $100K DV01 at 5y
        ]
        .into_iter()
        .collect();

        let ir_margin = calc
            .aggregate_ir(
                &usd_tenors(&dv01_by_tenor),
                &FxHashMap::default(),
                false,
                None,
            )
            .expect("valid IR delta");

        // ISDA SIMM v2.6 D.1 p14: regular-currency 5Y weight is 60bp.
        assert!(
            (ir_margin - 6000000.0).abs() < 1e-6,
            "ir_margin differs from the SIMM v2.6 worksheet"
        );
    }

    #[test]
    fn credit_non_qualifying_delta_calculation() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        let cs01 = 50_000.0;
        let cnq_margin = calc
            .non_qualifying_margin(&single_credit(cs01), false, None)
            .expect("valid CNQ delta");

        // ISDA SIMM v2.6 F.1 p18: unclassified non-qualifying credit
        // uses the 1300bp residual weight, below the USD500K/bp threshold.
        assert!(
            (cnq_margin - 65000000.0).abs() < 1e-6,
            "cnq_margin differs from the SIMM v2.6 worksheet"
        );
    }

    #[test]
    fn fx_delta_bucketed_preserves_partial_offset() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");
        let mut fx_delta = FxHashMap::default();
        fx_delta.insert(Currency::EUR, 100.0);
        fx_delta.insert(Currency::JPY, -100.0);

        let actual = calc
            .calculate_fx_delta_bucketed(&fx_delta, None)
            .expect("valid FX delta");
        let expected = 740.0; // I, 7.4 regular weight with 50% correlation.

        assert!(
            (actual - expected).abs() < 1e-9,
            "opposite FX deltas should aggregate with rho=0.5: expected {expected}, got {actual}"
        );
    }

    #[test]
    fn params_loaded() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");
        assert_eq!(calc.version(), SimmVersion::V2_6);
        assert!(calc.params.ir_delta_weights.contains_key("5Y"));
        assert!(
            calc.params
                .cq_bucket_weights
                .contains_key(&SimmCreditSector::Financial)
        );
    }

    #[test]
    fn aggregation() {
        let calc = SimmCalculator::new(SimmVersion::default()).expect("embedded registry");

        let risk_class_margins: FxHashMap<SimmRiskClass, f64> = [
            (SimmRiskClass::InterestRate, 1_000_000.0),
            (SimmRiskClass::CreditQualifying, 500_000.0),
        ]
        .into_iter()
        .collect();

        let total = calc
            .aggregate_risk_classes(&risk_class_margins)
            .expect("valid risk-class aggregation");

        // ISDA v2.6 K: IR/CQ correlation is 4%.
        let expected = 1135781.6691600548;
        assert!((total - expected).abs() < 1e-6);
    }

    #[test]
    fn calculate_from_sensitivities_uses_risk_class_correlation() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.add_ir_delta(Currency::USD, "5Y", 100_000.0);
        sens.add_equity_delta("AAPL", 100_000.0);

        let result = calc
            .calculate_from_sensitivities(&sens, Currency::USD, test_date())
            .expect("valid sensitivity fixture");
        let total_im = result.amount.amount();
        let breakdown = &result.breakdown;

        let ir_margin = breakdown
            .get("IR_Delta")
            .expect("IR margin present")
            .amount();
        let eq_margin = breakdown
            .get("Equity_Delta")
            .expect("Equity margin present")
            .amount();

        // ISDA v2.6 D/G/K, regular IR, residual equity, 7% correlation.
        assert_eq!(ir_margin, 6_000_000.0);
        assert_eq!(eq_margin, 5_000_000.0);
        let expected = 8074651.69527454;
        assert!((total_im - expected).abs() < 1.0);
    }

    #[test]
    fn ir_delta_multi_tenor_with_correlations() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        let dv01_by_tenor: FxHashMap<String, f64> = [
            ("5Y".to_string(), 100_000.0),
            ("10Y".to_string(), -80_000.0), // Partially hedged
        ]
        .into_iter()
        .collect();

        let ir_margin = calc
            .aggregate_ir(
                &usd_tenors(&dv01_by_tenor),
                &FxHashMap::default(),
                false,
                None,
            )
            .expect("valid multi-tenor IR delta");

        // D.1-D.2, 60 bp weights on both tenors, 95% correlation.
        assert!(
            (ir_margin - 2078460.9690826528).abs() < 1e-6,
            "ir_margin differs from the SIMM v2.6 worksheet"
        );
    }

    #[test]
    fn ir_vega_calculation() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        let vega_by_tenor: FxHashMap<String, f64> =
            [("5Y".to_string(), 500_000.0)].into_iter().collect();

        let ir_vega_margin = calc
            .aggregate_ir(
                &usd_tenors(&vega_by_tenor),
                &FxHashMap::default(),
                true,
                None,
            )
            .expect("valid IR vega");
        // D.1 paragraph 35: single tenor uses VRW 0.23; no IR vega HVR.
        assert!((ir_vega_margin - 115_000.0).abs() < 1.0);
    }

    #[test]
    fn m15_ir_vega_multi_currency_preserves_same_tenor_exposures() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");
        let mut sensitivities = SimmSensitivities::new(Currency::USD);
        sensitivities.add_ir_vega(Currency::USD, "5Y", 500_000.0);
        sensitivities.add_ir_vega(Currency::EUR, "5Y", 500_000.0);

        let result = calc
            .calculate_from_sensitivities(&sensitivities, Currency::USD, test_date())
            .expect("valid sensitivity fixture");
        let ir_vega_margin = result
            .breakdown
            .get("IR_Vega")
            .expect("M-15: IR vega margin should be present")
            .amount();

        // D.1-D.2, USD 115k in each currency at 32% correlation.
        assert!(
            (ir_vega_margin - 186852.88330662707).abs() < 1e-6,
            "ir_vega_margin differs from the SIMM v2.6 worksheet"
        );
        assert!(
            (result.amount.amount() - 186852.88330662707).abs() < 1e-6,
            "result.amount.amount() differs from the SIMM v2.6 worksheet"
        );
    }

    #[test]
    fn curvature_is_computed_within_each_class_before_class_correlation() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry");
        let inputs = [
            SimmCurvatureSensitivity {
                risk_class: SimmRiskClass::InterestRate,
                bucket: "USD".into(),
                factor: "OIS".into(),
                risk_tenor: Some("5Y".into()),
                expiry_tenor: "2W".into(),
                volatility_weighted_vega: 1000.0,
            },
            SimmCurvatureSensitivity {
                risk_class: SimmRiskClass::Equity,
                bucket: "residual".into(),
                factor: "ACME".into(),
                risk_tenor: None,
                expiry_tenor: "2W".into(),
                volatility_weighted_vega: 500.0,
            },
        ];
        // B.11, K. Two-week scale 0.5 and z(99.5%) squared, IR HVR 47%.
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.curvature = inputs.to_vec();
        for _ in 0..2 {
            let result = calc
                .calculate_from_sensitivities(&sens, Currency::USD, test_date())
                .expect("curvature");
            assert!(
                (result.breakdown["IR_Curvature"].amount() - 15017.873700817596).abs() < 1e-9,
                "Amount differs from the SIMM v2.6 worksheet"
            );
            assert!(
                (result.breakdown["Equity_Curvature"].amount() - 1658.7241502553034).abs() < 1e-9,
                "Amount differs from the SIMM v2.6 worksheet"
            );
            assert!(
                (result.amount.amount() - 15224.170508483317).abs() < 1e-9,
                "result.amount.amount() differs from the SIMM v2.6 worksheet"
            );
            sens.curvature.reverse();
        }
    }

    #[test]
    fn simm_curvature_breakdown_keys_match_all_six_risk_classes() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.curvature = vec![
            SimmCurvatureSensitivity {
                risk_class: SimmRiskClass::InterestRate,
                bucket: "USD".into(),
                factor: "OIS".into(),
                risk_tenor: Some("5Y".into()),
                expiry_tenor: "1Y".into(),
                volatility_weighted_vega: 1_000.0,
            },
            SimmCurvatureSensitivity {
                risk_class: SimmRiskClass::CreditQualifying,
                bucket: "sovereign".into(),
                factor: "ACME".into(),
                risk_tenor: Some("5Y".into()),
                expiry_tenor: "1Y".into(),
                volatility_weighted_vega: 1_000.0,
            },
            SimmCurvatureSensitivity {
                risk_class: SimmRiskClass::CreditNonQualifying,
                bucket: "residual".into(),
                factor: "RMBS".into(),
                risk_tenor: Some("5Y".into()),
                expiry_tenor: "1Y".into(),
                volatility_weighted_vega: 1_000.0,
            },
            SimmCurvatureSensitivity {
                risk_class: SimmRiskClass::Equity,
                bucket: "residual".into(),
                factor: "AAPL".into(),
                risk_tenor: None,
                expiry_tenor: "1Y".into(),
                volatility_weighted_vega: 1_000.0,
            },
            SimmCurvatureSensitivity {
                risk_class: SimmRiskClass::Fx,
                bucket: "fx".into(),
                factor: "EUR/USD".into(),
                risk_tenor: None,
                expiry_tenor: "1Y".into(),
                volatility_weighted_vega: 1_000.0,
            },
            SimmCurvatureSensitivity {
                risk_class: SimmRiskClass::Commodity,
                bucket: "1".into(),
                factor: "CL".into(),
                risk_tenor: None,
                expiry_tenor: "1Y".into(),
                volatility_weighted_vega: 1_000.0,
            },
        ];

        let result = calc
            .calculate_from_sensitivities(&sens, Currency::USD, test_date())
            .expect("all-class curvature");
        let keys: Vec<&str> = result.breakdown_keys().collect();
        assert_eq!(
            keys,
            vec![
                "Commodity_Curvature",
                "Credit_NonQualifying_Curvature",
                "Credit_Qualifying_Curvature",
                "Equity_Curvature",
                "FX_Curvature",
                "IR_Curvature",
            ]
        );
        let detail = result.simm_detail.as_ref().expect("simm detail");
        let mut detail_components: Vec<&str> = detail
            .components
            .iter()
            .map(|c| c.component.as_str())
            .collect();
        detail_components.sort_unstable();
        assert_eq!(detail_components, keys);
    }

    #[test]
    fn commodity_delta_uses_bucket_correlations() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");
        let delta_by_bucket: FxHashMap<String, f64> =
            [("2".to_string(), 100_000.0), ("3".to_string(), -100_000.0)]
                .into_iter()
                .collect();

        let actual = calc
            .aggregate_commodity(&delta_by_bucket, false, None)
            .expect("valid commodity delta");
        let expected = 1300461.4565607086; // H, weights 29 and 33 at rho 92%.

        assert!(
            (actual - expected).abs() < 1.0,
            "expected correlated commodity margin {}, got {}",
            expected,
            actual
        );
    }

    #[test]
    fn public_calculate_matches_full_simm_sensitivities() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");
        let as_of = Date::from_calendar_date(2024, time::Month::January, 1).expect("valid date");

        let mut sensitivities = SimmSensitivities::new(Currency::USD);
        sensitivities.add_ir_delta(Currency::USD, "5Y", 50_000.0);
        sensitivities.add_equity_delta("AAPL", 100_000.0);
        sensitivities.add_fx_delta(Currency::EUR, 80_000.0);

        let instrument = TradeInputs {
            id: "SIMM",
            mtm: Money::from((1_000_000_i64, Currency::USD)),
            exposure: None,
            sensitivities: sensitivities.clone(),
        };
        let market = MarketContext::new();

        let direct = calc
            .calculate_from_sensitivities(&sensitivities, Currency::USD, as_of)
            .expect("valid sensitivity fixture");
        let actual = calc
            .calculate(&instrument, &market, as_of)
            .expect("SIMM calculation should succeed");

        // D/G/I/K. The three pair correlations are 7%, 14% and 39%.
        for margin in [&direct, &actual] {
            assert_eq!(margin.breakdown.len(), 3);
            assert_eq!(margin.breakdown["IR_Delta"].amount(), 3_000_000.0);
            assert_eq!(margin.breakdown["Equity_Delta"].amount(), 5_000_000.0);
            assert_eq!(margin.breakdown["FX_Delta"].amount(), 592_000.0);
            assert!(
                (margin.amount.amount() - 6265504.289360913).abs() < 1e-6,
                "margin.amount.amount() differs from the SIMM v2.6 worksheet"
            );
        }
    }

    // Bucketed credit qualifying delta tests

    #[test]
    fn bucketed_single_bucket_uses_sector_weight_and_concentration() {
        // When all sensitivities are in one bucket with one name, the bucketed
        // aggregation should produce K = |cs01 * sector_weight| multiplied by
        // the bucket concentration factor.
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        let cs01 = 50_000.0;
        let sector = SimmCreditSector::BasicMaterials;
        // E and J, 84 bp below the USD 170k threshold.

        // Bucketed path: single name in one bucket.
        let mut bucketed: FxHashMap<(SimmCreditSector, String, String), f64> = FxHashMap::default();
        bucketed.insert((sector, "ISSUER_A".to_string(), "5Y".to_string()), cs01);
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.credit_qualifying_delta = bucketed;
        let result = calc
            .calculate_from_sensitivities(&sens, Currency::USD, test_date())
            .expect("CQ delta");
        assert!(
            (result.breakdown["Credit_Qualifying_Delta"].amount() - 4200000.0).abs() < 1e-6,
            "Amount differs from the SIMM v2.6 worksheet"
        );
        assert!(
            (result.amount.amount() - 4200000.0).abs() < 1e-6,
            "result.amount.amount() differs from the SIMM v2.6 worksheet"
        );
    }

    #[test]
    fn bucketed_diversification_reduces_margin() {
        // A diversified portfolio across multiple sectors should produce LOWER
        // margin than the equivalent scalar approach (which sums everything
        // into one bucket with no diversification benefit).
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        let cs01_per_name = 1_000.0;

        // Bucketed path: spread across four different sectors.
        let mut bucketed: FxHashMap<(SimmCreditSector, String, String), f64> = FxHashMap::default();
        bucketed.insert(
            (
                SimmCreditSector::Sovereign,
                "GOVT_A".to_string(),
                "5Y".to_string(),
            ),
            cs01_per_name,
        );
        bucketed.insert(
            (
                SimmCreditSector::Financial,
                "BANK_A".to_string(),
                "5Y".to_string(),
            ),
            cs01_per_name,
        );
        bucketed.insert(
            (
                SimmCreditSector::BasicMaterials,
                "MINING_A".to_string(),
                "5Y".to_string(),
            ),
            cs01_per_name,
        );
        bucketed.insert(
            (
                SimmCreditSector::TechnologyMedia,
                "TECH_A".to_string(),
                "5Y".to_string(),
            ),
            cs01_per_name,
        );
        // E, 75 / 90 / 84 / 62 bp. Upper triangle 38/38/37, 48/48, 51 percent.
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.credit_qualifying_delta = bucketed;
        let result = calc
            .calculate_from_sensitivities(&sens, Currency::USD, test_date())
            .expect("CQ delta");
        assert!(
            (result.breakdown["Credit_Qualifying_Delta"].amount() - 236454.1393166971).abs() < 1e-6,
            "Amount differs from the SIMM v2.6 worksheet"
        );
        assert!(
            (result.amount.amount() - 236454.1393166971).abs() < 1e-6,
            "result.amount.amount() differs from the SIMM v2.6 worksheet"
        );
    }

    #[test]
    fn bucketed_inter_bucket_correlation_formula() {
        // Verify the inter-bucket aggregation formula directly.
        // Two buckets with known K values and inter-bucket correlation gamma.
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        let cs01_a = 100_000.0;
        let cs01_b = 80_000.0;
        let sector_a = SimmCreditSector::Sovereign;
        let sector_b = SimmCreditSector::Financial;

        // E, sovereign / financial at 75 and 90 bp with 38% correlation.
        let mut bucketed: FxHashMap<(SimmCreditSector, String, String), f64> = FxHashMap::default();
        bucketed.insert((sector_a, "GOVT_A".to_string(), "5Y".to_string()), cs01_a);
        bucketed.insert((sector_b, "BANK_A".to_string(), "5Y".to_string()), cs01_b);
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.credit_qualifying_delta = bucketed;
        let result = calc
            .calculate_from_sensitivities(&sens, Currency::USD, test_date())
            .expect("CQ delta");
        assert!(
            (result.breakdown["Credit_Qualifying_Delta"].amount() - 12211879.462228572).abs()
                < 1e-6,
            "Amount differs from the SIMM v2.6 worksheet"
        );
        assert!(
            (result.amount.amount() - 12211879.462228572).abs() < 1e-6,
            "result.amount.amount() differs from the SIMM v2.6 worksheet"
        );
    }

    #[test]
    fn bucketed_intra_bucket_two_names() {
        // Verify intra-bucket aggregation with two names in the same sector.
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        let cs01_1 = 60_000.0;
        let cs01_2 = 40_000.0;
        let sector = SimmCreditSector::Financial;
        // E, two financial names at 90 bp and 46% issuer correlation.
        let mut bucketed: FxHashMap<(SimmCreditSector, String, String), f64> = FxHashMap::default();
        bucketed.insert((sector, "BANK_A".to_string(), "5Y".to_string()), cs01_1);
        bucketed.insert((sector, "BANK_B".to_string(), "5Y".to_string()), cs01_2);
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.credit_qualifying_delta = bucketed;
        let result = calc
            .calculate_from_sensitivities(&sens, Currency::USD, test_date())
            .expect("CQ delta");
        assert!(
            (result.breakdown["Credit_Qualifying_Delta"].amount() - 7746276.524886005).abs() < 1e-6,
            "Amount differs from the SIMM v2.6 worksheet"
        );
        assert!(
            (result.amount.amount() - 7746276.524886005).abs() < 1e-6,
            "result.amount.amount() differs from the SIMM v2.6 worksheet"
        );
    }

    #[test]
    fn calculate_from_sensitivities_uses_sector_bucketed_credit_qualifying_delta() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.add_credit_qualifying_delta(SimmCreditSector::Sovereign, "GOVT_A", "5Y", 50_000.0);
        sens.add_credit_qualifying_delta(SimmCreditSector::Financial, "BANK_A", "5Y", 50_000.0);

        let result = calc
            .calculate_from_sensitivities(&sens, Currency::USD, test_date())
            .expect("valid sensitivity fixture");
        assert!(
            (result.breakdown["Credit_Qualifying_Delta"].amount() - 6865675.494807485).abs() < 1e-6,
            "Amount differs from the SIMM v2.6 worksheet"
        );
        assert!(
            (result.amount.amount() - 6865675.494807485).abs() < 1e-6,
            "result.amount.amount() differs from the SIMM v2.6 worksheet"
        );
    }

    // ISDA v2.6 E, F, H and K. Keep the registry fixed and vary exposures.
    // Financial and residual credit VRW 76%, commodity VRW 55% with HVR 74%.
    // The three original exposures are paired with IR delta USD 600k.
    fn check_vegas(cq: f64, cnq: f64, commodity: f64, expected: [f64; 4]) {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry");
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.add_ir_delta(Currency::USD, "5Y", 10_000.0);
        sens.add_credit_qualifying_vega(SimmCreditSector::Financial, "BANK_A", "5Y", cq);
        sens.add_credit_non_qualifying_vega("RMBS_A", "5Y", cnq);
        sens.add_commodity_vega("Crude", commodity);
        let result = calc
            .calculate_from_sensitivities(&sens, Currency::USD, test_date())
            .expect("SIMM");
        assert_eq!(result.breakdown["IR_Delta"].amount(), 600_000.0);
        let [cq, cnq, commodity, total] = expected;
        assert_eq!(result.breakdown["Credit_Qualifying_Vega"].amount(), cq);
        assert_eq!(result.breakdown["Credit_NonQualifying_Vega"].amount(), cnq);
        assert!((result.breakdown["Commodity_Vega"].amount() - commodity).abs() < 1e-6);
        assert!((result.amount.amount() - total).abs() < 1e-6);
    }
    #[test]
    fn cq_vega_weight_is_read_by_the_calculation() {
        check_vegas(
            25000.0,
            15000.0,
            20000.0,
            [19000.0, 11400.0, 8140.0, 604973.1945136082],
        );
        check_vegas(
            50000.0,
            15000.0,
            20000.0,
            [38000.0, 11400.0, 8140.0, 606881.3808974535],
        );
    }
    #[test]
    fn cnq_vega_weight_is_read_by_the_calculation() {
        check_vegas(
            25000.0,
            15000.0,
            20000.0,
            [19000.0, 11400.0, 8140.0, 604973.1945136082],
        );
        check_vegas(
            25000.0,
            30000.0,
            20000.0,
            [19000.0, 22800.0, 8140.0, 605976.9930946224],
        );
    }
    #[test]
    fn commodity_vega_weight_is_read_by_the_calculation() {
        check_vegas(
            25000.0,
            15000.0,
            20000.0,
            [19000.0, 11400.0, 8140.0, 604973.1945136082],
        );
        check_vegas(
            25000.0,
            15000.0,
            40000.0,
            [19000.0, 11400.0, 16280.0, 608221.6399964737],
        );
    }

    /// Each vega sensitivity family must move the aggregate margin, proving the
    /// input path reaches the calculation rather than being dropped.
    #[test]
    fn credit_and_commodity_vega_sensitivities_change_total_margin() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");
        let mut anchor = SimmSensitivities::new(Currency::USD);
        anchor.add_ir_delta(Currency::USD, "5Y", 10_000.0);
        let baseline = calc
            .calculate_from_sensitivities(&anchor, Currency::USD, test_date())
            .expect("valid sensitivity fixture")
            .amount
            .amount();

        let mut with_cq = anchor.clone();
        with_cq.add_credit_qualifying_vega(SimmCreditSector::Financial, "BANK_A", "5Y", 25_000.0);
        let cq = calc
            .calculate_from_sensitivities(&with_cq, Currency::USD, test_date())
            .expect("valid sensitivity fixture");
        assert_eq!(baseline, 600_000.0);
        assert_eq!(cq.breakdown["Credit_Qualifying_Vega"].amount(), 19_000.0);
        assert!(
            (cq.amount.amount() - 601059.897181637).abs() < 1e-6,
            "cq.amount.amount() differs from the SIMM v2.6 worksheet"
        );

        let mut with_cnq = anchor.clone();
        with_cnq.add_credit_non_qualifying_vega("RMBS_A", "5Y", 15_000.0);
        let cnq = calc
            .calculate_from_sensitivities(&with_cnq, Currency::USD, test_date())
            .expect("valid sensitivity fixture");
        assert_eq!(
            cnq.breakdown["Credit_NonQualifying_Vega"].amount(),
            11_400.0
        );
        assert!(
            (cnq.amount.amount() - 600564.034887205).abs() < 1e-6,
            "cnq.amount.amount() differs from the SIMM v2.6 worksheet"
        );

        let mut with_commodity = anchor.clone();
        with_commodity.add_commodity_vega("Crude", 20_000.0);
        let commodity = calc
            .calculate_from_sensitivities(&with_commodity, Currency::USD, test_date())
            .expect("valid sensitivity fixture");
        assert!(
            (commodity.breakdown["Commodity_Vega"].amount() - 8140.0).abs() < 1e-6,
            "Amount differs from the SIMM v2.6 worksheet"
        );
        assert!(
            (commodity.amount.amount() - 603059.2173244681).abs() < 1e-6,
            "commodity.amount.amount() differs from the SIMM v2.6 worksheet"
        );
    }

    #[test]
    fn zero_credit_and_commodity_vega_contributes_nothing() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");
        let mut anchor = SimmSensitivities::new(Currency::USD);
        anchor.add_ir_delta(Currency::USD, "5Y", 10_000.0);

        let mut zeroed = anchor.clone();
        zeroed.add_credit_qualifying_vega(SimmCreditSector::Financial, "BANK_A", "5Y", 0.0);
        zeroed.add_credit_non_qualifying_vega("RMBS_A", "5Y", 0.0);
        zeroed.add_commodity_vega("Crude", 0.0);

        let baseline = calc
            .calculate_from_sensitivities(&anchor, Currency::USD, test_date())
            .expect("valid sensitivity fixture")
            .amount
            .amount();
        let with_zero = calc
            .calculate_from_sensitivities(&zeroed, Currency::USD, test_date())
            .expect("valid sensitivity fixture");

        assert_eq!(baseline, 600_000.0);
        assert_eq!(with_zero.amount.amount(), 600_000.0);
        assert!(!with_zero.breakdown.contains_key("Credit_Qualifying_Vega"));
        assert!(
            !with_zero
                .breakdown
                .contains_key("Credit_NonQualifying_Vega")
        );
        assert!(!with_zero.breakdown.contains_key("Commodity_Vega"));

        assert_eq!(
            calc.non_qualifying_margin(&single_credit(0.0), true, None)
                .expect("zero CNQ vega"),
            0.0
        );
        assert_eq!(
            calc.aggregate_commodity(&FxHashMap::default(), true, None)
                .expect("empty commodity vega"),
            0.0
        );
    }

    /// A single name / single bucket reduces to `|vega * VRW|` for each of the
    /// three risk classes, mirroring the equivalent single-factor delta cases.
    #[test]
    fn single_factor_credit_and_commodity_vega_match_closed_form() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");

        let mut cq = SimmSensitivities::new(Currency::USD);
        cq.add_credit_qualifying_vega(SimmCreditSector::Financial, "BANK_A", "5Y", 25000.0);
        let result = calc
            .calculate_from_sensitivities(&cq, Currency::USD, test_date())
            .expect("CQ");
        assert_eq!(result.amount.amount(), 19_000.0);
        let expected_cnq = 11_400.0;
        assert!(
            (calc
                .non_qualifying_margin(&single_credit(15_000.0), true, None)
                .expect("CNQ vega")
                - expected_cnq)
                .abs()
                < 1e-6
        );
        assert!(
            (calc
                .non_qualifying_margin(&single_credit(-15_000.0), true, None)
                .expect("CNQ vega negative")
                - expected_cnq)
                .abs()
                < 1e-6,
            "vega margin is sign-insensitive, matching the delta path"
        );

        let mut commodity: FxHashMap<String, f64> = FxHashMap::default();
        commodity.insert("Crude".to_string(), 20_000.0);
        let expected_commodity = 8_140.0;
        assert!(
            (calc
                .aggregate_commodity(&commodity, true, None)
                .expect("commodity vega")
                - expected_commodity)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn registry_ir_tenors_match_the_published_simm_tenor_set() {
        let calc = SimmCalculator::new(SimmVersion::default()).expect("registry should load");
        let mut registry: Vec<&str> = calc
            .params
            .ir_delta_weights
            .keys()
            .map(String::as_str)
            .collect();
        registry.sort_unstable();
        let mut published: Vec<&str> = crate::types::SIMM_TENORS.to_vec();
        published.sort_unstable();
        assert_eq!(registry, published, "registry tenors drifted");
    }

    #[test]
    fn typed_calculation_rejects_unknown_tenor_instead_of_zero_margin() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry should load");
        let as_of = test_date();
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.add_ir_delta(Currency::USD, "7Y", 50_000.0);
        let err = calc
            .calculate_from_sensitivities(&sens, Currency::USD, as_of)
            .expect_err("7Y must be rejected");
        assert!(err.to_string().contains("7Y"), "{err}");

        let mut good = SimmSensitivities::new(Currency::USD);
        good.add_ir_delta(Currency::USD, "5Y", 50_000.0);
        let result = calc
            .calculate_from_sensitivities(&good, Currency::USD, as_of)
            .expect("valid tenor prices");
        assert_eq!(result.amount.amount(), 3_000_000.0);
        assert_eq!(result.mpor_days, 10);
        assert_eq!(result.breakdown["IR_Delta"].amount(), 3_000_000.0);
    }

    fn detail_fixture() -> SimmSensitivities {
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.add_ir_delta(Currency::USD, "2Y", 4.0e9); // breaches the concentration threshold
        sens.add_ir_delta(Currency::USD, "10Y", -2.5e9);
        sens.add_ir_delta(Currency::EUR, "5Y", 60_000.0);
        sens.add_ir_delta(Currency::JPY, "5Y", -45_000.0);
        sens.add_ir_vega(Currency::USD, "5Y", 500_000.0);
        sens.add_ir_vega(Currency::EUR, "10Y", -200_000.0);
        sens.add_credit_qualifying_delta(SimmCreditSector::Financial, "BANK_A", "5Y", 30_000.0);
        sens.add_credit_qualifying_delta(SimmCreditSector::Financial, "BANK_B", "5Y", -12_000.0);
        sens.add_credit_qualifying_delta(SimmCreditSector::Sovereign, "SOV_A", "10Y", 9_000.0);
        sens.add_credit_qualifying_delta(SimmCreditSector::Residual, "UNRATED", "5Y", 2_000.0);
        sens.add_credit_qualifying_vega(SimmCreditSector::Financial, "BANK_A", "5Y", 7_000.0);
        sens.add_credit_non_qualifying_delta("RMBS_1", "5Y", 15_000.0);
        sens.add_credit_non_qualifying_delta("RMBS_2", "5Y", -4_000.0);
        sens.add_credit_non_qualifying_vega("RMBS_1", "5Y", 3_000.0);
        sens.add_equity_delta("AAPL", 100_000.0);
        sens.add_equity_delta("MSFT", -70_000.0);
        sens.add_equity_vega("AAPL", 40_000.0);
        sens.add_fx_delta(Currency::EUR, 400_000.0);
        sens.add_fx_delta(Currency::BRL, -150_000.0);
        sens.add_fx_vega(Currency::EUR, Currency::USD, 90_000.0);
        sens.add_fx_vega(Currency::USD, Currency::JPY, -35_000.0);
        sens.add_commodity_delta("2", 80_000.0);
        sens.add_commodity_delta("12", -30_000.0);
        sens.add_commodity_vega("2", 20_000.0);
        sens.add_curvature(SimmCurvatureSensitivity {
            risk_class: SimmRiskClass::InterestRate,
            bucket: "USD".into(),
            factor: "OIS".into(),
            risk_tenor: Some("5Y".into()),
            expiry_tenor: "2W".into(),
            volatility_weighted_vega: 1000.0,
        });
        sens.add_curvature(SimmCurvatureSensitivity {
            risk_class: SimmRiskClass::Equity,
            bucket: "residual".into(),
            factor: "ACME".into(),
            risk_tenor: None,
            expiry_tenor: "2W".into(),
            volatility_weighted_vega: 500.0,
        });
        sens
    }

    // SIMM detail spans factors below one and USD hundreds of billions.
    // 1e-9 relative accommodates binary64 aggregation and Money conversion.
    fn check_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0),
            "{actual} vs {expected}"
        );
    }

    #[test]
    fn simm_detail_matches_independent_v26_worksheet() {
        let calc = SimmCalculator::new(SimmVersion::V2_6)
            .expect("registry should load")
            .with_mpor(20)
            .expect("positive mpor");
        assert!(
            SimmCalculator::new(SimmVersion::V2_6)
                .expect("registry should load")
                .with_mpor(0)
                .is_err()
        );
        let sens = detail_fixture();
        let as_of = Date::from_calendar_date(2025, time::Month::January, 15).expect("date");
        let result = calc
            .calculate_from_sensitivities(&sens, Currency::USD, as_of)
            .expect("SIMM");
        let detail = result.simm_detail.as_ref().expect("SIMM detail");

        // Independent worksheet and methodology notes in tests/fixtures/simm_v26_provenance.md.
        #[derive(serde::Deserialize)]
        struct Worksheet {
            detail: crate::calculators::traits::SimmDetail,
            breakdown: std::collections::BTreeMap<String, f64>,
            amount: f64,
        }
        let reference: Worksheet = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/simm_v26_detail.json"
        ))
        .expect("v2.6 worksheet");
        check_close(result.amount.amount(), reference.amount);
        assert_eq!(result.breakdown.len(), 14);
        assert_eq!(reference.breakdown.len(), 14);
        for (key, expected) in &reference.breakdown {
            check_close(result.breakdown[key].amount(), *expected);
        }
        let target = reference.detail;
        check_close(detail.mpor_scale, target.mpor_scale);
        assert_eq!(detail.risk_class_margins.len(), 6);
        assert_eq!(target.risk_class_margins.len(), 6);
        for (class, expected) in &target.risk_class_margins {
            check_close(detail.risk_class_margins[class], *expected);
        }
        assert_eq!(detail.components.len(), 14);
        assert_eq!(target.components.len(), 14);
        for expected in &target.components {
            let c = detail
                .components
                .iter()
                .find(|c| c.component == expected.component)
                .expect("required component");
            assert_eq!(c.risk_class, expected.risk_class);
            check_close(c.margin, expected.margin);
            check_close(
                c.historical_volatility_ratio,
                expected.historical_volatility_ratio,
            );
            assert_eq!(c.buckets.len(), expected.buckets.len());
            for b in &expected.buckets {
                let actual = c
                    .buckets
                    .iter()
                    .find(|x| x.bucket == b.bucket)
                    .expect("required bucket");
                check_close(actual.k, b.k);
                check_close(actual.signed_sum, b.signed_sum);
                assert_eq!(
                    actual.weighted_sensitivities.len(),
                    b.weighted_sensitivities.len()
                );
                for e in &b.weighted_sensitivities {
                    let row = actual
                        .weighted_sensitivities
                        .iter()
                        .find(|x| x.risk_factor == e.risk_factor && x.tenor == e.tenor)
                        .expect("required factor and tenor");
                    check_close(row.sensitivity, e.sensitivity);
                    check_close(row.risk_weight, e.risk_weight);
                    check_close(row.concentration_factor, e.concentration_factor);
                    check_close(row.weighted_sensitivity, e.weighted_sensitivity);
                }
            }
        }
        let cq = detail
            .components
            .iter()
            .find(|x| x.component == "Credit_Qualifying_Delta")
            .expect("CQ");
        assert_eq!(
            cq.buckets
                .iter()
                .map(|b| b.bucket.as_str())
                .collect::<Vec<_>>(),
            ["sovereign", "financial", "residual"]
        );

        // The detail survives the wire and is absent for other methodologies.
        let json = serde_json::to_string(&result).expect("serialize");
        let back: ImResult = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(
            back.simm_detail.map(|d| d.components.len()),
            Some(detail.components.len())
        );
        let schedule = ImResult::simple(result.amount, ImMethodology::Schedule, as_of, 10);
        assert!(schedule.simm_detail.is_none());
        assert!(
            !serde_json::to_string(&schedule)
                .expect("serialize")
                .contains("simm_detail")
        );
    }

    #[test]
    fn b8_zero_cq_concentration_threshold_returns_err_without_clamp_panic() {
        let mut calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry");
        calc.params
            .cq_concentration_thresholds
            .insert(SimmCreditSector::Financial, 0.0);

        // Nonzero net issuer previously triggered a runtime panic inside clamp(-k, k).
        let mut nonzero = SimmSensitivities::new(Currency::USD);
        nonzero.add_credit_qualifying_delta(SimmCreditSector::Financial, "BANK_A", "5Y", 100.0);
        assert!(
            calc.calculate_from_sensitivities(&nonzero, Currency::USD, test_date())
                .is_err()
        );

        // Zero-net issuer previously masked 0.0 / 0.0 -> NaN.max(1.0) = 1.0.
        let mut zero_net = SimmSensitivities::new(Currency::USD);
        zero_net.add_credit_qualifying_delta(SimmCreditSector::Financial, "BANK_A", "5Y", 100.0);
        zero_net.add_credit_qualifying_delta(SimmCreditSector::Financial, "BANK_A", "10Y", -100.0);
        assert!(
            calc.calculate_from_sensitivities(&zero_net, Currency::USD, test_date())
                .is_err()
        );
    }

    #[test]
    fn b8_negative_ir_inter_currency_correlation_enforces_effective_matrix_psd() {
        let mut calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry");
        calc.params.ir_inter_currency_correlation = -0.75;

        // Two equally concentrated regular currencies (USD & EUR 5Y DV01 = 100, weight = 60 -> ws = 6000):
        // effective matrix [[1, -0.75], [-0.75, 1]] is PSD (eigenvalues 1.75, 0.25),
        // analytic IM = 6000 * sqrt(2 + 2*(-0.75)) = 6000 * sqrt(0.5) = 4242.640687119285.
        let mut two_currencies = SimmSensitivities::new(Currency::USD);
        two_currencies.add_ir_delta(Currency::USD, "5Y", 100.0);
        two_currencies.add_ir_delta(Currency::EUR, "5Y", 100.0);
        let res = calc
            .calculate_from_sensitivities(&two_currencies, Currency::USD, test_date())
            .expect("2-currency negative correlation is PSD");
        assert!(
            (res.amount.amount() - 4242.640687119285).abs() < 1e-9,
            "expected 4242.640687119285, got {}",
            res.amount.amount()
        );

        // Three equally concentrated regular currencies: variance factor 3 + 6*(-0.75) = -1.5 < 0 (non-PSD).
        let mut three_currencies = two_currencies;
        three_currencies.add_ir_delta(Currency::GBP, "5Y", 100.0);
        let err = calc
            .calculate_from_sensitivities(&three_currencies, Currency::USD, test_date())
            .expect_err("non-PSD 3-currency effective IR matrix must return Validation error");
        assert!(
            err.to_string().contains("positive semi-definite"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn b8_detail_collector_and_clamp_signed_sum_reject_invalid_values() {
        use super::super::params::{DetailCollector, clamp_signed_sum};

        let mut collector = DetailCollector::new(Currency::USD);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            assert!(
                collector
                    .record("IR_Delta", SimmRiskClass::InterestRate, 1.0, bad)
                    .is_err(),
                "DetailCollector::record must reject {bad}"
            );
        }

        assert!(clamp_signed_sum(10.0, f64::NAN).is_err());
        assert!(clamp_signed_sum(10.0, -1.0).is_err());
        assert!(clamp_signed_sum(10.0, f64::INFINITY).is_err());
        assert!(clamp_signed_sum(f64::NAN, 10.0).is_err());
        assert!(clamp_signed_sum(f64::INFINITY, 10.0).is_err());
        assert_eq!(clamp_signed_sum(15.0, 10.0).expect("valid clamp"), 10.0);
        assert_eq!(clamp_signed_sum(-15.0, 10.0).expect("valid clamp"), -10.0);
    }

    #[test]
    fn h15_missing_simm_params_and_oob_indices_return_err_without_panic() {
        let base = SimmCalculator::new(SimmVersion::V2_6).expect("registry");

        // OOB index on IrTenorCorrelationMatrix
        assert!(base.ir_corr_matrix.correlation(999, 0).is_err());
        assert!(base.ir_corr_matrix.correlation(0, 999).is_err());
        assert!(base.ir_tenor_norm(&[(999, 100.0)]).is_err());

        // Missing IR concentration threshold & weight
        let mut c = base.clone();
        c.params
            .ir_delta_concentration_thresholds
            .remove("regular_well_traded");
        let mut s = SimmSensitivities::new(Currency::USD);
        s.add_ir_delta(Currency::USD, "5Y", 100.0);
        assert!(
            c.calculate_from_sensitivities(&s, Currency::USD, test_date())
                .is_err()
        );

        let mut c = base.clone();
        c.params.ir_delta_weights.remove("5Y");
        assert!(
            c.calculate_from_sensitivities(&s, Currency::USD, test_date())
                .is_err()
        );

        // Missing CQ threshold & weight
        let mut c = base.clone();
        c.params
            .cq_concentration_thresholds
            .remove(&SimmCreditSector::Financial);
        let mut cq = SimmSensitivities::new(Currency::USD);
        cq.add_credit_qualifying_delta(SimmCreditSector::Financial, "BANK", "5Y", 100.0);
        assert!(
            c.calculate_from_sensitivities(&cq, Currency::USD, test_date())
                .is_err()
        );

        let mut c = base.clone();
        c.params
            .cq_bucket_weights
            .remove(&SimmCreditSector::Financial);
        assert!(
            c.calculate_from_sensitivities(&cq, Currency::USD, test_date())
                .is_err()
        );

        // Missing FX delta & vega thresholds
        let mut c = base.clone();
        c.params.fx_delta_concentration_thresholds.remove("1");
        let mut fx = SimmSensitivities::new(Currency::USD);
        fx.add_fx_delta(Currency::EUR, 100.0);
        assert!(
            c.calculate_from_sensitivities(&fx, Currency::USD, test_date())
                .is_err()
        );

        let mut c = base.clone();
        c.params.fx_vega_concentration_thresholds.remove("1_1");
        let mut fxv = SimmSensitivities::new(Currency::USD);
        fxv.add_fx_vega(Currency::EUR, Currency::USD, 100.0);
        assert!(
            c.calculate_from_sensitivities(&fxv, Currency::USD, test_date())
                .is_err()
        );

        // Missing commodity weights / thresholds / intra-bucket correlation
        let mut c = base.clone();
        c.params.commodity_bucket_weights.remove("2");
        let mut comm = SimmSensitivities::new(Currency::USD);
        comm.add_commodity_delta("2", 100.0);
        assert!(
            c.calculate_from_sensitivities(&comm, Currency::USD, test_date())
                .is_err()
        );

        let mut c = base.clone();
        c.params.commodity_intra_bucket_correlations.remove("2");
        let mut comm_curv = SimmSensitivities::new(Currency::USD);
        comm_curv.add_curvature(SimmCurvatureSensitivity {
            risk_class: SimmRiskClass::Commodity,
            bucket: "2".into(),
            factor: "WTI".into(),
            risk_tenor: None,
            expiry_tenor: "1Y".into(),
            volatility_weighted_vega: 100.0,
        });
        comm_curv.add_curvature(SimmCurvatureSensitivity {
            risk_class: SimmRiskClass::Commodity,
            bucket: "2".into(),
            factor: "BRENT".into(),
            risk_tenor: None,
            expiry_tenor: "1Y".into(),
            volatility_weighted_vega: 100.0,
        });
        assert!(
            c.calculate_from_sensitivities(&comm_curv, Currency::USD, test_date())
                .is_err()
        );

        // Missing CNQ & equity vega thresholds
        let mut c = base.clone();
        c.params
            .concentration_thresholds
            .remove(&SimmRiskClass::CreditNonQualifying);
        let mut cnq = SimmSensitivities::new(Currency::USD);
        cnq.add_credit_non_qualifying_delta("RMBS", "5Y", 100.0);
        assert!(
            c.calculate_from_sensitivities(&cnq, Currency::USD, test_date())
                .is_err()
        );

        let mut c = base.clone();
        c.params
            .vega_concentration_thresholds
            .remove(&SimmRiskClass::Equity);
        let mut eqv = SimmSensitivities::new(Currency::USD);
        eqv.add_equity_vega("SPX", 100.0);
        assert!(
            c.calculate_from_sensitivities(&eqv, Currency::USD, test_date())
                .is_err()
        );

        // Missing risk-class correlation
        let mut c = base.clone();
        c.params.risk_class_correlations.clear();
        let mut two_rc = SimmSensitivities::new(Currency::USD);
        two_rc.add_ir_delta(Currency::USD, "5Y", 100.0);
        two_rc.add_equity_delta("SPX", 100.0);
        assert!(
            c.calculate_from_sensitivities(&two_rc, Currency::USD, test_date())
                .is_err()
        );

        // Missing IR tenor correlation in curvature
        let mut c = base;
        c.params.ir_tenor_correlations.clear();
        let mut ir_curv = SimmSensitivities::new(Currency::USD);
        ir_curv.add_curvature(SimmCurvatureSensitivity {
            risk_class: SimmRiskClass::InterestRate,
            bucket: "USD".into(),
            factor: "OIS".into(),
            risk_tenor: Some("5Y".into()),
            expiry_tenor: "1Y".into(),
            volatility_weighted_vega: 100.0,
        });
        ir_curv.add_curvature(SimmCurvatureSensitivity {
            risk_class: SimmRiskClass::InterestRate,
            bucket: "USD".into(),
            factor: "OIS".into(),
            risk_tenor: Some("10Y".into()),
            expiry_tenor: "1Y".into(),
            volatility_weighted_vega: 100.0,
        });
        assert!(
            c.calculate_from_sensitivities(&ir_curv, Currency::USD, test_date())
                .is_err()
        );
    }

    #[test]
    fn m1_fx_vega_correlation_overlay_controls_fx_vega_and_curvature_independently_of_delta() {
        let make_overlay_calc = |fx_vega_rho: f64, fx_delta_rho: f64| {
            let mut simm_section: serde_json::Value =
                serde_json::from_str(include_str!("../../../../data/margin/simm.v1.json"))
                    .expect("embedded simm.v1.json parses");
            simm_section["entries"][0]["record"]["fx_vega_correlation"] =
                serde_json::json!(fx_vega_rho);
            simm_section["entries"][0]["record"]["fx_intra_bucket_correlation"] =
                serde_json::json!(fx_delta_rho);
            let mut cfg = finstack_quant_core::config::FinstackConfig::default();
            cfg.extensions
                .insert(
                    "margin.registry.v1".to_string(),
                    serde_json::json!({ "simm": simm_section }),
                )
                .expect("insert margin registry overlay");
            SimmCalculator::from_finstack_config(SimmVersion::V2_6, &cfg)
        };

        // FX vega fixture: EUR/USD = +100k, USD/JPY = +100k (HVR=0.57, VRW=0.48, cf=1 -> ws=27_360 each).
        let mut vega_sens = SimmSensitivities::new(Currency::USD);
        vega_sens.add_fx_vega(Currency::EUR, Currency::USD, 100_000.0);
        vega_sens.add_fx_vega(Currency::USD, Currency::JPY, 100_000.0);

        for (label, rho, expected) in [
            ("default 0.50", 0.50, 47_388.910_095_084_47),
            ("overlay 0.80", 0.80, 51_911.950_069_324_106),
            ("overlay 0.00", 0.00, 38_692.883_066_527_87),
            ("overlay -0.75 (2-pair PSD)", -0.75, 19_346.441_533_263_933),
        ] {
            let calc = make_overlay_calc(rho, 0.50).expect(label);
            let res = calc
                .calculate_from_sensitivities(&vega_sens, Currency::USD, test_date())
                .expect(label);
            assert!(
                (res.amount.amount() - expected).abs() < 1e-6,
                "FX vega ({label}): expected {expected}, got {}",
                res.amount.amount()
            );
        }

        // Negative correlation -0.75 on 3 equally concentrated FX pairs is non-PSD -> rejected.
        let mut three_pairs = vega_sens.clone();
        three_pairs.add_fx_vega(Currency::GBP, Currency::USD, 100_000.0);
        let neg_calc = make_overlay_calc(-0.75, 0.50).expect("valid scalar -0.75");
        let psd_err = neg_calc
            .calculate_from_sensitivities(&three_pairs, Currency::USD, test_date())
            .expect_err("non-PSD 3-pair FX vega matrix must be rejected");
        assert!(
            psd_err.to_string().contains("positive semi-definite"),
            "expected PSD error, got {psd_err}"
        );

        // FX curvature fixture: EUR/USD 2W +1000, USD/JPY 2W +1000 (SF(2W)=0.5 -> cvr=500 each).
        let mut curv_sens = SimmSensitivities::new(Currency::USD);
        curv_sens.add_curvature(SimmCurvatureSensitivity {
            risk_class: SimmRiskClass::Fx,
            bucket: "fx".to_string(),
            factor: "EUR/USD".to_string(),
            risk_tenor: None,
            expiry_tenor: "2W".to_string(),
            volatility_weighted_vega: 1_000.0,
        });
        curv_sens.add_curvature(SimmCurvatureSensitivity {
            risk_class: SimmRiskClass::Fx,
            bucket: "fx".to_string(),
            factor: "USD/JPY".to_string(),
            risk_tenor: None,
            expiry_tenor: "2W".to_string(),
            volatility_weighted_vega: 1_000.0,
        });

        for (label, rho, expected) in [
            ("default 0.50", 0.50, 5_454.776_909_692_029),
            ("overlay 0.80", 0.80, 6_102.615_893_582_854),
            ("overlay 0.00", 0.00, 4_984.473_597_867_128),
        ] {
            let calc = make_overlay_calc(rho, 0.50).expect(label);
            let res = calc
                .calculate_from_sensitivities(&curv_sens, Currency::USD, test_date())
                .expect(label);
            assert!(
                (res.amount.amount() - expected).abs() < 1e-6,
                "FX curvature ({label}): expected {expected}, got {}",
                res.amount.amount()
            );
        }

        // Anti-aliasing / decoupling: changing fx_vega_correlation leaves FX_Delta untouched,
        // and changing fx_intra_bucket_correlation leaves FX_Vega and FX_Curvature untouched.
        let mut delta_sens = SimmSensitivities::new(Currency::USD);
        delta_sens.add_fx_delta(Currency::EUR, 100.0);
        delta_sens.add_fx_delta(Currency::JPY, -100.0);

        let vega_bump = make_overlay_calc(0.80, 0.50).expect("vega overlay");
        let delta_with_vega_bump = vega_bump
            .calculate_from_sensitivities(&delta_sens, Currency::USD, test_date())
            .expect("FX delta");
        assert!(
            (delta_with_vega_bump.amount.amount() - 740.0).abs() < 1e-8,
            "FX delta must remain 740.0 when only fx_vega_correlation changes, got {}",
            delta_with_vega_bump.amount.amount()
        );

        let delta_bump = make_overlay_calc(0.50, 0.20).expect("delta overlay");
        let delta_changed = delta_bump
            .calculate_from_sensitivities(&delta_sens, Currency::USD, test_date())
            .expect("FX delta bumped");
        assert!(
            (delta_changed.amount.amount() - 936.034_187_409_840_2).abs() < 1e-6,
            "FX delta should change to 936.0341874..., got {}",
            delta_changed.amount.amount()
        );
        let vega_unchanged = delta_bump
            .calculate_from_sensitivities(&vega_sens, Currency::USD, test_date())
            .expect("FX vega unchanged");
        assert!(
            (vega_unchanged.amount.amount() - 47_388.910_095_084_47).abs() < 1e-6,
            "FX vega must remain 47388.910... when only fx_intra_bucket_correlation changes, got {}",
            vega_unchanged.amount.amount()
        );
        let curv_unchanged = delta_bump
            .calculate_from_sensitivities(&curv_sens, Currency::USD, test_date())
            .expect("FX curvature unchanged");
        assert!(
            (curv_unchanged.amount.amount() - 5_454.776_909_692_029).abs() < 1e-6,
            "FX curvature must remain 5454.776... when only fx_intra_bucket_correlation changes, got {}",
            curv_unchanged.amount.amount()
        );

        // Out-of-range overlay values are rejected at construction time.
        for bad in [1.5, -1.5] {
            let err = make_overlay_calc(bad, 0.50)
                .expect_err("out-of-range fx_vega_correlation overlay must fail");
            assert!(
                err.to_string().contains("fx_vega_correlation"),
                "expected fx_vega_correlation error for {bad}: {err}"
            );
        }
    }
}

/// Independent transcription of historical ISDA SIMM v2.6 tables.
///
/// Source: https://www.isda.org/a/b4ugE/ISDA-SIMM_v2.6_PUBLIC.pdf
/// PDF SHA256 57e9d2e9e080e27abc92197923b019e40eb2fe60d9c82ce2a0f8238b7c4bf8e0.
/// Reread 2026-09-09. Provenance: tests/fixtures/simm_v26_provenance.md.
mod simm_schedule_parity_tests {
    use super::{SimmCalculator, SimmVersion};
    use crate::types::{SIMM_TENORS, SimmRiskClass};

    #[test]
    fn published_ir_weights_and_correlations() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("registry");
        let p = &calc.params;
        // D.1 tables 1-3, printed page 14.
        for (table, expected) in [
            (
                &p.ir_delta_weights,
                [109., 105., 90., 71., 66., 66., 64., 60., 60., 61., 61., 67.],
            ),
            (
                &p.ir_delta_weights_low,
                [15., 18., 9., 11., 13., 15., 19., 23., 23., 22., 22., 23.],
            ),
            (
                &p.ir_delta_weights_high,
                [
                    163., 109., 87., 89., 102., 96., 101., 97., 97., 102., 106., 101.,
                ],
            ),
        ] {
            assert_eq!(table.len(), 12);
            for (tenor, weight) in SIMM_TENORS.iter().zip(expected) {
                assert_eq!(table[*tenor], weight);
            }
        }
        // D.2 paragraph 36, printed pages 14-15, strict upper triangle in tenor order.
        let rows: &[&[f64]] = &[
            &[
                0.77, 0.67, 0.59, 0.48, 0.39, 0.34, 0.3, 0.25, 0.23, 0.21, 0.2,
            ],
            &[0.84, 0.74, 0.56, 0.43, 0.36, 0.31, 0.26, 0.21, 0.19, 0.19],
            &[0.88, 0.69, 0.55, 0.47, 0.4, 0.34, 0.27, 0.25, 0.25],
            &[0.86, 0.73, 0.65, 0.57, 0.49, 0.4, 0.38, 0.37],
            &[0.94, 0.87, 0.79, 0.68, 0.6, 0.57, 0.55],
            &[0.96, 0.91, 0.8, 0.74, 0.7, 0.69],
            &[0.97, 0.88, 0.81, 0.77, 0.76],
            &[0.95, 0.9, 0.86, 0.85],
            &[0.97, 0.94, 0.94],
            &[0.98, 0.97],
            &[0.99],
        ];
        assert_eq!(p.ir_tenor_correlations.len(), 66);
        for (i, row) in rows.iter().enumerate() {
            for (offset, rho) in row.iter().enumerate() {
                let a = SIMM_TENORS[i].to_owned();
                let b = SIMM_TENORS[i + offset + 1].to_owned();
                let actual = p
                    .ir_tenor_correlations
                    .get(&(a.clone(), b.clone()))
                    .or_else(|| p.ir_tenor_correlations.get(&(b, a)))
                    .expect("pair");
                assert_eq!(*actual, *rho);
            }
        }
        assert_eq!(p.ir_inter_currency_correlation, 0.32);
        assert_eq!(p.ir_subcurve_correlation, 0.993);
        assert_eq!(p.ir_historical_volatility_ratio, 0.47);
        assert_eq!(p.ir_vega_weight, 0.23);
    }

    #[test]
    fn published_non_ir_weights_and_historical_ratios() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("embedded registry");
        let p = &calc.params;
        // E through I: selected supported residual classes and every commodity bucket.
        assert_eq!(p.cnq_delta_weight, 1300.0);
        assert_eq!(p.equity_delta_weight, 50.0);
        assert_eq!(p.fx_delta_weight, 7.4);
        assert_eq!(p.fx_high_delta_weight, 14.7);
        assert_eq!(p.cq_vega_weight, 0.76);
        assert_eq!(p.cnq_vega_weight, 0.76);
        assert_eq!(p.equity_vega_weight, 0.45);
        assert_eq!(p.fx_vega_weight, 0.48);
        assert_eq!(p.commodity_vega_weight, 0.55);
        assert_eq!(p.equity_historical_volatility_ratio, 0.60);
        assert_eq!(p.fx_historical_volatility_ratio, 0.57);
        assert_eq!(p.commodity_historical_volatility_ratio, 0.74);
        assert_eq!(p.cq_same_issuer_correlation, 0.93);
        assert_eq!(p.cq_intra_bucket_correlation, 0.46);
        assert_eq!(p.credit_residual_correlation, 0.50);
        assert_eq!(p.fx_intra_bucket_correlation, 0.50);
        assert_eq!(p.fx_regular_high_correlation, 0.25);
        assert_eq!(p.fx_high_high_correlation, -0.05);
        assert_eq!(p.fx_vega_correlation, 0.50);
        let weights = [
            48., 29., 33., 25., 35., 30., 60., 52., 68., 63., 21., 21., 15., 16., 13., 68., 17.,
        ];
        let correlations = [
            0.83, 0.97, 0.93, 0.97, 0.98, 0.9, 0.98, 0.49, 0.8, 0.46, 0.58, 0.53, 0.62, 0.16, 0.18,
            0.0, 0.38,
        ];
        for i in 0..17 {
            let key = (i + 1).to_string();
            assert_eq!(p.commodity_bucket_weights[&key], weights[i]);
            assert_eq!(p.commodity_intra_bucket_correlations[&key], correlations[i]);
        }
    }

    #[test]
    fn published_raw_concentration_thresholds() {
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("embedded registry");
        let p = &calc.params;
        // J pp26-28, transcribed as absolute USD (per bp or percent for delta).
        for (key, delta, vega) in [
            ("high", 30_000_000.0, 74_000_000.0),
            ("regular_well_traded", 330_000_000.0, 4_900_000_000.0),
            ("regular_less_traded", 130_000_000.0, 520_000_000.0),
            ("low", 61_000_000.0, 970_000_000.0),
        ] {
            assert_eq!(p.ir_delta_concentration_thresholds[key], delta);
            assert_eq!(p.ir_vega_concentration_thresholds[key], vega);
        }
        for (key, threshold) in [
            ("1", 3_300_000_000.0),
            ("2", 880_000_000.0),
            ("3", 170_000_000.0),
        ] {
            assert_eq!(p.fx_delta_concentration_thresholds[key], threshold);
        }
        for (key, threshold) in [
            ("1_1", 2_800_000_000.0),
            ("1_2", 1_400_000_000.0),
            ("1_3", 590_000_000.0),
            ("2_2", 520_000_000.0),
            ("2_3", 340_000_000.0),
            ("3_3", 210_000_000.0),
        ] {
            assert_eq!(p.fx_vega_concentration_thresholds[key], threshold);
        }
        let delta = [
            310_000_000.0,
            2_100_000_000.0,
            1_700_000_000.0,
            1_700_000_000.0,
            1_700_000_000.0,
            2_800_000_000.0,
            2_800_000_000.0,
            2_700_000_000.0,
            2_700_000_000.0,
            52_000_000.0,
            530_000_000.0,
            1_300_000_000.0,
            100_000_000.0,
            100_000_000.0,
            100_000_000.0,
            52_000_000.0,
            4_000_000_000.0,
        ];
        let vega = [
            390_000_000.0,
            2_900_000_000.0,
            310_000_000.0,
            310_000_000.0,
            310_000_000.0,
            6_300_000_000.0,
            6_300_000_000.0,
            1_200_000_000.0,
            1_200_000_000.0,
            120_000_000.0,
            390_000_000.0,
            1_300_000_000.0,
            590_000_000.0,
            590_000_000.0,
            590_000_000.0,
            69_000_000.0,
            69_000_000.0,
        ];
        for i in 0..17 {
            let key = (i + 1).to_string();
            assert_eq!(p.commodity_delta_concentration_thresholds[&key], delta[i]);
            assert_eq!(p.commodity_vega_concentration_thresholds[&key], vega[i]);
        }
        for (class, delta, vega) in [
            (SimmRiskClass::Equity, 370_000.0, 39_000_000.0),
            (SimmRiskClass::CreditNonQualifying, 500_000.0, 70_000_000.0),
        ] {
            assert_eq!(p.concentration_thresholds[&class], delta);
            assert_eq!(p.vega_concentration_thresholds[&class], vega);
        }
        assert_eq!(
            p.vega_concentration_thresholds[&SimmRiskClass::CreditQualifying],
            360e6
        );
    }

    #[test]
    fn published_cross_risk_class_correlations() {
        use SimmRiskClass::*;
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("embedded registry");
        let p = &calc.params;
        let classes = [
            InterestRate,
            CreditQualifying,
            CreditNonQualifying,
            Equity,
            Commodity,
            Fx,
        ];
        let rows: &[&[f64]] = &[
            &[0.04, 0.04, 0.07, 0.37, 0.14],
            &[0.54, 0.7, 0.27, 0.37],
            &[0.46, 0.24, 0.15],
            &[0.35, 0.39],
            &[0.35],
        ];
        for (i, row) in rows.iter().enumerate() {
            for (j, rho) in row.iter().enumerate() {
                let a = classes[i];
                let b = classes[i + j + 1];
                assert_eq!(
                    *p.risk_class_correlations
                        .get(&(a, b))
                        .or_else(|| p.risk_class_correlations.get(&(b, a)))
                        .expect("pair"),
                    *rho
                );
            }
        }
    }

    #[test]
    fn ir_subcurve_correlation_preserves_basis_risk_per_simm_v26() {
        use crate::types::SimmSensitivities;
        use finstack_quant_core::currency::Currency;
        // ISDA SIMM v2.6 D.2: USD 5Y RW = 60, ir_subcurve_correlation = 0.993,
        // net sensitivity = 0 => concentration factor CR = 1.
        // +100 on USD-OIS 5Y and -100 on USD-SOFR-3M 5Y:
        // K = 60 * 100 * sqrt(2 * (1 - 0.993)) = 6000 * sqrt(0.014) = 709.9295739719539
        let calc = SimmCalculator::new(SimmVersion::V2_6).expect("embedded registry");
        let mut sens = SimmSensitivities::new(Currency::USD);
        sens.add_ir_subcurve_delta(Currency::USD, "USD-OIS", "5Y", 100.0);
        sens.add_ir_subcurve_delta(Currency::USD, "USD-SOFR-3M", "5Y", -100.0);
        let result = calc
            .calculate_from_sensitivities(&sens, Currency::USD, time::macros::date!(2024 - 01 - 01))
            .expect("subcurve SIMM");
        assert!(
            (result.amount.amount() - 709.929_573_971_953_9).abs() < 0.01,
            "expected basis-risk margin ~709.93 USD, got {}",
            result.amount.amount()
        );
        // Mixing legacy unspecified ir_delta and explicit ir_subcurve_delta for
        // the same currency must be rejected.
        let mut mixed = sens.clone();
        mixed.add_ir_delta(Currency::USD, "5Y", 50.0);
        assert!(mixed.validate().is_err());
    }

    #[test]
    fn credit_identity_preserves_seniority_currency_and_index_series() {
        use crate::types::{SimmCreditIdentity, SimmCreditSector, SimmSensitivities};
        use finstack_quant_core::currency::Currency;
        let mut sens = SimmSensitivities::new(Currency::USD);
        let senior = SimmCreditIdentity::single_name("ACME", "senior_unsecured", Currency::USD);
        let sub = SimmCreditIdentity::single_name("ACME", "subordinated", Currency::USD);
        let cdx_41 = SimmCreditIdentity::index("CDX.NA.IG", "index", Currency::USD, 41, 1);
        let cdx_42 = SimmCreditIdentity::index("CDX.NA.IG", "index", Currency::USD, 42, 1);
        sens.add_credit_qualifying_identified_delta(
            SimmCreditSector::Financial,
            senior.clone(),
            "5Y",
            100.0,
        );
        sens.add_credit_qualifying_identified_delta(
            SimmCreditSector::Financial,
            sub.clone(),
            "5Y",
            -100.0,
        );
        sens.add_credit_qualifying_identified_delta(
            SimmCreditSector::Financial,
            cdx_41.clone(),
            "5Y",
            50.0,
        );
        sens.add_credit_qualifying_identified_delta(
            SimmCreditSector::Financial,
            cdx_42.clone(),
            "5Y",
            -50.0,
        );
        sens.validate().expect("valid identified credit");
        let round_tripped =
            SimmSensitivities::from_json(&sens.to_json().expect("serialize")).expect("deserialize");
        assert_eq!(round_tripped.credit_qualifying_identified_delta.len(), 4);
        assert_eq!(
            round_tripped.credit_qualifying_identified_delta
                [&(SimmCreditSector::Financial, senior, "5Y".into())],
            100.0
        );
        assert_eq!(
            round_tripped.credit_qualifying_identified_delta
                [&(SimmCreditSector::Financial, sub, "5Y".into())],
            -100.0
        );
        assert_eq!(
            round_tripped.credit_qualifying_identified_delta
                [&(SimmCreditSector::Financial, cdx_41, "5Y".into())],
            50.0
        );
        assert_eq!(
            round_tripped.credit_qualifying_identified_delta
                [&(SimmCreditSector::Financial, cdx_42, "5Y".into())],
            -50.0
        );
    }
}
