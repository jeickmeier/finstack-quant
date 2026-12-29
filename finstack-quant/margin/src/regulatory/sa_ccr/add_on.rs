//! Per-asset-class add-on computation for SA-CCR.
//!
//! For a linear trade:
//!   `d_i = supervisory_delta * adjusted_notional * maturity_factor * SF_class`
//!
//! For an interest-rate trade the adjusted notional picks up an extra
//! supervisory-duration factor (see [`supervisory_duration_span`]). Trades
//! within the same hedging set offset per the asset-class rule; hedging
//! sets are then aggregated per the asset-class cross-HS rule.
//!
use super::maturity_factor::{maturity_factor_margined, maturity_factor_unmargined};

use super::types::{SaCcrAssetClass, SaCcrNettingSetConfig, SaCcrTrade};
use crate::aggregation::{
    canonical_scaled_sum_or_nan, floor_zero_preserving_nan, max_or_nan, non_negative_sqrt,
    scaled_sum_or_nan,
};
use finstack_quant_core::dates::CALENDAR_DAYS_PER_YEAR;
use std::collections::BTreeMap;

/// IR supervisory correlation continuous-compounding rate per CRE52.54.
const IR_SUPERVISORY_DISCOUNT_RATE: f64 = 0.05;

/// Supervisory duration floor (10 business days / 250) per Basel CRE52.34.
const SUPERVISORY_DURATION_FLOOR: f64 = 10.0 / 250.0;

/// Per-trade maturity factor.
///
/// * Margined netting sets: all trades share `MF = 1.5 * sqrt(MPOR/250)`
///   per CRE52.52.
/// * Unmargined: each trade has its own `MF_i = sqrt(min(M_i, 1y)/1y)`
///   per CRE52.48, where `M_i` is the remaining maturity of trade i
///   (with a 10-business-day floor).
///
/// Aggregating via a single netting-set-level average MF (the previous
/// behavior) is not SA-CCR-compliant for mixed-tenor unmargined books.
fn trade_maturity_factor(config: &SaCcrNettingSetConfig, trade: &SaCcrTrade) -> f64 {
    if trade.end_date < config.as_of
        || trade.start_date > trade.end_date
        || trade
            .option_maturity_date
            .is_some_and(|expiry| expiry < config.as_of)
    {
        return f64::NAN;
    }
    if config.is_margined {
        maturity_factor_margined(config.mpor_days)
    } else {
        let days = (trade.option_maturity_date.unwrap_or(trade.end_date) - config.as_of)
            .whole_days() as f64;
        let m_years = days / CALENDAR_DAYS_PER_YEAR;
        maturity_factor_unmargined(m_years)
    }
}

/// Compute the add-on for a single asset class.
///
/// Per-trade maturity factors are derived from `config` so unmargined
/// netting sets with mixed maturities are handled correctly.
///
/// # Arguments
///
/// * `asset_class` - SA-CCR asset class whose trades should be included.
/// * `trades` - Netting-set trades; trades from other asset classes are ignored.
/// * `config` - Netting-set collateral and margin-agreement terms used for
///   maturity-factor selection.
///
/// # Returns
///
/// The non-negative add-on for `asset_class`.
///
/// # References
///
/// - BCBS 279 SA-CCR: `docs/REFERENCES.md#bcbs-279-saccr`
pub(super) fn asset_class_add_on(
    asset_class: SaCcrAssetClass,
    trades: &[SaCcrTrade],
    config: &SaCcrNettingSetConfig,
) -> f64 {
    match asset_class {
        SaCcrAssetClass::InterestRate => ir_add_on(trades, config),
        other => non_ir_add_on(other, trades, config),
    }
}

/// Interest-rate add-on with supervisory duration and 3x3 maturity buckets.
///
/// For each IR trade:
/// * Compute supervisory duration
///   `SD = max(exp(-0.05 * S) * (-expm1(-0.05 * (E - S))) / 0.05, 10 / 250)`
///   where `S` and `E` are the start and end offsets in years (derived directly
///   from qualified dates). Trades already in flight (`start_date <= as_of`)
///   have `S = 0`.
/// * Adjusted notional `d_i = supervisory_delta * |notional| * SD * MF`.
/// * Bucket by end-maturity: `< 1y` -> D1, `1-5y` -> D2, `> 5y` -> D3.
/// * Per-hedging-set effective notional via CRE52.54, evaluated in its exact
///   scaled positive-definite sum-of-squares form (avoiding intermediate
///   `D^2` overflow and cancellation):
///   `EN_HS = scale * sqrt((x2 + 0.7*(x1+x3))^2 + 0.16*(x1+x3)^2 + 0.35*(x1-x3)^2)`
///   which expands algebraically to
///   `D1^2 + D2^2 + D3^2 + 1.4*D1*D2 + 1.4*D2*D3 + 0.6*D1*D3`.
/// * Across hedging sets (currencies): compensated sum in canonical `BTreeMap` order.
fn ir_add_on(trades: &[SaCcrTrade], config: &SaCcrNettingSetConfig) -> f64 {
    let sf = 0.005;

    // (D1, D2, D3) term lists per hedging set in canonical key order.
    let mut by_hs: BTreeMap<&str, [Vec<f64>; 3]> = BTreeMap::new();
    for trade in trades
        .iter()
        .filter(|t| t.asset_class == SaCcrAssetClass::InterestRate)
    {
        let end_years =
            ((trade.end_date - config.as_of).whole_days().max(0) as f64) / CALENDAR_DAYS_PER_YEAR;
        let sd = trade_supervisory_duration(config, trade);
        let mf = trade_maturity_factor(config, trade);
        let d_i = trade.supervisory_delta * trade.notional.abs() * sd * mf;

        let bucket = if end_years < 1.0 {
            0
        } else if end_years <= 5.0 {
            1
        } else {
            2
        };

        let entry = by_hs
            .entry(trade.hedging_set.as_str())
            .or_insert_with(|| [Vec::new(), Vec::new(), Vec::new()]);
        entry[bucket].push(d_i);
    }

    let mut hs_add_ons = Vec::with_capacity(by_hs.len());
    for buckets in by_hs.values_mut() {
        let d1 = canonical_scaled_sum_or_nan(&mut buckets[0]);
        let d2 = canonical_scaled_sum_or_nan(&mut buckets[1]);
        let d3 = canonical_scaled_sum_or_nan(&mut buckets[2]);
        if !d1.is_finite() || !d2.is_finite() || !d3.is_finite() {
            return f64::NAN;
        }
        let scale = d1.abs().max(d2.abs()).max(d3.abs());
        if scale == 0.0 {
            continue;
        }
        let inv_scale = scale.recip();
        let use_recip = inv_scale.is_normal() && scale.is_normal();
        let norm = |v: f64| if use_recip { v * inv_scale } else { v / scale };
        let x1 = norm(d1);
        let x2 = norm(d2);
        let x3 = norm(d3);
        let u = x1 + x3;
        let v = x1 - x3;
        let t1 = x2 + 0.7 * u;
        let en_hs = scale * (t1 * t1 + 0.16 * u * u + 0.35 * v * v).sqrt();
        hs_add_ons.push(sf * en_hs);
    }
    scaled_sum_or_nan(&hs_add_ons)
}

fn supervisory_duration_span(start_years: f64, span_years: f64) -> f64 {
    if !start_years.is_finite() || !span_years.is_finite() || span_years < 0.0 {
        return f64::NAN;
    }
    let r = IR_SUPERVISORY_DISCOUNT_RATE;
    let s = floor_zero_preserving_nan(start_years);
    let sd_raw = (-r * s).exp() * (-(-r * span_years).exp_m1()) / r;
    max_or_nan(sd_raw, SUPERVISORY_DURATION_FLOOR)
}

fn trade_supervisory_duration(config: &SaCcrNettingSetConfig, trade: &SaCcrTrade) -> f64 {
    if trade.end_date < config.as_of || trade.start_date > trade.end_date {
        return f64::NAN;
    }
    let start_days = (trade.start_date - config.as_of).whole_days().max(0);
    let end_days = (trade.end_date - config.as_of).whole_days();
    let span_days = end_days - start_days;
    supervisory_duration_span(
        (start_days as f64) / CALENDAR_DAYS_PER_YEAR,
        (span_days as f64) / CALENDAR_DAYS_PER_YEAR,
    )
}

/// Supervisory duration per Basel CRE52.34 / CRE52.54.
///
/// `SD = max((exp(-r * S) - exp(-r * E)) / r, 10 / 250)` with `r = 0.05`,
/// evaluated as `exp(-r * S) * (-expm1(-r * (E - S))) / r` and floored at
/// ten business days (`0.04` years) in both margined and unmargined sets.
///
/// # Arguments
///
/// * `start_years` - Forward-start offset in years, floored at zero.
/// * `end_years` - Maturity offset in years, floored at `start_years`.
///
/// # Returns
///
/// Supervisory duration in years (at least `0.04`), or `f64::NAN` if either
/// input is non-finite.
///
/// # References
///
/// - BCBS 279 SA-CCR: `docs/REFERENCES.md#bcbs-279-saccr`
#[cfg(test)]
#[must_use]
fn supervisory_duration(start_years: f64, end_years: f64) -> f64 {
    if !start_years.is_finite() || !end_years.is_finite() {
        return f64::NAN;
    }
    let s = floor_zero_preserving_nan(start_years);
    let e = max_or_nan(end_years, s);
    supervisory_duration_span(s, e - s)
}

/// Aggregate credit/equity by reference entity and commodities within each
/// hedging set; commodity hedging sets and FX currency pairs receive no offset.
fn non_ir_add_on(
    asset_class: SaCcrAssetClass,
    trades: &[SaCcrTrade],
    config: &SaCcrNettingSetConfig,
) -> f64 {
    let mut groups: BTreeMap<&str, BTreeMap<&str, (Vec<f64>, f64)>> = BTreeMap::new();
    for trade in trades.iter().filter(|t| t.asset_class == asset_class) {
        let (_, sf, rho) = trade
            .supervisory_category
            .map(|c| c.parameters())
            .unwrap_or((SaCcrAssetClass::Fx, 0.04, 1.0));
        let duration = if asset_class == SaCcrAssetClass::Credit {
            trade_supervisory_duration(config, trade)
        } else {
            1.0
        };
        let effective = trade.supervisory_delta
            * trade.notional.abs()
            * duration
            * trade_maturity_factor(config, trade)
            * sf;
        let group = if matches!(
            asset_class,
            SaCcrAssetClass::Commodity | SaCcrAssetClass::Fx
        ) {
            trade.hedging_set.as_str()
        } else {
            ""
        };
        let entity = groups
            .entry(group)
            .or_default()
            .entry(trade.underlier.as_str())
            .or_insert_with(|| (Vec::new(), rho));
        entity.0.push(effective);
    }

    let mut group_add_ons = Vec::with_capacity(groups.len());
    for entities in groups.values_mut() {
        let mut entity_vals = Vec::with_capacity(entities.len());
        let mut scale = 0.0_f64;
        for (terms, rho) in entities.values_mut() {
            let d = canonical_scaled_sum_or_nan(terms);
            if !d.is_finite() || !rho.is_finite() || !(-1.0..=1.0).contains(rho) {
                return f64::NAN;
            }
            scale = scale.max(d.abs());
            entity_vals.push((d, *rho));
        }
        if scale == 0.0 {
            continue;
        }
        let inv_scale = scale.recip();
        let use_recip = inv_scale.is_normal() && scale.is_normal();
        let norm = |v: f64| if use_recip { v * inv_scale } else { v / scale };
        let mut sys_terms = Vec::with_capacity(entity_vals.len());
        let mut idio_terms = Vec::with_capacity(entity_vals.len());
        for (d, rho) in entity_vals {
            let u = norm(d);
            sys_terms.push(u * rho);
            idio_terms.push((1.0 - rho * rho).max(0.0) * (u * u));
        }
        let sys = scaled_sum_or_nan(&sys_terms);
        let idio = scaled_sum_or_nan(&idio_terms);
        let quad = scaled_sum_or_nan(&[sys * sys, idio]);
        group_add_ons.push(scale * non_negative_sqrt(quad));
    }
    scaled_sum_or_nan(&group_add_ons)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supervisory_duration_matches_analytic_formula() {
        // SD for E=5y, S=0 = (1 - e^{-0.25}) / 0.05
        let sd = supervisory_duration(0.0, 5.0);
        let expected = 4.423984338571902;
        assert!(
            (sd - expected).abs() < 1e-12,
            "SD(0, 5) = {sd}, expected {expected}"
        );
    }

    #[test]
    fn supervisory_duration_handles_forward_starting() {
        // Forward-starting 1Yx4Y: S=1, E=5. SD = (e^{-0.05} - e^{-0.25})/0.05
        let sd = supervisory_duration(1.0, 5.0);
        let expected = 3.4485728285861827;
        assert!(
            (sd - expected).abs() < 1e-12,
            "SD(1, 5) = {sd}, expected {expected}"
        );
    }

    #[test]
    fn supervisory_duration_applies_ten_business_day_floor() {
        // 1-day residual: SD_raw = 0.0027395... floored to 10/250 = 0.04.
        assert_eq!(supervisory_duration(0.0, 1.0 / 365.0), 0.04);
        // Zero span and swapped inputs also floor at 10/250 = 0.04.
        assert_eq!(supervisory_duration(0.0, 0.0), 0.04);
        assert_eq!(supervisory_duration(5.0, 1.0), 0.04);
        // 1Y-forward 15-day span: E - S = 0.04109589 > 0.04, but discounted
        // SD_raw = 0.039051485... < 0.04 -> proves floor applies to SD_raw.
        assert_eq!(supervisory_duration(1.0, 1.0 + 15.0 / 365.0), 0.04);
        // 15-day spot span is above the 0.04 floor.
        let sd_15d = supervisory_duration(0.0, 15.0 / 365.0);
        assert!(
            (sd_15d - 0.041_053_697_509_937_25).abs() < 1e-14,
            "SD(0, 15/365) = {sd_15d}"
        );
        // 1Y-forward 16-day span is just above the 0.04 floor.
        let sd_fwd_16d = supervisory_duration(1.0, 1.0 + 16.0 / 365.0);
        assert!(
            (sd_fwd_16d - 0.041_652_065_423_824_25).abs() < 1e-14,
            "SD(1, 1+16/365) = {sd_fwd_16d}"
        );
    }

    mod per_trade_mf {
        use super::*;
        use crate::regulatory::sa_ccr::{SaCcrNettingSetConfig, SaCcrTrade};
        use crate::types::NettingSetId;
        use finstack_quant_core::dates::Date;

        fn d(y: i32, m: u8, day: u8) -> Date {
            Date::from_calendar_date(y, time::Month::try_from(m).expect("valid"), day)
                .expect("valid")
        }

        fn fx_trade(end: Date, notional: f64) -> SaCcrTrade {
            SaCcrTrade {
                supervisory_category: None,
                option_maturity_date: None,
                trade_id: "T".into(),
                asset_class: SaCcrAssetClass::Fx,
                notional,
                start_date: d(2025, 1, 15),
                end_date: end,
                underlier: "EURUSD".into(),
                hedging_set: "EURUSD".into(),
                direction: 1.0,
                supervisory_delta: 1.0,
                mtm: 0.0,
                is_option: false,
                option_type: None,
            }
        }

        fn ir_trade(start: Date, end: Date, notional: f64) -> SaCcrTrade {
            SaCcrTrade {
                supervisory_category: None,
                option_maturity_date: None,
                trade_id: "IR".into(),
                asset_class: SaCcrAssetClass::InterestRate,
                notional,
                start_date: start,
                end_date: end,
                underlier: "USD-SOFR".into(),
                hedging_set: "USD".into(),
                direction: 1.0,
                supervisory_delta: 1.0,
                mtm: 0.0,
                is_option: false,
                option_type: None,
            }
        }

        /// Unmargined SA-CCR uses per-trade MF. A 6M trade must get a
        /// smaller MF than a 1Y trade, so adding a 6M trade alongside
        /// a 1Y trade should grow the add-on by strictly less than
        /// adding a second 1Y trade.
        #[test]
        fn unmargined_per_trade_mf_shrinks_short_tenor_contribution() {
            let cfg = SaCcrNettingSetConfig::unmargined(
                NettingSetId::bilateral("BANK_A", "CSA"),
                0.0,
                d(2025, 1, 15),
            );

            let one_year = d(2026, 1, 15);
            let six_months = d(2025, 7, 15);

            let trade_1y_a = fx_trade(one_year, 100_000_000.0);
            let trade_1y_b = fx_trade(one_year, 100_000_000.0);
            let trade_6m = fx_trade(six_months, 100_000_000.0);

            let ao_two_one_year =
                asset_class_add_on(SaCcrAssetClass::Fx, &[trade_1y_a.clone(), trade_1y_b], &cfg);
            let ao_one_year_plus_six_month =
                asset_class_add_on(SaCcrAssetClass::Fx, &[trade_1y_a, trade_6m], &cfg);

            // CRE52.48, 4% FX, mixed set has one 181-day ACT/365F trade.
            assert!(
                (ao_two_one_year - 8000000.0).abs() < 1e-7,
                "ao_two_one_year: {}",
                ao_two_one_year
            );
            assert!(
                (ao_one_year_plus_six_month - 6816779.468709338).abs() < 1e-7,
                "ao_one_year_plus_six_month: {}",
                ao_one_year_plus_six_month
            );
            assert!(
                ao_one_year_plus_six_month < ao_two_one_year,
                "mixed-tenor add-on must reflect per-trade MF: \
                 1y+6m={ao_one_year_plus_six_month} vs 1y+1y={ao_two_one_year}"
            );
        }

        /// Margined netting sets must apply a single MPOR-based MF to
        /// every trade regardless of remaining maturity, so the
        /// per-trade MF must collapse to the shared MPOR formula.
        #[test]
        fn margined_uses_shared_mpor_mf() {
            let cfg = SaCcrNettingSetConfig::margined(
                NettingSetId::bilateral("BANK_A", "CSA"),
                0.0,
                0.0,
                0.0,
                0.0,
                10,
                d(2025, 1, 15),
            );

            let t_short = fx_trade(d(2025, 3, 15), 50_000_000.0);
            let t_long = fx_trade(d(2030, 1, 15), 50_000_000.0);

            let mf_short = super::trade_maturity_factor(&cfg, &t_short);
            let mf_long = super::trade_maturity_factor(&cfg, &t_long);

            let expected = 0.3; // CRE52.52, 10 business days
            assert!(
                (mf_short - expected).abs() < 1e-12 && (mf_long - expected).abs() < 1e-12,
                "margined MF must be constant = {expected}, got short={mf_short} long={mf_long}"
            );
        }

        #[test]
        fn unmargined_uses_remaining_maturity_from_as_of() {
            let as_of = d(2026, 7, 15);
            let cfg = SaCcrNettingSetConfig::unmargined(
                NettingSetId::bilateral("BANK_A", "CSA"),
                0.0,
                as_of,
            );

            let aged_trade = fx_trade(d(2027, 1, 15), 100_000_000.0);
            let add_on = asset_class_add_on(SaCcrAssetClass::Fx, &[aged_trade], &cfg);

            let expected = 2840027.0112549164; // CRE52.48, 184 days at 4% FX
            assert!(
                (add_on - expected).abs() < 1.0,
                "aged FX trade must use remaining maturity from as_of: expected {expected}, got {add_on}"
            );
        }

        #[test]
        fn ir_supervisory_duration_uses_forward_start_from_as_of() {
            let as_of = d(2025, 1, 15);
            let cfg = SaCcrNettingSetConfig::unmargined(
                NettingSetId::bilateral("BANK_A", "CSA"),
                0.0,
                as_of,
            );
            let start = d(2026, 1, 15);
            let end = d(2030, 1, 15);
            let trade = ir_trade(start, end, 100_000_000.0);

            let add_on = asset_class_add_on(SaCcrAssetClass::InterestRate, &[trade], &cfg);
            let expected = 1725353.1916122532; // CRE52.54, day offsets 365 and 1826 at 0.5%

            assert!(
                (add_on - expected).abs() < 1.0,
                "forward-starting IR trade must use S/E offsets from as_of: expected {expected}, got {add_on}"
            );
        }

        #[test]
        fn fx_aggregation_does_not_offset_different_currency_pairs() {
            let cfg = SaCcrNettingSetConfig::unmargined(
                NettingSetId::bilateral("BANK_A", "CSA"),
                0.0,
                d(2025, 1, 15),
            );
            let mut eur_usd = fx_trade(d(2026, 1, 15), 100_000_000.0);
            eur_usd.hedging_set = "EURUSD".into();
            eur_usd.underlier = "EURUSD".into();

            let mut usd_jpy = fx_trade(d(2026, 1, 15), 100_000_000.0);
            usd_jpy.hedging_set = "USDJPY".into();
            usd_jpy.underlier = "USDJPY".into();
            usd_jpy.direction = -1.0;
            usd_jpy.supervisory_delta = -1.0;

            let add_on = asset_class_add_on(SaCcrAssetClass::Fx, &[eur_usd, usd_jpy], &cfg);
            let expected = 8_000_000.0; // Two 4% FX hedging sets
            assert!(
                (add_on - expected).abs() < 1.0,
                "different FX pairs should not offset: expected {expected}, got {add_on}"
            );
        }

        #[test]
        fn supervisory_duration_propagates_nan() {
            assert!(supervisory_duration(f64::NAN, 5.0).is_nan());
            assert!(supervisory_duration(0.0, f64::NAN).is_nan());
            assert!(supervisory_duration(f64::INFINITY, 5.0).is_nan());
        }

        #[test]
        fn scaled_ir_and_non_ir_norms_avoid_squaring_overflow_at_1e200() {
            let as_of = d(2025, 1, 15);
            let cfg = SaCcrNettingSetConfig::unmargined(
                NettingSetId::bilateral("BANK_A", "CSA"),
                0.0,
                as_of,
            );

            // IR 3-bucket 1e200 notional (unscaled d*d overflows above 1.34e154).
            let t_b1 = ir_trade(as_of, d(2025, 7, 15), 1e200);
            let t_b2 = ir_trade(as_of, d(2028, 1, 15), 1e200);
            let t_b3 = ir_trade(as_of, d(2035, 1, 15), 1e200);
            let ir_ao =
                asset_class_add_on(SaCcrAssetClass::InterestRate, &[t_b1, t_b2, t_b3], &cfg);
            let ir_unit = asset_class_add_on(
                SaCcrAssetClass::InterestRate,
                &[
                    ir_trade(as_of, d(2025, 7, 15), 1.0),
                    ir_trade(as_of, d(2028, 1, 15), 1.0),
                    ir_trade(as_of, d(2035, 1, 15), 1.0),
                ],
                &cfg,
            );
            // Offline 60-digit analytical references (CRE52.34/48/57):
            // d1 = 0.344909874801795829, d2 = 2.785840471498843855, d3 = 7.872709806190663970,
            // SF * sqrt(d1^2 + d2^2 + d3^2 + 1.4*d1*d2 + 1.4*d2*d3 + 0.6*d1*d3) = 0.05087701429437504.
            const EXPECTED_IR_UNIT: f64 = 0.050_877_014_294_375_04;
            const EXPECTED_IR_1E200: f64 = 5.087_701_429_437_504e198;
            assert!(
                ir_unit.is_finite()
                    && (ir_unit - EXPECTED_IR_UNIT).abs() / EXPECTED_IR_UNIT < 1e-13,
                "IR unit add-on={ir_unit}"
            );
            assert!(
                ir_ao.is_finite() && (ir_ao - EXPECTED_IR_1E200).abs() / EXPECTED_IR_1E200 < 1e-13,
                "IR 1e200 add-on={ir_ao}"
            );

            // Non-IR FX 1e200 notional.
            let fx_big = fx_trade(d(2026, 1, 15), 1e200);
            let fx_ao = asset_class_add_on(SaCcrAssetClass::Fx, &[fx_big], &cfg);
            assert!(
                fx_ao.is_finite() && (fx_ao - 4e198).abs() / 4e198 < 1e-13,
                "FX 1e200 add-on={fx_ao}"
            );
        }

        #[test]
        fn multi_hedging_set_ir_and_non_ir_are_bit_deterministic_under_permutation() {
            use crate::regulatory::sa_ccr::SaCcrSupervisoryCategory;

            let as_of = d(2025, 1, 15);
            let cfg = SaCcrNettingSetConfig::unmargined(
                NettingSetId::bilateral("BANK_A", "CSA"),
                0.0,
                as_of,
            );
            let mut ir_eur = ir_trade(as_of, d(2028, 1, 15), 123_456_789.13);
            ir_eur.hedging_set = "EUR".into();
            let mut ir_jpy = ir_trade(as_of, d(2035, 1, 15), 987_654_321.17);
            ir_jpy.hedging_set = "JPY".into();
            let mut ir_usd_a = ir_trade(as_of, d(2025, 7, 15), 1e16);
            ir_usd_a.hedging_set = "USD".into();
            let mut ir_usd_b = ir_trade(as_of, d(2025, 7, 15), 1.0);
            ir_usd_b.hedging_set = "USD".into();
            let mut ir_usd_c = ir_trade(as_of, d(2025, 7, 15), 1e16);
            ir_usd_c.hedging_set = "USD".into();
            ir_usd_c.direction = -1.0;
            ir_usd_c.supervisory_delta = -1.0;

            let ir_fwd = vec![ir_eur, ir_jpy, ir_usd_a, ir_usd_b, ir_usd_c];
            let mut ir_rev = ir_fwd.clone();
            ir_rev.reverse();
            assert_eq!(
                asset_class_add_on(SaCcrAssetClass::InterestRate, &ir_fwd, &cfg).to_bits(),
                asset_class_add_on(SaCcrAssetClass::InterestRate, &ir_rev, &cfg).to_bits(),
            );

            let make_eq = |id: &str, name: &str, notional: f64, dir: f64| SaCcrTrade {
                supervisory_category: Some(SaCcrSupervisoryCategory::EquitySingleName),
                option_maturity_date: None,
                trade_id: id.into(),
                asset_class: SaCcrAssetClass::Equity,
                notional,
                start_date: as_of,
                end_date: d(2026, 1, 15),
                underlier: name.into(),
                hedging_set: "EQ".into(),
                direction: dir,
                supervisory_delta: dir,
                mtm: 0.0,
                is_option: false,
                option_type: None,
            };
            let eq_fwd = vec![
                make_eq("E1", "AAPL", 1e16, 1.0),
                make_eq("E2", "AAPL", 1.0, 1.0),
                make_eq("E3", "AAPL", 1e16, -1.0),
                make_eq("E4", "MSFT", 50_000.0, 1.0),
                make_eq("E5", "GOOG", 75_000.0, -1.0),
            ];
            let mut eq_rev = eq_fwd.clone();
            eq_rev.reverse();
            assert_eq!(
                asset_class_add_on(SaCcrAssetClass::Equity, &eq_fwd, &cfg).to_bits(),
                asset_class_add_on(SaCcrAssetClass::Equity, &eq_rev, &cfg).to_bits(),
            );
        }

        #[test]
        fn one_day_residual_ir_and_credit_apply_ten_business_day_sd_floor() {
            use crate::regulatory::sa_ccr::SaCcrSupervisoryCategory;

            let as_of = d(2025, 1, 15);
            let next_day = d(2025, 1, 16);
            let unmargined = SaCcrNettingSetConfig::unmargined(
                NettingSetId::bilateral("BANK_A", "CSA"),
                0.0,
                as_of,
            );
            let margined = SaCcrNettingSetConfig::margined(
                NettingSetId::bilateral("BANK_A", "CSA"),
                0.0,
                0.0,
                0.0,
                0.0,
                10,
                as_of,
            );

            // 10M 1-day IR swap: SF = 0.005, SD = 0.04, MF_unm = 0.2 -> 400.0; MF_m = 0.3 -> 600.0.
            let ir = ir_trade(as_of, next_day, 10_000_000.0);
            let ir_unm = asset_class_add_on(
                SaCcrAssetClass::InterestRate,
                std::slice::from_ref(&ir),
                &unmargined,
            );
            let ir_marg = asset_class_add_on(
                SaCcrAssetClass::InterestRate,
                std::slice::from_ref(&ir),
                &margined,
            );
            assert!(
                (ir_unm - 400.0).abs() < 1e-10,
                "IR 1-day unmargined: {ir_unm}"
            );
            assert!(
                (ir_marg - 600.0).abs() < 1e-10,
                "IR 1-day margined: {ir_marg}"
            );

            // 10M 1-day Credit BBB: SF = 0.0054, SD = 0.04, MF_unm = 0.2 -> 432.0; MF_m = 0.3 -> 648.0.
            let credit = SaCcrTrade {
                supervisory_category: Some(SaCcrSupervisoryCategory::CreditBbb),
                option_maturity_date: None,
                trade_id: "CR-1D".into(),
                asset_class: SaCcrAssetClass::Credit,
                notional: 10_000_000.0,
                start_date: as_of,
                end_date: next_day,
                underlier: "ACME".into(),
                hedging_set: "CREDIT".into(),
                direction: 1.0,
                supervisory_delta: 1.0,
                mtm: 0.0,
                is_option: false,
                option_type: None,
            };
            let cr_unm = asset_class_add_on(
                SaCcrAssetClass::Credit,
                std::slice::from_ref(&credit),
                &unmargined,
            );
            let cr_marg = asset_class_add_on(
                SaCcrAssetClass::Credit,
                std::slice::from_ref(&credit),
                &margined,
            );
            assert!(
                (cr_unm - 432.0).abs() < 1e-10,
                "Credit 1-day unmargined: {cr_unm}"
            );
            assert!(
                (cr_marg - 648.0).abs() < 1e-10,
                "Credit 1-day margined: {cr_marg}"
            );
        }

        #[test]
        fn matured_and_reversed_trades_return_nan_instead_of_floor() {
            use crate::regulatory::sa_ccr::{SaCcrOptionType, SaCcrSupervisoryCategory};

            let as_of = d(2025, 1, 15);
            let start = d(2024, 12, 15);
            let yesterday = d(2025, 1, 14);
            let next_year = d(2026, 1, 15);
            let cfg = SaCcrNettingSetConfig::unmargined(
                NettingSetId::bilateral("BANK_A", "CSA"),
                0.0,
                as_of,
            );

            let matured_ir = ir_trade(start, yesterday, 1_000_000.0);
            assert!(
                asset_class_add_on(SaCcrAssetClass::InterestRate, &[matured_ir], &cfg).is_nan(),
                "matured IR trade must return NaN instead of 0.04 floor"
            );

            let matured_credit = SaCcrTrade {
                supervisory_category: Some(SaCcrSupervisoryCategory::CreditBbb),
                option_maturity_date: None,
                trade_id: "CR-MAT".into(),
                asset_class: SaCcrAssetClass::Credit,
                notional: 1_000_000.0,
                start_date: start,
                end_date: yesterday,
                underlier: "ACME".into(),
                hedging_set: "CREDIT".into(),
                direction: 1.0,
                supervisory_delta: 1.0,
                mtm: 0.0,
                is_option: false,
                option_type: None,
            };
            assert!(
                asset_class_add_on(SaCcrAssetClass::Credit, &[matured_credit], &cfg).is_nan(),
                "matured Credit trade must return NaN instead of 0.04 floor"
            );

            let matured_fx = fx_trade(yesterday, 1_000_000.0);
            assert!(
                asset_class_add_on(SaCcrAssetClass::Fx, &[matured_fx], &cfg).is_nan(),
                "matured FX trade must return NaN instead of 0.2 MF floor"
            );

            let mut expired_ir_option = ir_trade(start, next_year, 1_000_000.0);
            expired_ir_option.is_option = true;
            expired_ir_option.option_type = Some(SaCcrOptionType::CallLong);
            expired_ir_option.option_maturity_date = Some(yesterday);
            assert!(
                asset_class_add_on(SaCcrAssetClass::InterestRate, &[expired_ir_option], &cfg)
                    .is_nan(),
                "expired IR option must return NaN instead of 0.2 MF floor"
            );

            let reversed_ir = ir_trade(next_year, d(2025, 6, 15), 1_000_000.0);
            assert!(
                asset_class_add_on(SaCcrAssetClass::InterestRate, &[reversed_ir], &cfg).is_nan(),
                "reversed-date IR trade must return NaN instead of 0.04 floor"
            );
        }
    }
}
