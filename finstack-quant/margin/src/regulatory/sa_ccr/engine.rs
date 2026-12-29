//! SA-CCR engine for computing Exposure at Default.
//!
//! Implements BCBS 279 (March 2014, rev. April 2014):
//!   `EAD = alpha * (RC + PFE)`
//!   where alpha = 1.4

use super::maturity_factor::{maturity_factor_margined, maturity_factor_unmargined};
use super::pfe::pfe;
use super::replacement_cost::replacement_cost;
use super::types::{EadResult, SaCcrAssetClass, SaCcrNettingSetConfig, SaCcrTrade};
use crate::aggregation::{canonical_scaled_sum_or_nan, min_or_nan};
use finstack_quant_core::dates::CALENDAR_DAYS_PER_YEAR;
use finstack_quant_core::{Error, Result};
use std::collections::BTreeMap;

struct UncappedEad {
    ead: f64,
    rc: f64,
    pfe: f64,
    multiplier: f64,
    add_on_aggregate: f64,
    add_on_by_asset_class: BTreeMap<SaCcrAssetClass, f64>,
}

/// SA-CCR engine for computing Exposure at Default.
///
/// All monetary inputs must use one consistent currency. The engine performs no
/// currency conversion.
#[derive(Debug, Clone, Copy)]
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
    /// For margined netting sets, `ead` is capped at the EAD of the same trade
    /// set evaluated on an unmargined basis (excluding collected variation
    /// margin while retaining NICA and posted collateral per Basel
    /// CRE52.10/23), while `rc`, `pfe`, and `pre_cap_ead` retain the pre-cap
    /// margined decomposition.
    ///
    /// Each trade is validated via [`SaCcrTrade::validate`] before aggregation
    /// so that direction / supervisory-delta / option-type / date inconsistencies
    /// surface as a validation error rather than a silently reversed add-on
    /// contribution.
    ///
    /// # Arguments
    ///
    /// * `trades` - Derivative trades in the netting set.
    /// * `config` - Netting-set collateral, threshold, MTA, NICA, and MPOR terms.
    ///
    /// # Returns
    ///
    /// [`EadResult`] with final `ead`, pre-cap replacement cost, PFE,
    /// multiplier, add-on breakdown, alpha, reporting maturity factor,
    /// `pre_cap_ead`, `unmargined_cap`, and `is_capped`.
    ///
    /// # Errors
    ///
    /// Returns an error if `config` or any trade fails validation (including
    /// `start_date > end_date`, matured trades with `end_date < as_of`, or
    /// expired options with `option_maturity_date < as_of`), if entity
    /// supervisory categories conflict, or if any intermediate or final
    /// exposure overflows.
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
            if trade.end_date < config.as_of {
                return Err(Error::Validation(format!(
                    "SA-CCR trade {}: matured end_date ({}) precedes valuation date ({}); exclude matured trades or model unresolved settlement exposure explicitly",
                    trade.trade_id, trade.end_date, config.as_of
                )));
            }
            if let Some(expiry) = trade.option_maturity_date
                && expiry < config.as_of
            {
                return Err(Error::Validation(format!(
                    "SA-CCR trade {}: expired option_maturity_date ({}) precedes valuation date ({}); exclude expired options or model unresolved settlement exposure explicitly",
                    trade.trade_id, expiry, config.as_of
                )));
            }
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

        let uncapped = self.calculate_uncapped_ead(trades, config)?;
        let pre_cap_ead = uncapped.ead;
        let (ead, unmargined_cap, is_capped) = if config.is_margined {
            // Basel CRE52.10 / CRE52.14 / CRE52.23: on the unmargined cap basis,
            // exclude collected variation margin (collateral > 0) while retaining
            // posted variation margin (collateral < 0) and signed NICA intact.
            let unmargined_config = SaCcrNettingSetConfig {
                is_margined: false,
                collateral: min_or_nan(config.collateral, 0.0),
                threshold: 0.0,
                mta: 0.0,
                ..config.clone()
            };
            let cap = self.calculate_uncapped_ead(trades, &unmargined_config)?.ead;
            let capped = min_or_nan(pre_cap_ead, cap);
            if !capped.is_finite() || capped < 0.0 {
                return Err(Error::Validation(format!(
                    "SA-CCR capped EAD produced invalid value {capped}"
                )));
            }
            (capped, Some(cap), cap < pre_cap_ead)
        } else {
            (pre_cap_ead, None, false)
        };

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
            let mut maturities: Vec<f64> = trades
                .iter()
                .map(|t| {
                    let days = (t.end_date - config.as_of).whole_days().max(0) as f64;
                    days / CALENDAR_DAYS_PER_YEAR
                })
                .collect();
            let avg_maturity = canonical_scaled_sum_or_nan(&mut maturities) / trades.len() as f64;
            maturity_factor_unmargined(avg_maturity)
        };
        if !mf.is_finite() {
            return Err(Error::Validation(format!(
                "SA-CCR maturity factor produced invalid value {mf}"
            )));
        }

        Ok(EadResult {
            ead,
            rc: uncapped.rc,
            pfe: uncapped.pfe,
            multiplier: uncapped.multiplier,
            add_on_aggregate: uncapped.add_on_aggregate,
            add_on_by_asset_class: uncapped.add_on_by_asset_class,
            alpha: self.alpha,
            maturity_factor: mf,
            pre_cap_ead,
            unmargined_cap,
            is_capped,
            meta: finstack_quant_core::config::results_meta(
                &finstack_quant_core::config::FinstackConfig::default(),
            ),
        })
    }

    fn calculate_uncapped_ead(
        &self,
        trades: &[SaCcrTrade],
        config: &SaCcrNettingSetConfig,
    ) -> Result<UncappedEad> {
        let rc = replacement_cost(config, trades);
        if !rc.is_finite() || rc < 0.0 {
            return Err(Error::Validation(format!(
                "SA-CCR replacement cost produced invalid value {rc}"
            )));
        }
        let (multiplier, add_on_aggregate, add_on_by_asset_class) = pfe(config, trades)?;
        if !multiplier.is_finite() || multiplier < 0.0 {
            return Err(Error::Validation(format!(
                "SA-CCR PFE multiplier produced invalid value {multiplier}"
            )));
        }
        let pfe_value = multiplier * add_on_aggregate;
        if !pfe_value.is_finite() || pfe_value < 0.0 {
            return Err(Error::Validation(format!(
                "SA-CCR PFE produced invalid value {pfe_value}"
            )));
        }
        let ead = self.alpha * (rc + pfe_value);
        if !ead.is_finite() || ead < 0.0 {
            return Err(Error::Validation(format!(
                "SA-CCR EAD overflowed or produced invalid value {ead}"
            )));
        }
        Ok(UncappedEad {
            ead,
            rc,
            pfe: pfe_value,
            multiplier,
            add_on_aggregate,
            add_on_by_asset_class,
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
            asset_class: SaCcrAssetClass::Fx,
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
            (result.add_on_by_asset_class[&SaCcrAssetClass::Fx] - 2000000.0).abs() < 1e-7,
            "result.add_on_by_asset_class[&SaCcrAssetClass::Fx]: {}",
            result.add_on_by_asset_class[&SaCcrAssetClass::Fx]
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

    #[test]
    fn multiplier_and_maturity_factor_propagate_nan_and_avoid_spurious_overflow() {
        use crate::regulatory::sa_ccr::maturity_factor::maturity_factor_unmargined;
        use crate::regulatory::sa_ccr::pfe::multiplier;

        assert!(maturity_factor_unmargined(f64::NAN).is_nan());
        assert!(multiplier(f64::NAN, 100.0).is_nan());
        assert!(multiplier(100.0, f64::NAN).is_nan());
        assert_eq!(multiplier(1e10, 1.0), 1.0);
        // 0.05 + 0.95 * exp(-1 / 1.9) = 0.6112386382061701
        let extreme = multiplier(-1e308, 1e308);
        assert!(
            (extreme - 0.611_238_638_206_170_1).abs() < 1e-12,
            "extreme multiplier={extreme}"
        );
    }

    #[test]
    fn calculate_ead_rejects_overflow_as_validation_error() {
        let engine = SaCcrEngine::default();
        let config = unmargined_config(0.0);

        // 1. V / RC overflow (2 * 1e308 MtM).
        let rc_overflow = [
            simple_ir_trade("T1", 100.0, 1.0, 1e308),
            simple_ir_trade("T2", 100.0, 1.0, 1e308),
        ];
        assert!(matches!(
            engine.calculate_ead(&rc_overflow, &config),
            Err(Error::Validation(_))
        ));

        // 2. EAD overflow (alpha * rc > f64::MAX).
        let ead_overflow = [simple_ir_trade("T1", 100.0, 1.0, 1.5e308)];
        assert!(matches!(
            engine.calculate_ead(&ead_overflow, &config),
            Err(Error::Validation(_))
        ));

        // 3. Per-class IR add-on overflow (1e308 * SD(4.42) > f64::MAX).
        let ir_big = simple_ir_trade("IR1", 1e308, 1.0, 0.0);
        assert!(matches!(
            engine.calculate_ead(&[ir_big], &config),
            Err(Error::Validation(_))
        ));

        // 4. Multi-hedging-set FX add-on sum overflow (50 * 4e306 = 2e308 > f64::MAX).
        let fx_many: Vec<SaCcrTrade> = (0..50)
            .map(|i| SaCcrTrade {
                supervisory_category: None,
                option_maturity_date: None,
                trade_id: format!("FX{i}"),
                asset_class: SaCcrAssetClass::Fx,
                notional: 1e308,
                start_date: make_date(2024, 1, 15),
                end_date: make_date(2025, 1, 15),
                underlier: format!("PAIR{i}"),
                hedging_set: format!("PAIR{i}"),
                direction: 1.0,
                supervisory_delta: 1.0,
                mtm: 0.0,
                is_option: false,
                option_type: None,
            })
            .collect();
        assert!(matches!(
            engine.calculate_ead(&fx_many, &config),
            Err(Error::Validation(_))
        ));

        // 5. Cross-asset-class add_on_aggregate sum overflow (Equity + Commodity > f64::MAX).
        let mut cross_class: Vec<SaCcrTrade> = (0..4)
            .map(|i| SaCcrTrade {
                supervisory_category: Some(SaCcrSupervisoryCategory::EquitySingleName),
                option_maturity_date: None,
                trade_id: format!("EQ{i}"),
                asset_class: SaCcrAssetClass::Equity,
                notional: 1e308,
                start_date: make_date(2024, 1, 15),
                end_date: make_date(2025, 1, 15),
                underlier: format!("EQ{i}"),
                hedging_set: "EQ".into(),
                direction: 1.0,
                supervisory_delta: 1.0,
                mtm: 0.0,
                is_option: false,
                option_type: None,
            })
            .collect();
        for i in 0..4 {
            cross_class.push(SaCcrTrade {
                supervisory_category: Some(SaCcrSupervisoryCategory::CommodityElectricity),
                option_maturity_date: None,
                trade_id: format!("CMD{i}"),
                asset_class: SaCcrAssetClass::Commodity,
                notional: 1e308,
                start_date: make_date(2024, 1, 15),
                end_date: make_date(2025, 1, 15),
                underlier: format!("PWR{i}"),
                hedging_set: format!("PWR{i}"),
                direction: 1.0,
                supervisory_delta: 1.0,
                mtm: 0.0,
                is_option: false,
                option_type: None,
            });
        }
        assert!(matches!(
            engine.calculate_ead(&cross_class, &config),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn unmargined_cap_excludes_collected_vm_retains_nica_and_posted_collateral() {
        let engine = SaCcrEngine::default();
        let as_of = make_date(2025, 1, 15);
        let one_year = make_date(2026, 1, 15);

        // Single 1Y linear FX trade: N = 25M, SF = 0.04 -> AddOn_unm = 1M, AddOn_m(10d) = 300k.
        let fx_trade_with_mtm = |mtm: f64| SaCcrTrade {
            supervisory_category: None,
            option_maturity_date: None,
            trade_id: "FX1".into(),
            asset_class: SaCcrAssetClass::Fx,
            notional: 25_000_000.0,
            start_date: as_of,
            end_date: one_year,
            underlier: "EURUSD".into(),
            hedging_set: "EURUSD".into(),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm,
            is_option: false,
            option_type: None,
        };
        let m_cfg = |vm: f64, th: f64, mta: f64, nica: f64| {
            SaCcrNettingSetConfig::margined(
                NettingSetId::bilateral("BANK_A", "CSA-CAP"),
                vm,
                th,
                mta,
                nica,
                10,
                as_of,
            )
        };

        // Cases A-F: offline-verified Basel CRE52.10/14/23 analytical references.
        let cases = [
            // (label, V, VM, NICA, TH, MTA, exp_rc, exp_pfe, exp_pre_cap, exp_cap, exp_ead, exp_capped)
            (
                "A: collected VM excluded, cap does not bind",
                10_000_000.0,
                10_000_000.0,
                0.0,
                5_000_000.0,
                1_000_000.0,
                6_000_000.0,
                300_000.0,
                8_820_000.0,
                15_400_000.0,
                8_820_000.0,
                false,
            ),
            (
                "B: high TH, collected VM excluded, cap binds",
                10_000_000.0,
                10_000_000.0,
                0.0,
                15_000_000.0,
                1_000_000.0,
                16_000_000.0,
                300_000.0,
                22_820_000.0,
                15_400_000.0,
                15_400_000.0,
                true,
            ),
            (
                "C: collected VM excluded, positive NICA retained, cap binds",
                10_000_000.0,
                6_000_000.0,
                4_000_000.0,
                15_000_000.0,
                1_000_000.0,
                12_000_000.0,
                300_000.0,
                17_220_000.0,
                9_800_000.0,
                9_800_000.0,
                true,
            ),
            (
                "D: posted VM (<0) retained on unmargined basis, cap binds",
                -2_000_000.0,
                -4_000_000.0,
                0.0,
                15_000_000.0,
                0.0,
                15_000_000.0,
                300_000.0,
                21_420_000.0,
                4_200_000.0,
                4_200_000.0,
                true,
            ),
            (
                "E: collected VM excluded, negative NICA retained, cap binds",
                1_000_000.0,
                3_000_000.0,
                -2_000_000.0,
                10_000_000.0,
                0.0,
                12_000_000.0,
                300_000.0,
                17_220_000.0,
                5_600_000.0,
                5_600_000.0,
                true,
            ),
            (
                "F: NICA > V lowers unmargined multiplier, cap binds",
                2_000_000.0,
                5_000_000.0,
                4_000_000.0,
                10_000_000.0,
                0.0,
                6_000_000.0,
                15_001.322_524_889_836,
                8_421_001.851_534_845,
                534_194.034_338_655_5,
                534_194.034_338_655_5,
                true,
            ),
        ];

        for (
            label,
            mtm,
            vm,
            nica,
            th,
            mta,
            exp_rc,
            exp_pfe,
            exp_pre_cap,
            exp_cap,
            exp_ead,
            exp_capped,
        ) in cases
        {
            let res = engine
                .calculate_ead(&[fx_trade_with_mtm(mtm)], &m_cfg(vm, th, mta, nica))
                .expect(label);
            assert!((res.rc - exp_rc).abs() < 1e-6, "{label}: rc={}", res.rc);
            assert!((res.pfe - exp_pfe).abs() < 1e-6, "{label}: pfe={}", res.pfe);
            assert!(
                (res.pre_cap_ead - exp_pre_cap).abs() < 1e-6,
                "{label}: pre_cap_ead={}",
                res.pre_cap_ead
            );
            let cap = res
                .unmargined_cap
                .expect("margined set must report unmargined_cap");
            assert!(
                (cap - exp_cap).abs() < 1e-6,
                "{label}: unmargined_cap={cap}"
            );
            assert!((res.ead - exp_ead).abs() < 1e-6, "{label}: ead={}", res.ead);
            assert_eq!(res.is_capped, exp_capped, "{label}: is_capped");
        }

        // Unmargined set omits unmargined_cap on wire and sets is_capped = false.
        let unm_cfg = SaCcrNettingSetConfig::unmargined(
            NettingSetId::bilateral("BANK_A", "CSA-UNM"),
            0.0,
            as_of,
        );
        let unm = engine
            .calculate_ead(&[fx_trade_with_mtm(10_000_000.0)], &unm_cfg)
            .expect("unmargined");
        assert!((unm.pre_cap_ead - 15_400_000.0).abs() < 1e-6);
        assert_eq!(unm.ead, unm.pre_cap_ead);
        assert_eq!(unm.unmargined_cap, None);
        assert!(!unm.is_capped);
        let unm_json = serde_json::to_value(&unm).expect("serialize unmargined");
        assert!(unm_json.get("unmargined_cap").is_none());
        assert_eq!(
            serde_json::from_value::<EadResult>(unm_json).expect("round-trip unmargined"),
            unm
        );

        // Empty high-threshold margined book caps strictly to 0.0; zero-threshold tie is not capped.
        let empty_high_th = engine
            .calculate_ead(&[], &m_cfg(0.0, 1_000_000.0, 0.0, 0.0))
            .expect("empty high TH");
        assert_eq!(empty_high_th.pre_cap_ead, 1_400_000.0);
        assert_eq!(empty_high_th.unmargined_cap, Some(0.0));
        assert_eq!(empty_high_th.ead, 0.0);
        assert!(empty_high_th.is_capped);
        let capped_json = serde_json::to_value(&empty_high_th).expect("serialize capped");
        assert_eq!(capped_json["unmargined_cap"], 0.0);
        assert_eq!(
            serde_json::from_value::<EadResult>(capped_json).expect("round-trip capped"),
            empty_high_th
        );

        let empty_zero_th = engine
            .calculate_ead(&[], &m_cfg(0.0, 0.0, 0.0, 0.0))
            .expect("empty zero TH");
        assert_eq!(empty_zero_th.pre_cap_ead, 0.0);
        assert_eq!(empty_zero_th.unmargined_cap, Some(0.0));
        assert_eq!(empty_zero_th.ead, 0.0);
        assert!(!empty_zero_th.is_capped);
    }

    #[test]
    fn one_day_residual_ir_swap_applies_sd_floor_and_unmargined_cap() {
        let engine = SaCcrEngine::default();
        let as_of = make_date(2025, 1, 15);
        let next_day = make_date(2025, 1, 16);
        let trade = SaCcrTrade {
            supervisory_category: None,
            option_maturity_date: None,
            trade_id: "IR-1D".into(),
            asset_class: SaCcrAssetClass::InterestRate,
            notional: 10_000_000.0,
            start_date: as_of,
            end_date: next_day,
            underlier: "USD-SOFR".into(),
            hedging_set: "USD".into(),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm: 0.0,
            is_option: false,
            option_type: None,
        };

        let unm_cfg = SaCcrNettingSetConfig::unmargined(
            NettingSetId::bilateral("BANK_A", "CSA-1D"),
            0.0,
            as_of,
        );
        let unm = engine
            .calculate_ead(std::slice::from_ref(&trade), &unm_cfg)
            .expect("1-day IR unmargined");
        // SD = 0.04, MF_unm = 0.2, SF = 0.005 -> AddOn = 400.0, EAD = 1.4 * 400 = 560.0.
        assert!((unm.add_on_aggregate - 400.0).abs() < 1e-10);
        assert!((unm.ead - 560.0).abs() < 1e-10);
        assert!(!unm.is_capped);

        // Margined 10-day MPOR has MF_m = 0.3 -> AddOn = 600.0, pre_cap_ead = 840.0,
        // strictly capped at unmargined EAD = 560.0!
        let marg_cfg = SaCcrNettingSetConfig::margined(
            NettingSetId::bilateral("BANK_A", "CSA-1D"),
            0.0,
            0.0,
            0.0,
            0.0,
            10,
            as_of,
        );
        let marg = engine
            .calculate_ead(std::slice::from_ref(&trade), &marg_cfg)
            .expect("1-day IR margined");
        assert!((marg.add_on_aggregate - 600.0).abs() < 1e-10);
        assert!((marg.pre_cap_ead - 840.0).abs() < 1e-10);
        assert!((marg.unmargined_cap.expect("cap") - 560.0).abs() < 1e-10);
        assert!((marg.ead - 560.0).abs() < 1e-10);
        assert!(marg.is_capped);
    }

    #[test]
    fn calculate_ead_rejects_matured_trades_and_expired_options() {
        let engine = SaCcrEngine::default();
        let as_of = make_date(2025, 1, 15);
        let yesterday = make_date(2025, 1, 14);
        let next_year = make_date(2026, 1, 15);
        let start = make_date(2024, 12, 15);
        let cfg = SaCcrNettingSetConfig::unmargined(
            NettingSetId::bilateral("BANK_A", "CSA-MAT"),
            0.0,
            as_of,
        );

        let matured = SaCcrTrade {
            trade_id: "MATURED-IR".into(),
            asset_class: SaCcrAssetClass::InterestRate,
            notional: 1_000_000.0,
            start_date: start,
            end_date: yesterday,
            underlier: "USD-SOFR".into(),
            hedging_set: "USD".into(),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm: 0.0,
            is_option: false,
            option_type: None,
            supervisory_category: None,
            option_maturity_date: None,
        };
        let err = engine
            .calculate_ead(&[matured], &cfg)
            .expect_err("matured trade must be rejected");
        assert!(
            matches!(err, Error::Validation(ref msg) if msg.contains("matured end_date")),
            "unexpected error: {err:?}"
        );

        let expired_option = SaCcrTrade {
            trade_id: "EXPIRED-OPT".into(),
            asset_class: SaCcrAssetClass::InterestRate,
            notional: 1_000_000.0,
            start_date: start,
            end_date: next_year,
            underlier: "USD-SOFR".into(),
            hedging_set: "USD".into(),
            direction: 1.0,
            supervisory_delta: 0.5,
            mtm: 0.0,
            is_option: true,
            option_type: Some(SaCcrOptionType::CallLong),
            supervisory_category: None,
            option_maturity_date: Some(yesterday),
        };
        let opt_err = engine
            .calculate_ead(&[expired_option], &cfg)
            .expect_err("expired option must be rejected");
        assert!(
            matches!(opt_err, Error::Validation(ref msg) if msg.contains("expired option_maturity_date")),
            "unexpected error: {opt_err:?}"
        );

        let live_one_day = SaCcrTrade {
            trade_id: "LIVE-1D".into(),
            asset_class: SaCcrAssetClass::InterestRate,
            notional: 1_000_000.0,
            start_date: as_of,
            end_date: make_date(2025, 1, 16),
            underlier: "USD-SOFR".into(),
            hedging_set: "USD".into(),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm: 0.0,
            is_option: false,
            option_type: None,
            supervisory_category: None,
            option_maturity_date: None,
        };
        let live_res = engine
            .calculate_ead(&[live_one_day], &cfg)
            .expect("live 1-day trade must still succeed with 0.04 floor");
        // 1,000,000 * SD(0.04) * MF_unm(0.2) * SF(0.005) = 40.0, EAD = 1.4 * 40.0 = 56.0.
        assert!((live_res.add_on_aggregate - 40.0).abs() < 1e-10);
        assert!((live_res.ead - 56.0).abs() < 1e-10);
    }
}
