//! SA-CCR engine for computing Exposure at Default.
//!
//! Implements BCBS 279 (March 2014, rev. April 2014):
//!   `EAD = alpha * (RC + PFE)`
//!   where alpha = 1.4

use super::maturity_factor::{maturity_factor_margined, maturity_factor_unmargined};
use super::pfe::pfe;
use super::replacement_cost::replacement_cost;
use super::types::{EadResult, SaCcrNettingSetConfig, SaCcrTrade};
use finstack_quant_core::Result;
use std::collections::BTreeMap;

/// SA-CCR engine for computing Exposure at Default.
///
/// All monetary inputs must use one consistent currency. The engine performs no
/// currency conversion.
#[derive(Debug)]
pub struct SaCcrEngine {
    /// Alpha multiplier (regulatory: 1.4, supervisory override possible).
    alpha: f64,
}

impl Default for SaCcrEngine {
    /// Regulatory alpha of 1.4.
    fn default() -> Self {
        Self { alpha: 1.4 }
    }
}

impl SaCcrEngine {
    /// Create an engine with a supervisory alpha override.
    ///
    /// # Arguments
    ///
    /// * `alpha` - EAD multiplier applied to `RC + PFE` (regulatory value
    ///   1.4). Must be finite and at least 1.0.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `alpha` is non-finite or below 1.0.
    pub fn with_alpha(alpha: f64) -> Result<Self> {
        if !alpha.is_finite() || alpha < 1.0 {
            return Err(finstack_quant_core::Error::Validation(
                "SA-CCR alpha must be finite and >= 1.0".into(),
            ));
        }
        Ok(Self { alpha })
    }

    /// Alpha multiplier applied to `RC + PFE` (1.4 unless overridden).
    #[must_use]
    pub fn alpha(&self) -> f64 {
        self.alpha
    }

    /// Compute EAD for a netting set.
    ///
    /// `EAD = alpha * (RC + PFE)` where `PFE = multiplier * AddOn_aggregate`.
    ///
    /// Each trade is validated via [`SaCcrTrade::validate`] before aggregation
    /// so that direction / supervisory-delta / option-type inconsistencies
    /// surface as a validation error rather than a silently reversed add-on
    /// contribution.
    ///
    /// # Arguments
    ///
    /// * `config` - Netting-set collateral, threshold, MTA, NICA, and MPOR terms.
    /// * `trades` - Derivative trades in the netting set.
    ///
    /// # Returns
    ///
    /// [`EadResult`] with replacement cost, PFE, multiplier, add-on breakdown,
    /// alpha, and a reporting maturity factor.
    ///
    /// # Errors
    ///
    /// Returns an error if any trade fails [`SaCcrTrade::validate`].
    ///
    /// # References
    ///
    /// - BCBS 279 SA-CCR: `docs/REFERENCES.md#bcbs-279-saccr`
    pub fn calculate_ead(
        &self,
        trades: &[SaCcrTrade],
        config: &SaCcrNettingSetConfig,
    ) -> Result<EadResult> {
        config.validate()?;
        for trade in trades {
            trade.validate()?;
        }
        let mut entities = BTreeMap::new();
        for trade in trades {
            let key = (trade.asset_class, trade.underlier.as_str());
            if let Some(previous) = entities.insert(key, trade.supervisory_category)
                && previous != trade.supervisory_category
            {
                return Err(finstack_quant_core::Error::Validation(
                    "SA-CCR entity has inconsistent supervisory categories".into(),
                ));
            }
        }
        let rc = replacement_cost(config, trades);
        let (mult, add_on_agg, add_on_by_class) = pfe(config, trades);
        let pfe_value = mult * add_on_agg;
        let mut ead = self.alpha * (rc + pfe_value);
        if config.is_margined {
            let mut unmargined = config.clone();
            unmargined.is_margined = false;
            let cap = self.calculate_ead(trades, &unmargined)?.ead;
            ead = ead.min(cap);
        }

        // `maturity_factor` on `EadResult` is a single summary number for
        // reporting. For margined sets it is the (per-trade shared)
        // MPOR MF. For unmargined sets the true per-trade MFs are
        // applied inside the add-on; this is a tenor-weighted average
        // for reporting only and is not used in the EAD arithmetic.
        let mf = if config.is_margined {
            maturity_factor_margined(config.mpor_days)
        } else if trades.is_empty() {
            maturity_factor_unmargined(10.0 / 250.0)
        } else {
            let avg_maturity: f64 = trades
                .iter()
                .map(|t| {
                    let days = (t.end_date - config.as_of).whole_days().max(0) as f64;
                    days / 365.0
                })
                .sum::<f64>()
                / trades.len() as f64;
            maturity_factor_unmargined(avg_maturity)
        };

        Ok(EadResult {
            ead,
            rc,
            pfe: pfe_value,
            multiplier: mult,
            add_on_aggregate: add_on_agg,
            add_on_by_asset_class: add_on_by_class,
            alpha: self.alpha,
            maturity_factor: mf,
            meta: finstack_quant_core::config::results_meta(
                &finstack_quant_core::config::FinstackConfig::default(),
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regulatory::sa_ccr::types::*;
    use crate::types::NettingSetId;
    use finstack_quant_core::dates::Date;

    fn make_date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(
            year,
            time::Month::try_from(month).expect("valid month"),
            day,
        )
        .expect("valid date")
    }

    fn simple_ir_trade(trade_id: &str, notional: f64, direction: f64, mtm: f64) -> SaCcrTrade {
        SaCcrTrade {
            supervisory_category: None,
            option_maturity_date: None,
            trade_id: trade_id.to_string(),
            asset_class: SaCcrAssetClass::InterestRate,
            notional,
            start_date: make_date(2024, 1, 15),
            end_date: make_date(2029, 1, 15),
            underlier: "USD".to_string(),
            hedging_set: "USD-IR".to_string(),
            direction,
            supervisory_delta: direction,
            mtm,
            is_option: false,
            option_type: None,
        }
    }

    fn unmargined_config(collateral: f64) -> SaCcrNettingSetConfig {
        SaCcrNettingSetConfig::unmargined(
            NettingSetId::bilateral("BANK_A", "CSA-001"),
            collateral,
            make_date(2024, 1, 15),
        )
    }

    fn margined_config(
        collateral: f64,
        threshold: f64,
        mta: f64,
        nica: f64,
    ) -> SaCcrNettingSetConfig {
        SaCcrNettingSetConfig::margined(
            NettingSetId::bilateral("BANK_A", "CSA-001"),
            collateral,
            threshold,
            mta,
            nica,
            10,
            make_date(2024, 1, 15),
        )
    }

    // Constructor tests

    #[test]
    fn builder_custom_alpha() {
        let engine = SaCcrEngine::with_alpha(1.5).expect("custom alpha");
        assert!((engine.alpha - 1.5).abs() < 1e-10);
    }

    #[test]
    fn builder_rejects_low_alpha() {
        let err = SaCcrEngine::with_alpha(0.9).expect_err("low alpha");
        assert!(err.to_string().contains("alpha"));
    }

    #[test]
    fn builder_rejects_non_finite_alpha() {
        assert!(SaCcrEngine::with_alpha(f64::NAN).is_err());
        assert!(SaCcrEngine::with_alpha(f64::INFINITY).is_err());
    }

    #[test]
    fn calculate_rejects_invalid_margin_configuration() {
        let engine = SaCcrEngine::default();
        let mut config = margined_config(0.0, 0.0, 0.0, 0.0);
        config.mpor_days = 0;
        assert!(engine.calculate_ead(&[], &config).is_err());
        config.mpor_days = 10;
        config.mta = f64::NAN;
        assert!(engine.calculate_ead(&[], &config).is_err());
    }

    // Empty netting set

    #[test]
    fn empty_netting_set_zero_ead() {
        let engine = SaCcrEngine::default();
        let config = unmargined_config(0.0);
        let result = engine.calculate_ead(&[], &config).expect("calculate");
        assert!(
            result.ead.abs() < 1e-10,
            "empty netting set: EAD = {}",
            result.ead
        );
        assert!(result.rc.abs() < 1e-10);
    }

    // Replacement cost: unmargined

    #[test]
    fn rc_unmargined_over_collateralized() {
        let engine = SaCcrEngine::default();
        let config = unmargined_config(5_000_000.0);
        let trade = simple_ir_trade("T1", 100_000_000.0, 1.0, 2_500_000.0);
        let result = engine.calculate_ead(&[trade], &config).expect("calculate");
        // RC = max(2.5M - 5M, 0) = 0.
        assert!(
            result.rc.abs() < 1e-10,
            "RC over-collateralized: expected 0, got {}",
            result.rc
        );
    }

    // Replacement cost: margined

    #[test]
    fn rc_margined_uses_margin_terms() {
        let engine = SaCcrEngine::default();
        let config = margined_config(5_000_000.0, 0.0, 500_000.0, 1_000_000.0);
        let trade = simple_ir_trade("T1", 100_000_000.0, 1.0, 2_500_000.0);
        let result = engine.calculate_ead(&[trade], &config).expect("calculate");
        // RC_margined = max(V - (VM + NICA), TH + MTA - NICA, 0)
        //             = max(2.5M - (5M + 1M), 0 + 0.5M - 1M, 0)
        //             = max(-3.5M, -0.5M, 0) = 0.
        assert!(
            result.rc.abs() < 1e-10,
            "RC margined over-collateralized: expected 0, got {}",
            result.rc
        );
    }

    /// NICA must reduce the multiplier input `V - C` (C = VM + NICA).
    /// Previously the multiplier ignored NICA, so a netting set holding
    /// substantial independent collateral still reported PFE as if the
    /// independent amount had no offsetting effect.
    #[test]
    fn nica_reduces_pfe_multiplier() {
        let engine = SaCcrEngine::default();
        let trade = simple_ir_trade("T1", 100_000_000.0, 1.0, 2_500_000.0);

        let config_no_nica = margined_config(5_000_000.0, 0.0, 500_000.0, 0.0);
        let config_with_nica = margined_config(5_000_000.0, 0.0, 500_000.0, 3_000_000.0);

        let result_no = engine
            .calculate_ead(std::slice::from_ref(&trade), &config_no_nica)
            .expect("no NICA");
        let result_with = engine
            .calculate_ead(std::slice::from_ref(&trade), &config_with_nica)
            .expect("with NICA");

        // CRE52 and BCBS 279 para 149, ACT/365F 1,827 days, IR 0.5%, 10-day MPOR.
        // The fixed USD controls allow sub-microdollar roundoff in the exponential.
        assert_eq!(result_no.add_on_by_asset_class.len(), 1);
        assert!(
            (result_no.add_on_by_asset_class[&SaCcrAssetClass::InterestRate] - 664237.6733401209)
                .abs()
                < 1e-7,
            "result_no.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]: {}",
            result_no.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]
        );
        assert!(
            (result_no.add_on_aggregate - 664237.6733401209).abs() < 1e-7,
            "result_no.add_on_aggregate: {}",
            result_no.add_on_aggregate
        );
        assert!(
            (result_no.rc - 500000.0).abs() < 1e-7,
            "result_no.rc: {}",
            result_no.rc
        );
        assert!(
            (result_no.multiplier - 0.18104756893073187).abs() < 1e-12,
            "result_no.multiplier: {}",
            result_no.multiplier
        );
        assert!(
            (result_no.pfe - 120258.61595043451).abs() < 1e-7,
            "result_no.pfe: {}",
            result_no.pfe
        );
        assert!(
            (result_no.ead - 868362.0623306083).abs() < 1e-7,
            "result_no.ead: {}",
            result_no.ead
        );
        assert_eq!(result_with.add_on_by_asset_class.len(), 1);
        assert!(
            (result_with.add_on_by_asset_class[&SaCcrAssetClass::InterestRate] - 664237.6733401209)
                .abs()
                < 1e-7,
            "result_with.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]: {}",
            result_with.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]
        );
        assert!(
            (result_with.add_on_aggregate - 664237.6733401209).abs() < 1e-7,
            "result_with.add_on_aggregate: {}",
            result_with.add_on_aggregate
        );
        assert!(
            (result_with.rc - 0.0).abs() < 1e-7,
            "result_with.rc: {}",
            result_with.rc
        );
        assert!(
            (result_with.multiplier - 0.06216397180686073).abs() < 1e-12,
            "result_with.multiplier: {}",
            result_with.multiplier
        );
        assert!(
            (result_with.pfe - 41291.65199857004).abs() < 1e-7,
            "result_with.pfe: {}",
            result_with.pfe
        );
        assert!(
            (result_with.ead - 57808.312797998056).abs() < 1e-7,
            "result_with.ead: {}",
            result_with.ead
        );

        assert!(
            result_with.multiplier < result_no.multiplier,
            "NICA should not increase multiplier: no_nica={} with_nica={}",
            result_no.multiplier,
            result_with.multiplier,
        );
        assert!(
            result_with.pfe < result_no.pfe,
            "NICA should not increase PFE: no_nica={} with_nica={}",
            result_no.pfe,
            result_with.pfe,
        );
    }

    // PFE multiplier

    #[test]
    fn multiplier_at_floor_when_over_collateralized() {
        use crate::regulatory::sa_ccr::pfe::multiplier;
        // When V - C is very negative relative to AddOn, multiplier -> floor.
        let mult = multiplier(-1_000_000.0, 100_000.0);
        assert!(
            (mult - 0.054919978152067866).abs() < 1e-12,
            "mult: {}",
            mult
        );

        assert!(mult > 0.04, "multiplier should be > floor");
        assert!(mult < 1.0, "multiplier should be < 1.0");
    }

    #[test]
    fn multiplier_is_one_when_uncollateralized() {
        use crate::regulatory::sa_ccr::pfe::multiplier;
        // When V - C > 0, multiplier = 1.0.
        let mult = multiplier(1_000_000.0, 100_000.0);
        assert!(
            (mult - 1.0).abs() < 1e-10,
            "multiplier = 1.0 when V > C, got {}",
            mult
        );
    }

    #[test]
    fn multiplier_floor_when_zero_addon() {
        use crate::regulatory::sa_ccr::pfe::multiplier;
        let mult = multiplier(0.0, 0.0);
        assert!((mult - 0.05).abs() < 1e-10, "multiplier floor = 0.05");
    }

    // Maturity factor

    #[test]
    fn maturity_factor_unmargined_one_year() {
        use crate::regulatory::sa_ccr::maturity_factor::maturity_factor_unmargined;
        let mf = maturity_factor_unmargined(1.0);
        assert!((mf - 1.0).abs() < 1e-10, "MF(1Y) = 1.0");
    }

    #[test]
    fn maturity_factor_unmargined_capped() {
        use crate::regulatory::sa_ccr::maturity_factor::maturity_factor_unmargined;
        let mf = maturity_factor_unmargined(5.0);
        // min(5, 1) = 1 => sqrt(1) = 1.0.
        assert!((mf - 1.0).abs() < 1e-10, "MF(5Y) capped at 1.0");
    }

    #[test]
    fn maturity_factor_unmargined_floor() {
        use crate::regulatory::sa_ccr::maturity_factor::maturity_factor_unmargined;
        let mf = maturity_factor_unmargined(0.0);
        // Floor: max(0, 10/250) = 0.04 => sqrt(0.04) = 0.2.
        assert!((mf - 0.2).abs() < 1e-4, "MF floor = 0.2, got {}", mf);
    }

    #[test]
    fn maturity_factor_margined_10d() {
        use crate::regulatory::sa_ccr::maturity_factor::maturity_factor_margined;
        let mf = maturity_factor_margined(10);
        // 1.5 * sqrt(10/250) = 1.5 * sqrt(0.04) = 1.5 * 0.2 = 0.3.
        assert!(
            (mf - 0.3).abs() < 1e-4,
            "MF margined(10d) = 0.3, got {}",
            mf
        );
    }

    // EAD structure

    #[test]
    fn ead_alpha_factor() {
        let engine = SaCcrEngine::default();
        assert!((engine.alpha - 1.4).abs() < 1e-10);
        let config = unmargined_config(0.0);
        let trade = simple_ir_trade("T1", 100_000_000.0, 1.0, 2_500_000.0);
        let result = engine.calculate_ead(&[trade], &config).expect("calculate");
        // CRE52 worksheet, 2024-01-15 to 2029-01-15, ACT/365F, 50 bp, no collateral.
        assert_eq!(result.alpha, 1.4);
        assert_eq!(result.add_on_by_asset_class.len(), 1);
        assert!(
            (result.add_on_by_asset_class[&SaCcrAssetClass::InterestRate] - 2214125.5778004033)
                .abs()
                < 1e-7,
            "result.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]: {}",
            result.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]
        );
        assert!(
            (result.add_on_aggregate - 2214125.5778004033).abs() < 1e-7,
            "result.add_on_aggregate: {}",
            result.add_on_aggregate
        );
        assert!(
            (result.rc - 2500000.0).abs() < 1e-7,
            "result.rc: {}",
            result.rc
        );
        assert!(
            (result.multiplier - 1.0).abs() < 1e-12,
            "result.multiplier: {}",
            result.multiplier
        );
        assert!(
            (result.pfe - 2214125.5778004033).abs() < 1e-7,
            "result.pfe: {}",
            result.pfe
        );
        assert!(
            (result.ead - 6599775.808920564).abs() < 1e-7,
            "result.ead: {}",
            result.ead
        );
    }

    // Margined vs. unmargined comparison

    #[test]
    fn margined_lower_ead_than_unmargined() {
        let engine = SaCcrEngine::default();

        let trades = vec![
            simple_ir_trade("T1", 100_000_000.0, 1.0, 2_500_000.0),
            simple_ir_trade("T2", 50_000_000.0, -1.0, -500_000.0),
        ];

        // Unmargined with zero collateral.
        let unmargined = unmargined_config(0.0);
        let result_u = engine
            .calculate_ead(&trades, &unmargined)
            .expect("unmargined");

        // Margined with matching collateral.
        let margined = margined_config(2_000_000.0, 0.0, 100_000.0, 500_000.0);
        let result_m = engine.calculate_ead(&trades, &margined).expect("margined");
        assert_eq!(result_u.add_on_by_asset_class.len(), 1);
        assert!(
            (result_u.add_on_by_asset_class[&SaCcrAssetClass::InterestRate] - 1107062.7889002017)
                .abs()
                < 1e-7,
            "result_u.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]: {}",
            result_u.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]
        );
        assert!(
            (result_u.add_on_aggregate - 1107062.7889002017).abs() < 1e-7,
            "result_u.add_on_aggregate: {}",
            result_u.add_on_aggregate
        );
        assert!(
            (result_u.rc - 2000000.0).abs() < 1e-7,
            "result_u.rc: {}",
            result_u.rc
        );
        assert!(
            (result_u.multiplier - 1.0).abs() < 1e-12,
            "result_u.multiplier: {}",
            result_u.multiplier
        );
        assert!(
            (result_u.pfe - 1107062.7889002017).abs() < 1e-7,
            "result_u.pfe: {}",
            result_u.pfe
        );
        assert!(
            (result_u.ead - 4349887.904460282).abs() < 1e-7,
            "result_u.ead: {}",
            result_u.ead
        );
        assert_eq!(result_m.add_on_by_asset_class.len(), 1);
        assert!(
            (result_m.add_on_by_asset_class[&SaCcrAssetClass::InterestRate] - 332118.83667006047)
                .abs()
                < 1e-7,
            "result_m.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]: {}",
            result_m.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]
        );
        assert!(
            (result_m.add_on_aggregate - 332118.83667006047).abs() < 1e-7,
            "result_m.add_on_aggregate: {}",
            result_m.add_on_aggregate
        );
        assert!(
            (result_m.rc - 0.0).abs() < 1e-7,
            "result_m.rc: {}",
            result_m.rc
        );
        assert!(
            (result_m.multiplier - 0.48013595894949807).abs() < 1e-12,
            "result_m.multiplier: {}",
            result_m.multiplier
        );
        assert!(
            (result_m.pfe - 159462.1961297712).abs() < 1e-7,
            "result_m.pfe: {}",
            result_m.pfe
        );
        assert!(
            (result_m.ead - 223247.07458167968).abs() < 1e-7,
            "result_m.ead: {}",
            result_m.ead
        );

        assert!(
            result_m.ead < result_u.ead,
            "margined EAD ({}) should be < unmargined EAD ({})",
            result_m.ead,
            result_u.ead
        );
    }

    // Add-on by asset class

    #[test]
    fn add_on_only_for_present_asset_classes() {
        let engine = SaCcrEngine::default();
        let config = unmargined_config(0.0);
        let trade = simple_ir_trade("T1", 100_000_000.0, 1.0, 1_000_000.0);
        let result = engine.calculate_ead(&[trade], &config).expect("calculate");

        // Only IR should have an add-on.
        assert!(
            result
                .add_on_by_asset_class
                .contains_key(&SaCcrAssetClass::InterestRate),
            "IR add-on present"
        );
        assert!(
            !result
                .add_on_by_asset_class
                .contains_key(&SaCcrAssetClass::Equity),
            "Equity add-on absent"
        );
    }

    // Multiple asset classes

    #[test]
    fn multiple_asset_classes_aggregate() {
        let engine = SaCcrEngine::default();
        let config = unmargined_config(0.0);

        let ir_trade = simple_ir_trade("T1", 100_000_000.0, 1.0, 1_000_000.0);

        let fx_trade = SaCcrTrade {
            supervisory_category: None,
            option_maturity_date: None,
            trade_id: "T2".to_string(),
            asset_class: SaCcrAssetClass::ForeignExchange,
            notional: 50_000_000.0,
            start_date: make_date(2024, 1, 15),
            end_date: make_date(2025, 1, 15),
            underlier: "EURUSD".to_string(),
            hedging_set: "EURUSD".to_string(),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm: 500_000.0,
            is_option: false,
            option_type: None,
        };

        let result = engine
            .calculate_ead(&[ir_trade, fx_trade], &config)
            .expect("calculate");

        // CRE52, FX 4% and IR 50 bp. The one-year FX maturity factor is capped at unity.
        assert_eq!(result.add_on_by_asset_class.len(), 2);
        assert!(
            (result.add_on_by_asset_class[&SaCcrAssetClass::InterestRate] - 2214125.5778004033)
                .abs()
                < 1e-7,
            "result.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]: {}",
            result.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]
        );
        assert!(
            (result.add_on_by_asset_class[&SaCcrAssetClass::ForeignExchange] - 2000000.0).abs()
                < 1e-7,
            "result.add_on_by_asset_class[&SaCcrAssetClass::ForeignExchange]: {}",
            result.add_on_by_asset_class[&SaCcrAssetClass::ForeignExchange]
        );
        assert!(
            (result.add_on_aggregate - 4214125.577800403).abs() < 1e-7,
            "result.add_on_aggregate: {}",
            result.add_on_aggregate
        );
        assert!(
            (result.rc - 1500000.0).abs() < 1e-7,
            "result.rc: {}",
            result.rc
        );
        assert!(
            (result.multiplier - 1.0).abs() < 1e-12,
            "result.multiplier: {}",
            result.multiplier
        );
        assert!(
            (result.pfe - 4214125.577800403).abs() < 1e-7,
            "result.pfe: {}",
            result.pfe
        );
        assert!(
            (result.ead - 7999775.808920564).abs() < 1e-7,
            "result.ead: {}",
            result.ead
        );
    }

    // Property: EAD >= 0

    /// Invalid trades must surface at the `calculate_ead` boundary
    /// rather than silently miscontribute to the add-on via a sign-
    /// flipped adjusted notional.
    #[test]
    fn calculate_ead_rejects_trade_with_supervisory_delta_sign_mismatch() {
        let engine = SaCcrEngine::default();
        let config = unmargined_config(0.0);
        let mut bad = simple_ir_trade("BAD", 100_000_000.0, 1.0, 0.0);
        // Linear long direction with short supervisory_delta: caller bug.
        bad.supervisory_delta = -1.0;
        let err = engine
            .calculate_ead(&[bad], &config)
            .expect_err("sign mismatch must bubble up at the engine boundary");
        let msg = err.to_string();
        assert!(
            msg.contains("BAD") && msg.contains("agree in sign"),
            "expected engine boundary error: {msg}"
        );
    }

    #[test]
    fn ead_always_non_negative() {
        let engine = SaCcrEngine::default();

        // Trade with negative MTM and large collateral.
        let config = unmargined_config(10_000_000.0);
        let trade = simple_ir_trade("T1", 100_000_000.0, -1.0, -5_000_000.0);
        let result = engine.calculate_ead(&[trade], &config).expect("calculate");
        assert_eq!(result.add_on_by_asset_class.len(), 1);
        assert!(
            (result.add_on_by_asset_class[&SaCcrAssetClass::InterestRate] - 2214125.5778004033)
                .abs()
                < 1e-7,
            "result.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]: {}",
            result.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]
        );
        assert!(
            (result.add_on_aggregate - 2214125.5778004033).abs() < 1e-7,
            "result.add_on_aggregate: {}",
            result.add_on_aggregate
        );
        assert!((result.rc - 0.0).abs() < 1e-7, "result.rc: {}", result.rc);
        assert!(
            (result.multiplier - 0.07686539680323368).abs() < 1e-12,
            "result.multiplier: {}",
            result.multiplier
        );
        assert!(
            (result.pfe - 170189.64110981705).abs() < 1e-7,
            "result.pfe: {}",
            result.pfe
        );
        assert!(
            (result.ead - 238265.49755374386).abs() < 1e-7,
            "result.ead: {}",
            result.ead
        );
        assert!(
            result.ead >= 0.0,
            "EAD must be non-negative, got {}",
            result.ead
        );
    }

    #[test]
    fn the_engine_uses_the_regulatory_alpha_unless_overridden() {
        let trades = [simple_ir_trade("T1", 10_000_000.0, 1.0, 50_000.0)];
        let config = unmargined_config(0.0);

        let default = SaCcrEngine::default()
            .calculate_ead(&trades, &config)
            .expect("default alpha");
        assert_eq!(default.alpha, 1.4);

        let overridden = SaCcrEngine::with_alpha(2.0)
            .expect("valid alpha")
            .calculate_ead(&trades, &config)
            .expect("alpha override");
        assert_eq!(overridden.alpha, 2.0);
        assert_eq!(default.add_on_by_asset_class.len(), 1);
        assert!(
            (default.add_on_by_asset_class[&SaCcrAssetClass::InterestRate] - 221412.55778004034)
                .abs()
                < 1e-7,
            "default.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]: {}",
            default.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]
        );
        assert!(
            (default.add_on_aggregate - 221412.55778004034).abs() < 1e-7,
            "default.add_on_aggregate: {}",
            default.add_on_aggregate
        );
        assert!(
            (default.rc - 50000.0).abs() < 1e-7,
            "default.rc: {}",
            default.rc
        );
        assert!(
            (default.multiplier - 1.0).abs() < 1e-12,
            "default.multiplier: {}",
            default.multiplier
        );
        assert!(
            (default.pfe - 221412.55778004034).abs() < 1e-7,
            "default.pfe: {}",
            default.pfe
        );
        assert!(
            (default.ead - 379977.5808920564).abs() < 1e-7,
            "default.ead: {}",
            default.ead
        );
        assert_eq!(overridden.add_on_by_asset_class.len(), 1);
        assert!(
            (overridden.add_on_by_asset_class[&SaCcrAssetClass::InterestRate] - 221412.55778004034)
                .abs()
                < 1e-7,
            "overridden.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]: {}",
            overridden.add_on_by_asset_class[&SaCcrAssetClass::InterestRate]
        );
        assert!(
            (overridden.add_on_aggregate - 221412.55778004034).abs() < 1e-7,
            "overridden.add_on_aggregate: {}",
            overridden.add_on_aggregate
        );
        assert!(
            (overridden.rc - 50000.0).abs() < 1e-7,
            "overridden.rc: {}",
            overridden.rc
        );
        assert!(
            (overridden.multiplier - 1.0).abs() < 1e-12,
            "overridden.multiplier: {}",
            overridden.multiplier
        );
        assert!(
            (overridden.pfe - 221412.55778004034).abs() < 1e-7,
            "overridden.pfe: {}",
            overridden.pfe
        );
        assert!(
            (overridden.ead - 542825.1155600806).abs() < 1e-7,
            "overridden.ead: {}",
            overridden.ead
        );

        assert!(SaCcrEngine::with_alpha(0.5).is_err());
    }
}
