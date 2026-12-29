//! FRTB vega risk charge computation.
//!
//! Vega sensitivities are volatility-weighted, then aggregated using
//! the same two-level (intra-bucket, inter-bucket) formula as delta,
//! but with vega-specific risk weights and correlations.

use super::aggregation::{
    inter_bucket, inter_bucket_plus_undiversified, inter_bucket_with, intra_bucket_pairwise,
};
use super::params::{self, commodity, csr, equity, fx, girr};
use super::types::{CorrelationScenario, FrtbRiskClass, FrtbSensitivities};
use crate::aggregation::{max_or_nan, min_or_nan, scaled_sum_or_nan};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::CALENDAR_DAYS_PER_YEAR;
use std::collections::BTreeMap;

/// Compute the vega risk charge for a single risk class under one
/// correlation scenario.
///
/// # Arguments
///
/// * `risk_class` - FRTB risk class to calculate.
/// * `sensitivities` - Vega sensitivities using the scale convention
///   documented in [`super::types::FrtbSensitivities`].
/// * `scenario` - Low, medium, or high correlation scenario applied to the
///   prescribed vega correlations.
///
/// # Returns
///
/// The non-negative vega risk charge for `risk_class` under `scenario`.
///
/// # References
///
/// - BCBS FRTB Minimum Capital Requirements: `docs/REFERENCES.md#bcbs-frtb-minimum-capital-requirements`
///
pub(super) fn vega_charge(
    risk_class: FrtbRiskClass,
    sensitivities: &FrtbSensitivities,
    scenario: CorrelationScenario,
) -> f64 {
    match risk_class {
        FrtbRiskClass::Girr => girr_vega(sensitivities, scenario),
        FrtbRiskClass::CsrNonSec => {
            generic_bucketed_vega(&sensitivities.csr_nonsec_vega, risk_class, scenario)
        }
        FrtbRiskClass::CsrSecCtp => {
            generic_bucketed_vega(&sensitivities.csr_sec_ctp_vega, risk_class, scenario)
        }
        FrtbRiskClass::CsrSecNonCtp => {
            generic_bucketed_vega(&sensitivities.csr_sec_nonctp_vega, risk_class, scenario)
        }
        FrtbRiskClass::Equity => {
            generic_bucketed_vega(&sensitivities.equity_vega, risk_class, scenario)
        }
        FrtbRiskClass::Commodity => {
            generic_bucketed_vega(&sensitivities.commodity_vega, risk_class, scenario)
        }
        FrtbRiskClass::Fx => fx_vega(sensitivities, scenario),
    }
}

// GIRR vega

fn girr_vega(sens: &FrtbSensitivities, scenario: CorrelationScenario) -> f64 {
    if sens.girr_vega.is_empty() {
        return 0.0;
    }

    // Group by currency bucket in canonical currency order, carrying option
    // maturity and underlying tenor labels so entries are sorted canonically
    // before intra-bucket aggregation per MAR21.93.
    type KeyedVegaEntry<'a> = ((&'a str, &'a str), (f64, (f64, f64)));
    let mut by_currency: BTreeMap<Currency, Vec<KeyedVegaEntry<'_>>> = BTreeMap::new();
    for ((ccy, opt_mat, und_tenor), vega) in &sens.girr_vega {
        let ws = vega * girr::GIRR_VEGA_RISK_WEIGHT;
        // The engine validates tenor labels before this private stage.
        let t_opt = girr::tenor_to_years(opt_mat).unwrap_or(f64::NAN);
        let t_und = girr::tenor_to_years(und_tenor).unwrap_or(f64::NAN);
        by_currency
            .entry(*ccy)
            .or_default()
            .push(((opt_mat.as_str(), und_tenor.as_str()), (ws, (t_opt, t_und))));
    }

    let inter_gamma = scenario.scale_correlation(girr::GIRR_INTER_BUCKET_CORRELATION);

    // Intra-bucket aggregation with MAR21.93 correlation
    // rho = min(rho_opt_mat * rho_under_mat, 1)
    // rho_opt_mat = exp(-alpha * |T_k - T_l| / min(T_k, T_l)), alpha=0.01
    // rho_under_mat = exp(-alpha * |U_k - U_l| / min(U_k, U_l)), alpha=0.01
    let bucket_results: Vec<_> = by_currency
        .into_values()
        .map(|mut keyed| {
            keyed.sort_by_key(|(a, _)| *a);
            let entries: Vec<_> = keyed.into_iter().map(|(_, entry)| entry).collect();
            intra_bucket_pairwise(&entries, |&(t_opt_i, t_und_i), &(t_opt_j, t_und_j)| {
                let rho_opt = exp_decay_rho(t_opt_i, t_opt_j, 0.01);
                let rho_und = exp_decay_rho(t_und_i, t_und_j, 0.01);
                scenario.scale_correlation(min_or_nan(rho_opt * rho_und, 1.0))
            })
        })
        .collect();

    inter_bucket(&bucket_results, inter_gamma)
}

/// Exponential-decay correlation between two tenors / maturities.
///
/// `rho = exp(-alpha * |T_i - T_j| / min(T_i, T_j))` — the canonical
/// Basel tenor correlation form used across GIRR. `min(T_i, T_j)` is
/// floored at a small positive value to avoid division by zero for
/// zero-tenor cases. Non-finite inputs return `f64::NAN`.
fn exp_decay_rho(t_i: f64, t_j: f64, alpha: f64) -> f64 {
    if !t_i.is_finite() || !t_j.is_finite() || !alpha.is_finite() {
        return f64::NAN;
    }
    let min_t = max_or_nan(min_or_nan(t_i, t_j), 1.0 / CALENDAR_DAYS_PER_YEAR);
    (-alpha * (t_i - t_j).abs() / min_t).exp()
}

// FX vega

fn fx_vega(sens: &FrtbSensitivities, scenario: CorrelationScenario) -> f64 {
    if sens.fx_vega.is_empty() {
        return 0.0;
    }

    // MAR21.89 / MAR21.94-95: one bucket per canonical FX currency pair.
    // Expiry decay applies only within each pair bucket; cross-pair
    // aggregation uses uniform scenario(0.60) with MAR21.6 capped-S retry.
    type KeyedFxVegaEntry<'a> = (&'a str, (f64, f64));
    let mut by_pair: BTreeMap<(Currency, Currency), Vec<KeyedFxVegaEntry<'_>>> = BTreeMap::new();
    for ((a, b, tenor), &vega) in &sens.fx_vega {
        let ws = vega * fx::FX_VEGA_RISK_WEIGHT;
        let t = girr::tenor_to_years(tenor).unwrap_or(f64::NAN);
        by_pair
            .entry((*a, *b))
            .or_default()
            .push((tenor.as_str(), (ws, t)));
    }

    let bucket_results: Vec<_> = by_pair
        .into_values()
        .map(|mut keyed| {
            keyed.sort_by_key(|(tenor, _)| *tenor);
            let entries: Vec<(f64, f64)> = keyed.into_iter().map(|(_, entry)| entry).collect();
            intra_bucket_pairwise(&entries, |&ti, &tj| {
                scenario.scale_correlation(exp_decay_rho(ti, tj, 0.01))
            })
        })
        .collect();

    let inter_gamma = scenario.scale_correlation(fx::FX_INTER_PAIR_CORRELATION);
    inter_bucket(&bucket_results, inter_gamma)
}

/// Generic bucketed vega aggregation for (name, bucket, tenor) keys.
fn generic_bucketed_vega(
    sensitivities: &FxHashMap<(String, u8, String), f64>,
    class: FrtbRiskClass,
    scenario: CorrelationScenario,
) -> f64 {
    type KeyedBucketEntry<'a> = ((&'a str, &'a str), (f64, (&'a str, f64)));
    let mut buckets = BTreeMap::<u8, Vec<KeyedBucketEntry<'_>>>::new();
    for ((name, bucket, tenor), vega) in sensitivities {
        let weight = match class {
            FrtbRiskClass::Equity => equity::equity_vega_risk_weight(*bucket),
            FrtbRiskClass::CsrNonSec => csr::CSR_NONSEC_VEGA_RISK_WEIGHT,
            FrtbRiskClass::CsrSecCtp => csr::CSR_SEC_CTP_VEGA_RISK_WEIGHT,
            FrtbRiskClass::CsrSecNonCtp => csr::CSR_SEC_NONCTP_VEGA_RISK_WEIGHT,
            FrtbRiskClass::Commodity => commodity::COMMODITY_VEGA_RISK_WEIGHT,
            _ => f64::NAN,
        };
        buckets.entry(*bucket).or_default().push((
            (name.as_str(), tenor.as_str()),
            (
                vega * weight,
                (
                    name.as_str(),
                    girr::tenor_to_years(tenor).unwrap_or(f64::NAN),
                ),
            ),
        ));
    }
    let ids: Vec<_> = buckets.keys().copied().collect();
    let results: Vec<_> = buckets
        .into_iter()
        .map(|(b, mut keyed)| {
            keyed.sort_by_key(|(a, _)| *a);
            let entries: Vec<_> = keyed.into_iter().map(|(_, entry)| entry).collect();
            if params::other_bucket(class, b) {
                let abs_ws: Vec<f64> = entries.iter().map(|(w, _)| w.abs()).collect();
                let raw_ws: Vec<f64> = entries.iter().map(|(w, _)| *w).collect();
                return (scaled_sum_or_nan(&abs_ws), scaled_sum_or_nan(&raw_ws));
            }
            intra_bucket_pairwise(&entries, |(ni, ti), (nj, tj)| {
                let rn = if ni == nj {
                    1.0
                } else {
                    params::name_correlation(class, b)
                };
                scenario.scale_correlation(rn * exp_decay_rho(*ti, *tj, 0.01))
            })
        })
        .collect();
    if class == FrtbRiskClass::CsrSecNonCtp {
        return inter_bucket_plus_undiversified(&ids, &results, |b| params::other_bucket(class, b));
    }
    inter_bucket_with(&results, |i, j| match (ids.get(i), ids.get(j)) {
        (Some(&bi), Some(&bj)) => {
            scenario.scale_correlation(params::bucket_correlation(class, bi, bj))
        }
        _ => f64::NAN,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;

    /// Assert `actual` matches `expected` to a tight relative tolerance.
    fn assert_charge(actual: f64, expected: f64, what: &str) {
        let tol = expected.abs() * 1e-9;
        assert!(
            (actual - expected).abs() <= tol,
            "{what}: expected {expected}, got {actual}"
        );
    }

    // Each test below uses **non-unit, multi-factor** sensitivities so the
    // vega risk weight genuinely multiplies and the intra/inter-bucket
    // correlations genuinely aggregate. An earlier revision fed a single
    // 100.0 and asserted 100.0, which passed whether or not the weight was
    // applied at all.
    //
    // The 100% vega risk weight used by GIRR, CSR (all three sub-classes),
    // commodity and FX is the **published** value, not a placeholder:
    // MAR21.92 footnote 24 gives
    //   RW_k = min(RW_sigma * sqrt(LH_risk class) / sqrt(10), 100%)
    // with RW_sigma = 55%, and MAR21.92 Table 13 lists the liquidity horizon
    // per risk class (GIRR 60 days, CSR all sub-classes 120, commodity 120,
    // FX 40). Every one of those exceeds the 100% cap. Table 13 publishes the
    // resulting 100% directly. Only equity (large cap / indices, LH 20 days)
    // lands below the cap, at 77.78%.
    //
    // `params::tests::vega_risk_weights_match_the_mar21_92_liquidity_horizon_formula`
    // recomputes the constants from that formula.

    #[test]
    fn girr_vega_applies_weight_and_mar21_89_maturity_correlation() {
        let mut sens = FrtbSensitivities::new(Currency::USD);
        sens.add_girr_vega(Currency::USD, "1Y", "5Y", 200_000.0)
            .expect("valid GIRR vega");
        sens.add_girr_vega(Currency::USD, "5Y", "5Y", 100_000.0)
            .expect("valid GIRR vega");

        let charge = vega_charge(FrtbRiskClass::Girr, &sens, CorrelationScenario::Medium);

        // WS_k = vega_k * 1.00 (GIRR vega risk weight, MAR21.92 Table 13).
        // Both factors share the 5Y underlying tenor, so rho_underlying = 1;
        // the option maturities differ, so
        //   rho_option = exp(-0.01 * |1 - 5| / min(1, 5)) = exp(-0.04)
        //              = 0.9607894391523232
        // and rho = min(rho_option * rho_underlying, 1) = 0.9607894391523232.
        //
        //   K^2 = 200_000^2 + 100_000^2
        //         + 2 * 0.9607894391523232 * 200_000 * 100_000
        //       = 4.0e10 + 1.0e10 + 3.8431577566092928e10
        //       = 8.843157756609293e10
        //   K   = 297_374.4736289464
        //
        // Single currency bucket, so the charge is K.
        assert_charge(charge, 297_374.473_628_946_4, "GIRR vega");
    }

    #[test]
    fn csr_nonsec_vega_applies_weight_and_bucket_aggregation() {
        let mut sens = FrtbSensitivities::new(Currency::USD);
        sens.csr_nonsec_vega
            .insert(("ACME".to_string(), 1, "1Y".to_string()), 300_000.0);
        sens.csr_nonsec_vega
            .insert(("BETA".to_string(), 1, "1Y".to_string()), 100_000.0);
        sens.csr_nonsec_vega
            .insert(("GAMMA".to_string(), 3, "1Y".to_string()), 200_000.0);

        let charge = vega_charge(FrtbRiskClass::CsrNonSec, &sens, CorrelationScenario::Medium);

        // WS_k = vega_k * 1.00 (CSR non-sec vega risk weight, MAR21.92
        // Table 13, LH = 120 days -> capped at 100%).
        //
        // Intra-bucket uses rho_name = 35% (MAR21.54):
        //   K_1^2 = 300_000^2 + 100_000^2 + 2 * 0.35 * 300_000 * 100_000
        //         = 9.0e10 + 1.0e10 + 2.1e10 = 1.21e11
        //   K_1   = 347_850.5426185217, S_1 = 400_000
        //   K_3   = S_3 = 200_000
        //
        // Table 5 sectors 1/3 have gamma=10%: variance = 121e9 + 40e9 + 16e9.
        assert_charge(charge, 420713.67935925256, "CSR non-sec vega");
    }

    #[test]
    fn commodity_vega_applies_weight_and_intra_bucket_correlation() {
        let mut sens = FrtbSensitivities::new(Currency::USD);
        sens.commodity_vega
            .insert(("COAL_A".to_string(), 1, "1Y".to_string()), 200_000.0);
        sens.commodity_vega
            .insert(("COAL_B".to_string(), 1, "1Y".to_string()), 100_000.0);

        let charge = vega_charge(FrtbRiskClass::Commodity, &sens, CorrelationScenario::Medium);

        // WS_k = vega_k * 1.00 (commodity vega risk weight, MAR21.92
        // Table 13, LH = 120 days -> capped at 100%).
        //
        //   K_1^2 = 200_000^2 + 100_000^2 + 2 * 0.55 * 200_000 * 100_000
        //         = 4.0e10 + 1.0e10 + 2.2e10 = 7.2e10
        //   K_1   = 268_328.15729997476
        //
        // Single bucket, so the charge is K_1. 55% is the MAR21.83 Table 12
        // rho_cty for bucket 1 (correct for this bucket; see the deviation
        // notes in `params/commodity.rs` for the others).
        assert_charge(charge, 268_328.157_299_974_76, "commodity vega");
    }

    #[test]
    fn fx_vega_applies_weight_and_mar21_89_pair_correlation() {
        let mut sens = FrtbSensitivities::new(Currency::USD);
        sens.add_fx_vega(Currency::EUR, Currency::USD, "1Y", 300_000.0)
            .expect("valid FX vega");
        sens.add_fx_vega(Currency::USD, Currency::JPY, "1Y", 100_000.0)
            .expect("valid FX vega");

        let charge = vega_charge(FrtbRiskClass::Fx, &sens, CorrelationScenario::Medium);

        // WS_k = vega_k * 1.00 (FX vega risk weight, MAR21.92 Table 13,
        // LH = 40 days -> 0.55 * sqrt(4) = 1.10, capped at 100%).
        //
        // Two per-pair buckets (MAR21.89 / MAR21.95) aggregated across pairs
        // with uniform 60% cross-bucket correlation:
        //   K^2 = 300_000^2 + 100_000^2 + 2 * 0.60 * 300_000 * 100_000
        //       = 1.0e11 + 3.6e10 = 1.36e11
        //   K   = 368_781.7782917155
        assert_charge(charge, 368_781.778_291_715_5, "FX vega");
    }

    #[test]
    fn single_factor_vega_checks_capped_fx_and_uncapped_equity() {
        let mut sens = FrtbSensitivities::new(Currency::USD);
        sens.add_fx_vega(Currency::EUR, Currency::USD, "1Y", 300_000.0)
            .expect("valid FX vega");

        let base = vega_charge(FrtbRiskClass::Fx, &sens, CorrelationScenario::Medium);
        assert_charge(base, 300_000.0, "FX vega, one factor");

        let mut doubled = FrtbSensitivities::new(Currency::USD);
        doubled
            .add_fx_vega(Currency::EUR, Currency::USD, "1Y", 600_000.0)
            .expect("valid FX vega");
        let scaled = vega_charge(FrtbRiskClass::Fx, &doubled, CorrelationScenario::Medium);
        assert_charge(scaled, 600_000.0, "FX vega, doubled input");
        // MAR21.92 Table 13, 20-day large-cap liquidity horizon at 55% sigma.
        let mut equity = FrtbSensitivities::new(Currency::USD);
        equity
            .add_equity_vega("ACME", 1, "1Y", 300_000.0)
            .expect("valid equity vega");
        assert_charge(
            vega_charge(FrtbRiskClass::Equity, &equity, CorrelationScenario::Medium),
            233345.2377915607,
            "large-cap equity vega",
        );
    }

    #[test]
    fn empty_sensitivities_produce_zero_vega_for_every_risk_class() {
        let sens = FrtbSensitivities::new(Currency::USD);
        for &risk_class in FrtbRiskClass::ALL {
            let charge = vega_charge(risk_class, &sens, CorrelationScenario::Medium);
            assert_charge(charge, 0.0, &format!("{risk_class} vega with no inputs"));
        }
    }

    #[test]
    fn exp_decay_rho_propagates_non_finite_inputs() {
        assert!(exp_decay_rho(f64::NAN, 1.0, 0.01).is_nan());
        assert!(exp_decay_rho(1.0, f64::NAN, 0.01).is_nan());
        assert!(exp_decay_rho(1.0, 5.0, f64::NAN).is_nan());
        assert!(exp_decay_rho(f64::INFINITY, 1.0, 0.01).is_nan());
    }

    #[test]
    fn fx_vega_uses_two_level_per_pair_aggregation_and_mar21_6_retry() {
        // Distinct pairs with different expiries: cross-pair correlation is flat
        // scenario(0.60) = 0.45 / 0.60 / 0.75, independent of expiry.
        let mut distinct = FrtbSensitivities::new(Currency::USD);
        distinct
            .add_fx_vega(Currency::EUR, Currency::USD, "1Y", 100.0)
            .expect("EUR/USD 1Y");
        distinct
            .add_fx_vega(Currency::USD, Currency::JPY, "5Y", -100.0)
            .expect("USD/JPY 5Y");
        for (scenario, expected) in [
            (CorrelationScenario::Low, 104.880_884_817_015_16),
            (CorrelationScenario::Medium, 89.442_719_099_991_59),
            (CorrelationScenario::High, 70.710_678_118_654_76),
        ] {
            assert_charge(
                vega_charge(FrtbRiskClass::Fx, &distinct, scenario),
                expected,
                &format!("distinct FX pairs mixed expiries ({scenario:?})"),
            );
        }

        // Same pair across multiple expiries retains within-pair exp(-0.01 * |Ti-Tj|/min).
        let mut same_pair = FrtbSensitivities::new(Currency::USD);
        same_pair
            .add_fx_vega(Currency::EUR, Currency::USD, "1Y", 100.0)
            .expect("EUR/USD 1Y");
        same_pair
            .add_fx_vega(Currency::EUR, Currency::USD, "5Y", 100.0)
            .expect("EUR/USD 5Y");
        for (scenario, expected) in [
            (CorrelationScenario::Low, 196.039_734_661_351_05),
            (CorrelationScenario::Medium, 198.029_767_416_533_76),
            (CorrelationScenario::High, 200.0),
        ] {
            assert_charge(
                vega_charge(FrtbRiskClass::Fx, &same_pair, scenario),
                expected,
                &format!("same-pair multi-tenor FX vega ({scenario:?})"),
            );
        }

        // Mixed multi-tenor pair + single-tenor pair.
        let mut mixed = FrtbSensitivities::new(Currency::USD);
        mixed
            .add_fx_vega(Currency::EUR, Currency::USD, "0.5Y", 100.0)
            .expect("EUR/USD 0.5Y");
        mixed
            .add_fx_vega(Currency::EUR, Currency::USD, "10Y", 100.0)
            .expect("EUR/USD 10Y");
        mixed
            .add_fx_vega(Currency::USD, Currency::JPY, "5Y", -150.0)
            .expect("USD/JPY 5Y");
        for (scenario, expected) in [
            (CorrelationScenario::Low, 169.051_368_991_009_64),
            (CorrelationScenario::Medium, 151.786_635_376_330_96),
            (CorrelationScenario::High, 132.287_565_553_229_54),
        ] {
            assert_charge(
                vega_charge(FrtbRiskClass::Fx, &mixed, scenario),
                expected,
                &format!("multi-pair mixed FX vega ({scenario:?})"),
            );
        }

        // MAR21.6 conditional capped-S retry on valid 5-tenor grid:
        // Medium yields K_b = 7.3372183022515296, S = +/-20, Q_std = -372.33 < 0,
        // retrying with capped S = +/-K_b to strictly positive 6.56260755583601.
        let mut retry = FrtbSensitivities::new(Currency::USD);
        for (tenor, w) in [
            ("0.5Y", 50.0),
            ("1Y", -30.0),
            ("3Y", -50.0),
            ("5Y", -25.0),
            ("10Y", 75.0),
        ] {
            retry
                .add_fx_vega(Currency::EUR, Currency::USD, tenor, w)
                .expect("EUR/USD retry");
            retry
                .add_fx_vega(Currency::USD, Currency::JPY, tenor, -w)
                .expect("USD/JPY retry");
        }
        assert_charge(
            vega_charge(FrtbRiskClass::Fx, &retry, CorrelationScenario::Low),
            0.0,
            "FX vega MAR21.6 retry (Low)",
        );
        assert_charge(
            vega_charge(FrtbRiskClass::Fx, &retry, CorrelationScenario::Medium),
            6.562_607_555_836_01,
            "FX vega MAR21.6 retry (Medium)",
        );
        assert_charge(
            vega_charge(FrtbRiskClass::Fx, &retry, CorrelationScenario::High),
            14.142_135_623_730_95,
            "FX vega MAR21.6 retry (High)",
        );
    }

    #[test]
    fn fx_vega_propagates_nan_and_is_insertion_order_deterministic() {
        let mut nan_sens = FrtbSensitivities::new(Currency::USD);
        nan_sens
            .fx_vega
            .insert((Currency::EUR, Currency::USD, "1Y".to_string()), f64::NAN);
        nan_sens
            .fx_vega
            .insert((Currency::USD, Currency::JPY, "5Y".to_string()), 100.0);
        assert!(vega_charge(FrtbRiskClass::Fx, &nan_sens, CorrelationScenario::Medium).is_nan());

        let entries = [
            (Currency::EUR, Currency::USD, "0.5Y", 100.0),
            (Currency::EUR, Currency::USD, "10Y", 100.0),
            (Currency::USD, Currency::JPY, "5Y", -150.0),
            (Currency::GBP, Currency::USD, "3Y", 75.0),
        ];
        let mut fwd = FrtbSensitivities::new(Currency::USD);
        for (a, b, t, v) in entries {
            fwd.add_fx_vega(a, b, t, v).expect("fwd");
        }
        let mut rev = FrtbSensitivities::new(Currency::USD);
        for (a, b, t, v) in entries.into_iter().rev() {
            rev.add_fx_vega(a, b, t, v).expect("rev");
        }
        assert_eq!(
            vega_charge(FrtbRiskClass::Fx, &fwd, CorrelationScenario::Medium).to_bits(),
            vega_charge(FrtbRiskClass::Fx, &rev, CorrelationScenario::Medium).to_bits(),
        );
    }
}
