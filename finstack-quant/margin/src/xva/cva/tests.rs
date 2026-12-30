use super::super::types::{ExposureProfile, FundingConfig, XvaResult};
use super::calculator::*;
use crate::xva::mva::{ImProfile, ImProjectionBasis, MarginFundingSpread};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use time::Month;

use time::macros::date;
// ACT/360 grids include the opening observation. Each date is explicit.
const ANNUAL: &[(Date, f64)] = &[
    (date!(2025 - 01 - 01), 0.0),
    (date!(2025 - 12 - 27), 1.0),
    (date!(2026 - 12 - 22), 2.0),
    (date!(2027 - 12 - 17), 3.0),
    (date!(2028 - 12 - 11), 4.0),
    (date!(2029 - 12 - 06), 5.0),
    (date!(2030 - 12 - 01), 6.0),
    (date!(2031 - 11 - 26), 7.0),
    (date!(2032 - 11 - 20), 8.0),
    (date!(2033 - 11 - 15), 9.0),
    (date!(2034 - 11 - 10), 10.0),
];
const HALF_YEARLY: &[(Date, f64)] = &[
    (date!(2025 - 01 - 01), 0.0),
    (date!(2025 - 06 - 30), 0.5),
    (date!(2025 - 12 - 27), 1.0),
    (date!(2026 - 06 - 25), 1.5),
    (date!(2026 - 12 - 22), 2.0),
    (date!(2027 - 06 - 20), 2.5),
    (date!(2027 - 12 - 17), 3.0),
    (date!(2028 - 06 - 14), 3.5),
    (date!(2028 - 12 - 11), 4.0),
    (date!(2029 - 06 - 09), 4.5),
    (date!(2029 - 12 - 06), 5.0),
    (date!(2030 - 06 - 04), 5.5),
    (date!(2030 - 12 - 01), 6.0),
    (date!(2031 - 05 - 30), 6.5),
    (date!(2031 - 11 - 26), 7.0),
    (date!(2032 - 05 - 24), 7.5),
    (date!(2032 - 11 - 20), 8.0),
    (date!(2033 - 05 - 19), 8.5),
    (date!(2033 - 11 - 15), 9.0),
    (date!(2034 - 05 - 14), 9.5),
    (date!(2034 - 11 - 10), 10.0),
];
const QUARTERLY: &[(Date, f64)] = &[
    (date!(2025 - 01 - 01), 0.0),
    (date!(2025 - 04 - 01), 0.25),
    (date!(2025 - 06 - 30), 0.5),
    (date!(2025 - 09 - 28), 0.75),
    (date!(2025 - 12 - 27), 1.0),
    (date!(2026 - 03 - 27), 1.25),
    (date!(2026 - 06 - 25), 1.5),
    (date!(2026 - 09 - 23), 1.75),
    (date!(2026 - 12 - 22), 2.0),
    (date!(2027 - 03 - 22), 2.25),
    (date!(2027 - 06 - 20), 2.5),
    (date!(2027 - 09 - 18), 2.75),
    (date!(2027 - 12 - 17), 3.0),
    (date!(2028 - 03 - 16), 3.25),
    (date!(2028 - 06 - 14), 3.5),
    (date!(2028 - 09 - 12), 3.75),
    (date!(2028 - 12 - 11), 4.0),
    (date!(2029 - 03 - 11), 4.25),
    (date!(2029 - 06 - 09), 4.5),
    (date!(2029 - 09 - 07), 4.75),
    (date!(2029 - 12 - 06), 5.0),
    (date!(2030 - 03 - 06), 5.25),
    (date!(2030 - 06 - 04), 5.5),
    (date!(2030 - 09 - 02), 5.75),
    (date!(2030 - 12 - 01), 6.0),
    (date!(2031 - 03 - 01), 6.25),
    (date!(2031 - 05 - 30), 6.5),
    (date!(2031 - 08 - 28), 6.75),
    (date!(2031 - 11 - 26), 7.0),
    (date!(2032 - 02 - 24), 7.25),
    (date!(2032 - 05 - 24), 7.5),
    (date!(2032 - 08 - 22), 7.75),
    (date!(2032 - 11 - 20), 8.0),
    (date!(2033 - 02 - 18), 8.25),
    (date!(2033 - 05 - 19), 8.5),
    (date!(2033 - 08 - 17), 8.75),
    (date!(2033 - 11 - 15), 9.0),
    (date!(2034 - 02 - 13), 9.25),
    (date!(2034 - 05 - 14), 9.5),
    (date!(2034 - 08 - 12), 9.75),
    (date!(2034 - 11 - 10), 10.0),
];
const IRREGULAR: &[(Date, f64)] = &[
    (date!(2025 - 01 - 01), 0.0),
    (date!(2025 - 06 - 30), 0.5),
    (date!(2026 - 06 - 25), 1.5),
];
const IM_YEARS: &[(Date, f64)] = &[
    (date!(2025 - 01 - 01), 0.0),
    (date!(2025 - 12 - 27), 1.0),
    (date!(2027 - 12 - 17), 3.0),
];

fn exposure_fixture(
    grid: &[(Date, f64)],
    mtm_values: Vec<f64>,
    epe: Vec<f64>,
    ene: Vec<f64>,
) -> ExposureProfile {
    let as_of = date!(2025 - 01 - 01);
    let (dates, times): (Vec<_>, Vec<_>) = grid.iter().copied().unzip();
    ExposureProfile {
        as_of,
        dates,
        currency: finstack_quant_core::currency::Currency::USD,
        basis: crate::xva::types::ExposureBasis::External {
            source_id: "test-grid".into(),
            policy_id: "test-unsecured-act360".into(),
        },
        diagnostics: crate::xva::types::ExposureDiagnostics {
            total_time_points: times.len(),
            ..Default::default()
        },
        times,
        mtm_values,
        epe,
        ene,
    }
}

#[test]
fn dated_curves_normalize_at_the_cut_and_effective_epe_uses_right_endpoints() {
    let mut profile = exposure_fixture(
        IRREGULAR,
        vec![20.0, 40.0, 80.0],
        vec![20.0, 40.0, 80.0],
        vec![0.0; 3],
    );
    let hazard = flat_hazard_curve(0.02);
    let discount = DiscountCurve::builder("usd")
        .base_date(time::macros::date!(2024 - 01 - 01))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .knots([(0.0, 1.0), (4.0, 0.8869204367171575)])
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .build()
        .expect("ACT/365F discount curve");
    let result = compute_cva(&profile, &hazard, &discount, 0.4).expect("aligned dated curves");
    assert_eq!(result.effective_epe, 60.0);
    assert_eq!(result.cva_rows[0].discount_factor, 1.0);
    assert!(
        (result.cva_rows[1].discount_factor - 0.9853143806626516).abs() < 1e-13,
        "expected 0.9853143806626516 but got {}",
        result.cva_rows[1].discount_factor
    );

    assert!(
        (result.cva_rows[1].survival_probability - 0.9900498337491681).abs() < 1e-13,
        "expected 0.9900498337491681 but got {}",
        result.cva_rows[1].survival_probability
    );

    profile.diagnostics.total_time_points = 2;
    assert!(compute_cva(&profile, &hazard, &discount, 0.4).is_err());
}

/// Helper: build a flat hazard rate curve.
fn flat_hazard_curve(lambda: f64) -> HazardCurve {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    HazardCurve::builder("COUNTERPARTY")
        .base_date(base)
        .knots([(30.0, lambda)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .build()
        .expect("HazardCurve should build")
}

/// Helper: build a flat discount curve.
fn flat_discount_curve(rate: f64) -> DiscountCurve {
    let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    DiscountCurve::flat(
        "USD-OIS",
        base,
        rate,
        finstack_quant_core::dates::DayCount::Act360,
    )
    .expect("discount")
}

fn uniform_profile(epe_value: f64, grid: &[(Date, f64)]) -> ExposureProfile {
    exposure_fixture(
        grid,
        vec![epe_value; grid.len()],
        vec![epe_value; grid.len()],
        vec![0.0; grid.len()],
    )
}
#[test]
fn missing_opening_observations_are_rejected() {
    let missing = &ANNUAL[1..=2];
    let exposure = uniform_profile(1_000_000.0, missing);
    assert!(exposure.validate().is_err());
    let im = external_im_profile(missing, &[2_000_000.0, 2_000_000.0]);
    assert!(im.validate().is_err());
}

#[test]
fn cva_zero_hazard_rate_gives_zero_cva() {
    // With λ=0, survival is always 1.0, so marginal PD = 0 at every step
    // → CVA = 0
    let hazard = flat_hazard_curve(0.0);
    let discount = flat_discount_curve(0.05);
    let times = HALF_YEARLY;
    let profile = uniform_profile(1_000_000.0, times);

    let result =
        compute_cva(&profile, &hazard, &discount, 0.40).expect("CVA computation should work");

    assert!(
        result.cva.abs() < 1e-6,
        "CVA with zero hazard rate should be zero, got {}",
        result.cva
    );
}

#[test]
fn cva_full_recovery_gives_zero_cva() {
    // With R=1.0, LGD = 0 → CVA = 0 regardless of default probability
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.05);
    let times = HALF_YEARLY;
    let profile = uniform_profile(1_000_000.0, times);

    let result = compute_cva(&profile, &hazard, &discount, 1.0)
        .expect("CVA computation should work with R=1");

    assert!(
        result.cva.abs() < 1e-12,
        "CVA with 100% recovery should be zero, got {}",
        result.cva
    );
}

#[test]
fn cva_zero_exposure_gives_zero_cva() {
    // With EPE = 0, CVA = 0 regardless of credit quality
    let hazard = flat_hazard_curve(0.05);
    let discount = flat_discount_curve(0.05);
    let times = HALF_YEARLY;
    let profile = uniform_profile(0.0, times);

    let result =
        compute_cva(&profile, &hazard, &discount, 0.40).expect("CVA computation should work");

    assert!(
        result.cva.abs() < 1e-12,
        "CVA with zero exposure should be zero, got {}",
        result.cva
    );
}

#[test]
fn cva_positive_for_nonzero_exposure_and_default_risk() {
    // Non-trivial case: positive exposure, positive hazard rate
    let hazard = flat_hazard_curve(0.02); // ~2% annual default intensity
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;
    let profile = uniform_profile(1_000_000.0, times);

    let result =
        compute_cva(&profile, &hazard, &discount, 0.40).expect("CVA computation should work");

    assert!(
        result.cva > 0.0,
        "CVA should be positive for non-zero exposure and hazard rate, got {}",
        result.cva
    );

    // Sanity check: CVA should be less than (1-R) * EPE * total default probability
    // Upper bound: (1-R) × EPE × (1 - S(T))
    assert!(
        (result.cva - 94433.23186240409).abs() < 1e-8,
        "expected 94433.23186240409 but got {}",
        result.cva
    );
    let upper_bound = 108761.54815321091;
    assert!(
        result.cva < upper_bound,
        "CVA {} should be less than upper bound {} = (1-R) × EPE × total_PD",
        result.cva,
        upper_bound
    );

    assert!(
        (result.effective_epe - 1_000_000.0).abs() < 1e-6,
        "For uniform EPE, effective EPE should equal 1M, got {}",
        result.effective_epe
    );
    assert!(
        result.dva.is_none(),
        "DVA should be None for unilateral CVA"
    );
    assert!(
        result.fva.is_none(),
        "FVA should be None for unilateral CVA"
    );
    assert_eq!(result.total_xva, result.cva);
}

#[test]
fn cva_with_flat_hazard_analytical_check() {
    // For constant EPE, flat hazard rate λ, flat discount rate r:
    //
    // CVA ≈ (1-R) × EPE × Σᵢ [S(tᵢ₋₁) - S(tᵢ)] × DF(tᵢ)
    //
    // For fine grid, this converges to:
    // CVA ≈ (1-R) × EPE × ∫₀ᵀ λ×e^{-λt} × e^{-rt} dt
    // = (1-R) × EPE × λ/(λ+r) × (1 - e^{-(λ+r)T})
    let lambda = 0.02;
    let r = 0.03;
    let recovery = 0.40;
    let epe = 1_000_000.0;
    let times = QUARTERLY;

    let hazard = flat_hazard_curve(lambda);
    let discount = flat_discount_curve(r);
    let profile = uniform_profile(epe, times);

    let result =
        compute_cva(&profile, &hazard, &discount, recovery).expect("CVA computation should work");

    assert!(
        (result.cva - 94432.78921930968).abs() < 1e-8,
        "expected 94432.78921930968 but got {}",
        result.cva
    );
    // Continuous analytical limit. The discrete grid uses endpoint averages.
    let analytical = 94432.64166896798;
    let rel_error = (result.cva - analytical).abs() / analytical;
    assert!(
        rel_error < 0.02,
        "CVA numerical ({:.2}) should be close to analytical ({:.2}), rel_error={:.6}",
        result.cva,
        analytical,
        rel_error
    );
}

#[test]
fn cva_profile_lengths_match() {
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let times = ANNUAL;
    let profile = uniform_profile(100.0, times);

    let result =
        compute_cva(&profile, &hazard, &discount, 0.40).expect("CVA computation should work");

    assert_eq!(result.epe_profile.len(), profile.times.len());
    assert_eq!(result.ene_profile.len(), profile.times.len());
}

#[test]
fn effective_epe_profile_is_non_decreasing() {
    // Effective EPE profile should be the running maximum of EPE
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let profile = exposure_fixture(
        &ANNUAL[..6],
        vec![100.0, 100.0, 200.0, 50.0, 150.0, 80.0],
        vec![100.0, 100.0, 200.0, 50.0, 150.0, 80.0],
        vec![0.0; 6],
    );

    let result =
        compute_cva(&profile, &hazard, &discount, 0.40).expect("CVA computation should work");

    // Running maximum over the full grid, scalar over the first year only.
    assert_eq!(
        result.effective_epe_profile,
        [
            (0.0, 100.0),
            (1.0, 100.0),
            (2.0, 200.0),
            (3.0, 200.0),
            (4.0, 200.0),
            (5.0, 200.0)
        ]
    );
    assert_eq!(result.effective_epe, 100.0);
}

#[test]
fn max_epe_equals_max_epe_in_deterministic_model() {
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let profile = exposure_fixture(
        &ANNUAL[..4],
        vec![100.0, 100.0, 300.0, 200.0],
        vec![100.0, 100.0, 300.0, 200.0],
        vec![0.0; 4],
    );

    let result =
        compute_cva(&profile, &hazard, &discount, 0.40).expect("CVA computation should work");

    assert!(
        (result.max_epe - 300.0).abs() < 1e-12,
        "Peak expected positive exposure should be 300, got {}",
        result.max_epe
    );
}

#[test]
fn cva_rejects_empty_profile() {
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let profile = exposure_fixture(&[], vec![], vec![], vec![]);

    let result = compute_cva(&profile, &hazard, &discount, 0.40);
    assert!(result.is_err(), "Should reject empty profile");
}

#[test]
fn cva_rejects_invalid_recovery_rate() {
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let profile = uniform_profile(100.0, &ANNUAL[..3]);

    assert!(compute_cva(&profile, &hazard, &discount, -0.1).is_err());
    assert!(compute_cva(&profile, &hazard, &discount, 1.5).is_err());
}

#[test]
fn cva_higher_hazard_gives_higher_cva() {
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;
    let profile = uniform_profile(1_000_000.0, times);

    let hazard_low = flat_hazard_curve(0.01);
    let hazard_high = flat_hazard_curve(0.05);

    let cva_low = compute_cva(&profile, &hazard_low, &discount, 0.40)
        .expect("should work")
        .cva;
    let cva_high = compute_cva(&profile, &hazard_high, &discount, 0.40)
        .expect("should work")
        .cva;
    assert!(
        (cva_low - 49452.61123812879).abs() < 1e-8,
        "expected 49452.61123812879 but got {}",
        cva_low
    );
    assert!(
        (cva_high - 206499.057302789).abs() < 1e-8,
        "expected 206499.057302789 but got {}",
        cva_high
    );

    assert!(
        cva_high > cva_low,
        "Higher hazard rate should give higher CVA: low={cva_low}, high={cva_high}"
    );
}

#[test]
fn cva_lower_recovery_gives_higher_cva() {
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;
    let profile = uniform_profile(1_000_000.0, times);

    let cva_high_r = compute_cva(&profile, &hazard, &discount, 0.60)
        .expect("should work")
        .cva;
    let cva_low_r = compute_cva(&profile, &hazard, &discount, 0.20)
        .expect("should work")
        .cva;
    assert!(
        (cva_low_r - 125910.97581653879).abs() < 1e-8,
        "expected 125910.97581653879 but got {}",
        cva_low_r
    );
    assert!(
        (cva_high_r - 62955.487908269395).abs() < 1e-8,
        "expected 62955.487908269395 but got {}",
        cva_high_r
    );

    assert!(
        cva_low_r > cva_high_r,
        "Lower recovery should give higher CVA: R=0.20 → {cva_low_r}, R=0.60 → {cva_high_r}"
    );
}

#[test]
fn cva_rejects_mismatched_epe_length() {
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let profile = exposure_fixture(
        &ANNUAL[..4],
        vec![100.0, 100.0, 200.0, 300.0],
        vec![100.0, 100.0, 200.0],
        vec![0.0; 4],
    );
    assert!(
        compute_cva(&profile, &hazard, &discount, 0.40).is_err(),
        "Should reject profile with mismatched EPE length"
    );
}

#[test]
fn cva_rejects_mismatched_ene_length() {
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let profile = exposure_fixture(
        &ANNUAL[..3],
        vec![100.0, 100.0, 200.0],
        vec![100.0, 100.0, 200.0],
        vec![0.0; 2],
    );
    assert!(
        compute_cva(&profile, &hazard, &discount, 0.40).is_err(),
        "Should reject profile with mismatched ENE length"
    );
}

#[test]
fn effective_epe_short_maturity() {
    // For a portfolio shorter than 1Y, normalization = maturity
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let times = &QUARTERLY[..3];
    let profile = uniform_profile(100.0, times);

    let result =
        compute_cva(&profile, &hazard, &discount, 0.40).expect("CVA computation should work");

    // EPE = 100, effective EPE running max = 100 at all points
    // integral = 100 × 0.25 + 100 × 0.25 = 50
    // normalization = min(1, 0.5) = 0.5
    // effective_epe = 50 / 0.5 = 100
    assert!(
        (result.effective_epe - 100.0).abs() < 1e-6,
        "For uniform EPE with short maturity, time-weighted avg should equal EPE, got {}",
        result.effective_epe
    );
}

fn uniform_ene_profile(mtm: f64, ene: f64, grid: &[(Date, f64)]) -> ExposureProfile {
    exposure_fixture(
        grid,
        vec![mtm; grid.len()],
        vec![0.0; grid.len()],
        vec![ene; grid.len()],
    )
}

#[test]
fn dva_zero_ene_gives_zero_dva() {
    // With ENE = 0, DVA = 0 regardless of own credit quality
    let own_hazard = flat_hazard_curve(0.05);
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;
    let profile = uniform_profile(1_000_000.0, times); // EPE only, ENE = 0

    let dva =
        compute_dva(&profile, &own_hazard, &discount, 0.40).expect("DVA computation should work");

    assert!(
        dva.abs() < 1e-12,
        "DVA with zero ENE should be zero, got {dva}"
    );
}

#[test]
fn dva_full_own_recovery_gives_zero_dva() {
    // With R_own = 1.0, LGD_own = 0 → DVA = 0
    let own_hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;
    let profile = uniform_ene_profile(-1_000_000.0, 1_000_000.0, times);

    let dva = compute_dva(&profile, &own_hazard, &discount, 1.0)
        .expect("DVA computation should work with R_own=1");

    assert!(
        dva.abs() < 1e-12,
        "DVA with 100% own recovery should be zero, got {dva}"
    );
}

#[test]
fn dva_positive_for_nonzero_ene_and_own_default_risk() {
    // Non-trivial case: positive ENE, positive own hazard rate
    let own_hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;
    let profile = uniform_ene_profile(-1_000_000.0, 1_000_000.0, times);

    let dva =
        compute_dva(&profile, &own_hazard, &discount, 0.40).expect("DVA computation should work");
    assert!(
        (dva - 94433.23186240409).abs() < 1e-8,
        "expected 94433.23186240409 but got {}",
        dva
    );

    assert!(
        dva > 0.0,
        "DVA should be positive for non-zero ENE and own hazard rate, got {dva}"
    );
}

#[test]
fn dva_analytical_check_with_flat_curves() {
    // For constant ENE, flat hazard rate λ_own, flat discount rate r:
    // DVA ≈ (1-R_own) × ENE × λ_own/(λ_own+r) × (1 - e^{-(λ_own+r)T})
    let lambda_own = 0.03;
    let r = 0.04;
    let recovery_own = 0.30;
    let ene = 500_000.0;
    let times = QUARTERLY;

    let own_hazard = flat_hazard_curve(lambda_own);
    let discount = flat_discount_curve(r);
    let profile = uniform_ene_profile(-500_000.0, ene, times);

    let dva = compute_dva(&profile, &own_hazard, &discount, recovery_own)
        .expect("DVA computation should work");

    assert!(
        (dva - 75512.36174698824).abs() < 1e-8,
        "expected 75512.36174698824 but got {}",
        dva
    );
    // Continuous limit for the same quarterly worksheet.
    let analytical = 75512.20443128857;
    let rel_error = (dva - analytical).abs() / analytical;
    assert!(
        rel_error < 0.02,
        "DVA numerical ({dva:.2}) should be close to analytical ({analytical:.2}), rel_error={rel_error:.6}"
    );
}

#[test]
fn dva_rejects_invalid_own_recovery_rate() {
    let own_hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let profile = uniform_ene_profile(-100.0, 100.0, &ANNUAL[..3]);

    assert!(compute_dva(&profile, &own_hazard, &discount, -0.1).is_err());
    assert!(compute_dva(&profile, &own_hazard, &discount, 1.5).is_err());
}

#[test]
fn fva_zero_funding_spread_gives_zero_fva() {
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;
    let profile = uniform_profile(1_000_000.0, times);

    let fva = compute_fva(&profile, &discount, 0.0, 0.0).expect("FVA computation should work");

    assert!(
        fva.abs() < 1e-12,
        "FVA with zero funding spread should be zero, got {fva}"
    );
}

#[test]
fn fva_positive_for_positive_exposure_and_spread() {
    // Positive EPE with positive funding spread → positive FVA (cost)
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;
    let profile = uniform_profile(1_000_000.0, times); // EPE only, ENE = 0

    let fva = compute_fva(&profile, &discount, 50.0, 50.0).expect("FVA computation should work");
    assert!(
        (fva - 43197.77315973679).abs() < 1e-8,
        "expected 43197.77315973679 but got {}",
        fva
    );

    assert!(
        fva > 0.0,
        "FVA should be positive for positive exposure with funding spread, got {fva}"
    );
}

#[test]
fn fva_negative_for_negative_exposure_and_benefit() {
    // Negative exposure (ENE only) with funding benefit → negative FVA (benefit)
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;
    let profile = uniform_ene_profile(-1_000_000.0, 1_000_000.0, times); // ENE only, EPE = 0

    let fva = compute_fva(&profile, &discount, 50.0, 50.0).expect("FVA computation should work");
    assert!(
        (fva - -43197.77315973679).abs() < 1e-8,
        "expected -43197.77315973679 but got {}",
        fva
    );

    assert!(
        fva < 0.0,
        "FVA should be negative for negative exposure with funding benefit, got {fva}"
    );
}

#[test]
fn standalone_fva_rejects_invalid_funding_spreads() {
    let discount = flat_discount_curve(0.03);
    let profile = uniform_profile(1_000_000.0, &ANNUAL[..3]);
    let cases = [
        (-1.0, 0.0, "funding_spread_bp"),
        (f64::NAN, 0.0, "funding_spread_bp"),
        (f64::INFINITY, 0.0, "funding_spread_bp"),
        (50.0, -1.0, "funding_benefit_bp"),
        (50.0, f64::NAN, "funding_benefit_bp"),
        (50.0, f64::INFINITY, "funding_benefit_bp"),
        (50.0, 50.1, "must not exceed"),
    ];

    for (cost, benefit, expected) in cases {
        let err = compute_fva(&profile, &discount, cost, benefit)
            .expect_err("standalone FVA must enforce FundingConfig spread validation");
        assert!(err.to_string().contains(expected), "{err}");
    }
}

#[test]
fn fva_analytical_check_with_flat_curves() {
    // For constant EPE, zero ENE, flat discount rate r, and funding spread s:
    // FVA = EPE × s × ∫₀ᵀ DF(t) dt = EPE × s × (1 - e^{-rT}) / r
    let r = 0.04;
    let epe = 1_000_000.0;
    let funding_spread_bp = 60.0; // 60 bp
    let times = QUARTERLY;

    let discount = flat_discount_curve(r);
    let profile = uniform_profile(epe, times);

    let fva = compute_fva(&profile, &discount, funding_spread_bp, funding_spread_bp)
        .expect("FVA computation should work");

    // Analytical: EPE × s × (1 - e^{-rT}) / r
    assert!(
        (fva - 49452.405193909726).abs() < 1e-8,
        "expected 49452.405193909726 but got {}",
        fva
    );
    let analytical = 49451.9930946541;
    let rel_error = (fva - analytical).abs() / analytical;
    assert!(
        rel_error < 0.03,
        "FVA numerical ({fva:.2}) should be close to analytical ({analytical:.2}), rel_error={rel_error:.6}"
    );
}

#[test]
fn bilateral_cva_equals_cva_minus_dva() {
    let counterparty_hazard = flat_hazard_curve(0.02);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.04);
    let times = HALF_YEARLY;

    // Profile with both EPE and ENE
    let profile = exposure_fixture(
        times,
        vec![500_000.0; times.len()],
        vec![800_000.0; times.len()],
        vec![300_000.0; times.len()],
    );

    let result = compute_bilateral_xva(
        &profile,
        &counterparty_hazard,
        &own_hazard,
        &discount,
        0.40,
        0.40,
        None, // no FVA
    )
    .expect("Bilateral XVA should compute");

    let dva = result.dva.expect("DVA should be computed");
    let total = result.total_xva;
    assert!(
        (result.cva - 63299.10444153108).abs() < 1e-8,
        "expected 63299.10444153108 but got {}",
        result.cva
    );
    assert!(
        (dva - 35605.3753641342).abs() < 1e-8,
        "expected 35605.3753641342 but got {}",
        dva
    );
    assert!(
        (total - 27693.729077396893).abs() < 1e-10,
        "expected 27693.729077396893 but got {}",
        total
    );
    assert!(result.mva.is_none() && result.fva.is_none());

    // DVA should be positive (there is ENE and own default risk)
    assert!(dva > 0.0, "DVA should be positive, got {dva}");

    // Bilateral should be less than unilateral CVA (DVA offsets)
    assert!(
        total < result.cva,
        "Total XVA ({total:.2}) should be less than unilateral CVA ({:.2}) when DVA is the only other leg",
        result.cva
    );
}

#[test]
fn bilateral_xva_with_fva() {
    let counterparty_hazard = flat_hazard_curve(0.02);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.04);
    let times = HALF_YEARLY;

    let profile = exposure_fixture(
        times,
        vec![500_000.0; times.len()],
        vec![800_000.0; times.len()],
        vec![300_000.0; times.len()],
    );

    let funding = FundingConfig {
        funding_spread_bp: 50.0,
        funding_benefit_bp: Some(30.0),
        ..Default::default()
    };

    let result = compute_bilateral_xva(
        &profile,
        &counterparty_hazard,
        &own_hazard,
        &discount,
        0.40,
        0.40,
        Some(&funding),
    )
    .expect("Bilateral XVA with FVA should compute");

    let dva = result.dva.expect("DVA should be computed");
    let fva = result.fva.expect("FVA should be computed");
    let total = result.total_xva;
    assert!(
        (result.cva - 63299.10444153108).abs() < 1e-8,
        "expected 63299.10444153108 but got {}",
        result.cva
    );
    assert!(
        (dva - 35605.3753641342).abs() < 1e-8,
        "expected 35605.3753641342 but got {}",
        dva
    );
    assert!(
        (fva - 20440.506145092266).abs() < 1e-8,
        "expected 20440.506145092266 but got {}",
        fva
    );
    assert!(
        (total - 48134.23522248916).abs() < 1e-10,
        "expected 48134.23522248916 but got {}",
        total
    );

    // No IM profile supplied, so MVA is not computed.
    assert!(
        result.mva.is_none(),
        "MVA should be None without an IM profile"
    );

    // FVA should be positive since EPE > ENE and funding_spread > funding_benefit
    assert!(fva > 0.0, "FVA should be positive, got {fva}");
}

#[test]
fn xva_rows_and_totals_match_independent_act360_worksheet() {
    let counterparty_hazard = flat_hazard_curve(0.02);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.04);
    let times = HALF_YEARLY;
    let profile = exposure_fixture(
        times,
        vec![
            490000.0, 490000.0, 480000.0, 470000.0, 460000.0, 450000.0, 440000.0, 430000.0,
            420000.0, 410000.0, 400000.0, 390000.0, 380000.0, 370000.0, 360000.0, 350000.0,
            340000.0, 330000.0, 320000.0, 310000.0, 300000.0,
        ],
        vec![
            785000.0, 785000.0, 770000.0, 755000.0, 740000.0, 725000.0, 710000.0, 695000.0,
            680000.0, 665000.0, 650000.0, 635000.0, 620000.0, 605000.0, 590000.0, 575000.0,
            560000.0, 545000.0, 530000.0, 515000.0, 500000.0,
        ],
        vec![
            305000.0, 305000.0, 310000.0, 315000.0, 320000.0, 325000.0, 330000.0, 335000.0,
            340000.0, 345000.0, 350000.0, 355000.0, 360000.0, 365000.0, 370000.0, 375000.0,
            380000.0, 385000.0, 390000.0, 395000.0, 400000.0,
        ],
    );
    let funding = FundingConfig {
        funding_spread_bp: 50.0,
        funding_benefit_bp: Some(30.0),
        ..Default::default()
    };

    // Unilateral CVA: rows only for the CVA leg, unit survival weight.
    let unilateral =
        compute_cva(&profile, &counterparty_hazard, &discount, 0.40).expect("CVA should compute");
    assert_eq!(unilateral.cva_rows.len(), profile.times.len());
    assert!(unilateral.dva_rows.is_none() && unilateral.fva_rows.is_none());
    assert!(unilateral.cva_rows.iter().all(|r| r.survival_weight == 1.0));

    let result = compute_bilateral_xva(
        &profile,
        &counterparty_hazard,
        &own_hazard,
        &discount,
        0.40,
        0.35,
        Some(&funding),
    )
    .expect("bilateral XVA should compute");

    // The 45-digit reference uses continuous survival and discount factors
    // tabulated on the ACT/360 grid. Endpoint averages weight each credit
    // probability increment and funding interval. See tests/fixtures/xva.md.
    use crate::xva::types::{CreditXvaRow, FundingXvaRow};
    #[derive(serde::Deserialize)]
    struct Rows {
        unilateral: Vec<CreditXvaRow>,
        cva: Vec<CreditXvaRow>,
        dva: Vec<CreditXvaRow>,
        fva: Vec<FundingXvaRow>,
    }
    let reference: Rows =
        serde_json::from_str(include_str!("../../../tests/fixtures/xva_rows.json"))
            .expect("XVA worksheet");
    fn near(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= 1e-12 * expected.abs().max(1.0),
            "{actual} vs {expected}"
        );
    }
    for (rows, targets) in [
        (&unilateral.cva_rows, &reference.unilateral),
        (&result.cva_rows, &reference.cva),
        (result.dva_rows.as_ref().expect("DVA rows"), &reference.dva),
    ] {
        assert_eq!(rows.len(), 21);
        assert_eq!(targets.len(), 21);
        for (row, expected) in rows.iter().zip(targets) {
            assert_eq!(row.time, expected.time);
            near(row.discount_factor, expected.discount_factor);
            near(row.survival_probability, expected.survival_probability);
            near(
                row.marginal_default_probability,
                expected.marginal_default_probability,
            );
            near(row.exposure_mid, expected.exposure_mid);
            near(row.discount_factor_mid, expected.discount_factor_mid);
            near(row.survival_weight, expected.survival_weight);
            near(row.loss_given_default, expected.loss_given_default);
            near(row.contribution, expected.contribution);
        }
    }
    let rows = result.fva_rows.as_ref().expect("FVA rows");
    assert_eq!(rows.len(), 21);
    assert_eq!(reference.fva.len(), 21);
    for (row, expected) in rows.iter().zip(&reference.fva) {
        assert_eq!(row.time, expected.time);
        near(row.dt, expected.dt);
        near(row.discount_factor, expected.discount_factor);
        near(row.epe_mid, expected.epe_mid);
        near(row.ene_mid, expected.ene_mid);
        near(row.discount_factor_mid, expected.discount_factor_mid);
        near(row.joint_survival_mid, expected.joint_survival_mid);
        near(row.funding_spread, expected.funding_spread);
        near(row.funding_benefit_spread, expected.funding_benefit_spread);
        near(row.contribution, expected.contribution);
    }
    assert!(
        (unilateral.cva - 59953.283618112175).abs() < 1e-8,
        "expected 59953.283618112175 but got {}",
        unilateral.cva
    );
    assert!(
        (result.cva - 53138.77711041981).abs() < 1e-8,
        "expected 53138.77711041981 but got {}",
        result.cva
    );
    assert!(
        (result.dva.expect("DVA") - 44075.94328864691).abs() < 1e-8,
        "expected 44075.94328864691 but got {}",
        result.dva.expect("DVA")
    );
    assert!(
        (result.fva.expect("FVA") - 15360.30014490997).abs() < 1e-8,
        "expected 15360.30014490997 but got {}",
        result.fva.expect("FVA")
    );
    assert!(
        (result.total_xva - 24423.13396668287).abs() < 1e-8,
        "expected 24423.13396668287 but got {}",
        result.total_xva
    );

    let json = serde_json::to_string(&result).expect("serialize");
    let back: XvaResult = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back.cva_rows.len(), profile.times.len());
    assert_eq!(
        back.dva_rows.map(|rows| rows.len()),
        Some(profile.times.len())
    );
    assert_eq!(
        back.fva_rows.map(|rows| rows.len()),
        Some(profile.times.len())
    );
}

fn external_im_profile(grid: &[(Date, f64)], values: &[f64]) -> ImProfile {
    let as_of = time::macros::date!(2025 - 01 - 01);
    ImProfile {
        as_of,
        currency: Currency::USD,
        basis: ImProjectionBasis::External {
            source_id: "synthetic-im-profile".into(),
            netting_set: crate::types::NettingSetId::bilateral("test-dealer", "test-agreement"),
        },
        dates: grid.iter().map(|(d, _)| *d).collect(),
        im_values: values.to_vec(),
    }
}

#[test]
fn bilateral_xva_includes_mva_in_total() {
    let counterparty_hazard = flat_hazard_curve(0.02);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.04);
    let times = HALF_YEARLY;
    let profile = uniform_profile(1_000_000.0, times);

    let im_profile = external_im_profile(times, &[2_000_000.0; 21]);
    let funding = FundingConfig {
        funding_spread_bp: 50.0,
        funding_benefit_bp: Some(30.0),
        im_profile: Some(im_profile),
        margin_funding_spread: Some(MarginFundingSpread::Flat { spread_bp: 50.0 }),
    };

    let result = compute_bilateral_xva(
        &profile,
        &counterparty_hazard,
        &own_hazard,
        &discount,
        0.40,
        0.40,
        Some(&funding),
    )
    .expect("Bilateral XVA with MVA should compute");

    let dva = result.dva.expect("DVA");
    let fva = result.fva.expect("FVA");
    let mva = result
        .mva
        .expect("MVA should be computed when im_profile is set");
    let total = result.total_xva;

    assert!(
        mva > 0.0,
        "MVA should be a positive funding cost, got {mva}"
    );
    assert!(
        (result.cva - 79123.88055191386).abs() < 1e-8,
        "expected 79123.88055191386 but got {}",
        result.cva
    );
    assert!((dva - 0.0).abs() < 1e-8, "expected 0.0 but got {}", dva);
    assert!(
        (fva - 32968.55829853591).abs() < 1e-8,
        "expected 32968.55829853591 but got {}",
        fva
    );
    assert!(
        (mva - 65037.39094052983).abs() < 1e-8,
        "expected 65037.39094052983 but got {}",
        mva
    );
    assert!(
        (total - 177129.8297909796).abs() < 1e-10,
        "expected 177129.8297909796 but got {}",
        total
    );
}

#[test]
fn bilateral_xva_mva_uses_joint_survival() {
    // The bilateral engine conditions IM funding on neither party having
    // defaulted, so its MVA must be strictly below the standalone
    // (own-survival-only) figure whenever the counterparty can default.
    let counterparty_hazard = flat_hazard_curve(0.05);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.02);
    let times = ANNUAL;
    let profile = uniform_profile(1_000_000.0, times);

    let im_profile = external_im_profile(times, &[5_000_000.0; 11]);
    let funding = FundingConfig {
        funding_spread_bp: 80.0,
        funding_benefit_bp: None,
        im_profile: Some(im_profile.clone()),
        margin_funding_spread: Some(MarginFundingSpread::Flat { spread_bp: 80.0 }),
    };

    let bilateral_mva = compute_bilateral_xva(
        &profile,
        &counterparty_hazard,
        &own_hazard,
        &discount,
        0.40,
        0.40,
        Some(&funding),
    )
    .expect("should compute")
    .mva
    .expect("MVA");

    let standalone_mva = crate::xva::mva::compute_mva(
        &im_profile,
        &MarginFundingSpread::Flat { spread_bp: 80.0 },
        &discount,
        Some(&own_hazard),
    )
    .expect("standalone MVA")
    .mva;
    assert!(
        (bilateral_mva - 249463.50927129836).abs() < 1e-8,
        "expected 249463.50927129836 but got {}",
        bilateral_mva
    );
    assert!(
        (standalone_mva - 310497.1118606155).abs() < 1e-8,
        "expected 310497.1118606155 but got {}",
        standalone_mva
    );

    assert!(
        bilateral_mva < standalone_mva,
        "joint-survival MVA ({bilateral_mva:.2}) should be below own-survival-only \
         MVA ({standalone_mva:.2})"
    );
    assert!(bilateral_mva > 0.0);
}

#[test]
fn bilateral_xva_uses_the_elected_margin_spread() {
    let counterparty_hazard = flat_hazard_curve(0.02);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.02);
    let times = &HALF_YEARLY[..9];
    let profile = uniform_profile(500_000.0, times);
    let im_profile = external_im_profile(times, &[1_000_000.0; 9]);

    let mva_of = |spread_bp: f64| {
        let funding = FundingConfig {
            funding_spread_bp: 40.0,
            funding_benefit_bp: None,
            im_profile: Some(im_profile.clone()),
            margin_funding_spread: Some(MarginFundingSpread::Flat { spread_bp }),
        };
        compute_bilateral_xva(
            &profile,
            &counterparty_hazard,
            &own_hazard,
            &discount,
            0.40,
            0.40,
            Some(&funding),
        )
        .expect("should compute")
        .mva
        .expect("MVA")
    };

    let full = mva_of(40.0);
    let half = mva_of(20.0);
    assert!(
        (full - 13764.534916832012).abs() < 1e-9,
        "expected 13764.534916832012 but got {}",
        full
    );
    assert!(
        (half - 6882.267458416006).abs() < 1e-9,
        "expected 6882.267458416006 but got {}",
        half
    );
}

#[test]
fn bilateral_xva_rejects_invalid_im_profile() {
    let counterparty_hazard = flat_hazard_curve(0.02);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.02);
    let times = &ANNUAL[..5];
    let profile = uniform_profile(500_000.0, times);

    let funding = FundingConfig {
        funding_spread_bp: 40.0,
        funding_benefit_bp: None,
        im_profile: Some(external_im_profile(
            &ANNUAL[..5],
            &[1.0, -1.0, 2.0, 2.0, 2.0],
        )),
        margin_funding_spread: Some(MarginFundingSpread::Flat { spread_bp: 40.0 }),
    };

    assert!(
        compute_bilateral_xva(
            &profile,
            &counterparty_hazard,
            &own_hazard,
            &discount,
            0.40,
            0.40,
            Some(&funding),
        )
        .is_err(),
        "a negative IM value must fail closed"
    );
}

#[test]
fn bilateral_xva_rejects_invalid_direct_funding_config() {
    let counterparty_hazard = flat_hazard_curve(0.02);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.02);
    let profile = uniform_profile(500_000.0, &ANNUAL[..3]);
    let funding = FundingConfig {
        funding_spread_bp: -1.0,
        ..Default::default()
    };

    assert!(
        compute_bilateral_xva(
            &profile,
            &counterparty_hazard,
            &own_hazard,
            &discount,
            0.40,
            0.40,
            Some(&funding),
        )
        .is_err(),
        "direct Rust callers must not bypass FundingConfig validation"
    );
}

#[test]
fn bilateral_xva_rejects_im_horizon_mismatch() {
    let counterparty_hazard = flat_hazard_curve(0.02);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.02);
    let profile = uniform_profile(500_000.0, &ANNUAL[..3]);
    let funding = FundingConfig {
        funding_spread_bp: 40.0,
        im_profile: Some(external_im_profile(IM_YEARS, &[100_000.0, 100_000.0, 0.0])),
        margin_funding_spread: Some(MarginFundingSpread::Flat { spread_bp: 40.0 }),
        ..Default::default()
    };

    assert!(
        compute_bilateral_xva(
            &profile,
            &counterparty_hazard,
            &own_hazard,
            &discount,
            0.40,
            0.40,
            Some(&funding),
        )
        .is_err(),
        "IM and exposure profiles must terminate at the same horizon"
    );
}

#[test]
fn bilateral_dva_uses_exposed_ene_with_or_without_im_funding() {
    let counterparty_hazard = flat_hazard_curve(0.02);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.02);
    let profile = uniform_ene_profile(-1_000_000.0, 1_000_000.0, &ANNUAL[..4]);

    let without_im = compute_bilateral_xva(
        &profile,
        &counterparty_hazard,
        &own_hazard,
        &discount,
        0.40,
        0.40,
        None,
    )
    .expect("bilateral XVA without IM")
    .dva
    .expect("DVA");

    let funding = FundingConfig {
        funding_spread_bp: 40.0,
        im_profile: Some(external_im_profile(
            IM_YEARS,
            &[250_000.0, 250_000.0, 750_000.0],
        )),
        margin_funding_spread: Some(MarginFundingSpread::Flat { spread_bp: 40.0 }),
        ..Default::default()
    };
    let with_im = compute_bilateral_xva(
        &profile,
        &counterparty_hazard,
        &own_hazard,
        &discount,
        0.40,
        0.40,
        Some(&funding),
    )
    .expect("bilateral XVA with IM")
    .dva
    .expect("DVA");

    assert!(
        (without_im - 48703.661471251035).abs() < 1e-8,
        "expected 48703.661471251035 but got {}",
        without_im
    );
    assert!(
        (with_im - 48703.661471251035).abs() < 1e-8,
        "expected 48703.661471251035 but got {}",
        with_im
    );

    assert_eq!(with_im, without_im);
}

#[test]
fn bilateral_dva_with_surviving_counterparty_matches_unilateral() {
    let no_counterparty_default = flat_hazard_curve(0.0);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.02);
    let profile = uniform_ene_profile(-1_000_000.0, 1_000_000.0, &ANNUAL[..4]);

    let unilateral =
        compute_dva(&profile, &own_hazard, &discount, 0.40).expect("unilateral DVA should compute");
    let no_im_bilateral = compute_bilateral_xva(
        &profile,
        &no_counterparty_default,
        &own_hazard,
        &discount,
        0.40,
        0.40,
        None,
    )
    .expect("bilateral XVA without IM")
    .dva
    .expect("DVA");

    let funding = FundingConfig {
        funding_spread_bp: 0.0,
        im_profile: Some(external_im_profile(IM_YEARS, &[1_000_000.0; 3])),
        margin_funding_spread: Some(MarginFundingSpread::Flat { spread_bp: 0.0 }),
        ..Default::default()
    };
    let funded_bilateral = compute_bilateral_xva(
        &profile,
        &no_counterparty_default,
        &own_hazard,
        &discount,
        0.40,
        0.40,
        Some(&funding),
    )
    .expect("bilateral XVA with IM")
    .dva
    .expect("DVA");
    assert!(
        (unilateral - 50144.29279472939).abs() < 1e-8,
        "expected 50144.29279472939 but got {}",
        unilateral
    );

    assert_eq!(no_im_bilateral, unilateral);
    assert_eq!(funded_bilateral, unilateral);
}

#[test]
fn xva_result_requires_total_and_allows_optional_mva() {
    let minimal = r#"{
        "cva": 100.0,
        "total_xva": 100.0,
        "epe_profile": [[1.0, 10.0]],
        "ene_profile": [[1.0, 0.0]],
        "max_epe": 10.0,
        "effective_epe_profile": [[1.0, 10.0]],
        "effective_epe": 10.0
    }"#;
    let parsed: XvaResult = serde_json::from_str(minimal).expect("minimal payload should parse");
    assert!(parsed.mva.is_none());
    assert_eq!(parsed.total_xva, 100.0);

    // And unset optionals stay off the wire.
    let json = serde_json::to_string(&parsed).expect("serialize");
    assert!(!json.contains("mva"), "unset mva should be skipped: {json}");
    assert!(json.contains("total_xva"), "total_xva is required: {json}");

    let missing_total = minimal.replace("\n        \"total_xva\": 100.0,", "");
    assert!(
        serde_json::from_str::<XvaResult>(&missing_total).is_err(),
        "total_xva must be required"
    );

    // schema-rejection-test: the superseded aggregate key must stay invalid.
    let retired_bilateral = minimal.replace(
        "\n        \"total_xva\": 100.0,",
        "\n        \"bilateral_cva\": 100.0,\n        \"total_xva\": 100.0,",
    );
    assert!(
        serde_json::from_str::<XvaResult>(&retired_bilateral).is_err(),
        "the retired bilateral_cva key must be rejected"
    );
}

#[test]
fn bilateral_xva_symmetric_funding() {
    // Test that FundingConfig with None benefit defaults to symmetric
    let counterparty_hazard = flat_hazard_curve(0.02);
    let own_hazard = flat_hazard_curve(0.03);
    let discount = flat_discount_curve(0.04);
    let times = HALF_YEARLY;

    let profile = uniform_profile(1_000_000.0, times);

    let funding_symmetric = FundingConfig {
        funding_spread_bp: 50.0,
        funding_benefit_bp: None, // defaults to 50.0
        ..Default::default()
    };

    let funding_explicit = FundingConfig {
        funding_spread_bp: 50.0,
        funding_benefit_bp: Some(50.0),
        ..Default::default()
    };

    let result_sym = compute_bilateral_xva(
        &profile,
        &counterparty_hazard,
        &own_hazard,
        &discount,
        0.40,
        0.40,
        Some(&funding_symmetric),
    )
    .expect("Should compute");

    let result_exp = compute_bilateral_xva(
        &profile,
        &counterparty_hazard,
        &own_hazard,
        &discount,
        0.40,
        0.40,
        Some(&funding_explicit),
    )
    .expect("Should compute");

    let fva_sym = result_sym.fva.expect("FVA should be computed");
    let fva_exp = result_exp.fva.expect("FVA should be computed");
    assert!(
        (fva_sym - 32968.55829853591).abs() < 1e-8,
        "expected 32968.55829853591 but got {}",
        fva_sym
    );
    assert!(
        (fva_exp - 32968.55829853591).abs() < 1e-8,
        "expected 32968.55829853591 but got {}",
        fva_exp
    );
    assert!(
        (fva_sym - fva_exp).abs() < 1e-12,
        "Symmetric FVA ({fva_sym}) should equal explicit ({fva_exp})"
    );
}

#[test]
fn bilateral_xva_applies_first_to_default_weighting() {
    let counterparty_hazard = flat_hazard_curve(0.08);
    let own_hazard = flat_hazard_curve(0.12);
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;

    let profile = exposure_fixture(
        times,
        vec![250_000.0; times.len()],
        vec![800_000.0; times.len()],
        vec![500_000.0; times.len()],
    );

    let funding = FundingConfig {
        funding_spread_bp: 60.0,
        funding_benefit_bp: Some(40.0),
        ..Default::default()
    };

    let unilateral_cva = compute_cva(&profile, &counterparty_hazard, &discount, 0.40)
        .expect("unilateral CVA should compute")
        .cva;
    let unilateral_dva =
        compute_dva(&profile, &own_hazard, &discount, 0.35).expect("unilateral DVA should compute");
    let standalone_fva =
        compute_fva(&profile, &discount, 60.0, 40.0).expect("standalone FVA should compute");

    let bilateral = compute_bilateral_xva(
        &profile,
        &counterparty_hazard,
        &own_hazard,
        &discount,
        0.40,
        0.35,
        Some(&funding),
    )
    .expect("bilateral XVA should compute");

    let bilateral_dva = bilateral.dva.expect("DVA should be populated");
    let bilateral_fva = bilateral.fva.expect("FVA should be populated");
    assert!(
        (bilateral.cva - 150216.71387050967).abs() < 1e-8,
        "expected 150216.71387050967 but got {}",
        bilateral.cva
    );
    assert!(
        (bilateral_dva - 152538.43254467085).abs() < 1e-8,
        "expected 152538.43254467085 but got {}",
        bilateral_dva
    );
    assert!(
        (unilateral_cva - 232881.3626878831).abs() < 1e-8,
        "expected 232881.3626878831 but got {}",
        unilateral_cva
    );
    assert!(
        (unilateral_dva - 201974.7982162172).abs() < 1e-8,
        "expected 201974.7982162172 but got {}",
        unilateral_dva
    );
    assert!(
        (standalone_fva - 24190.752969452602).abs() < 1e-8,
        "expected 24190.752969452602 but got {}",
        standalone_fva
    );
    assert!(
        (bilateral_fva - 10954.762454388148).abs() < 1e-8,
        "expected 10954.762454388148 but got {}",
        bilateral_fva
    );

    assert!(
        bilateral.cva < unilateral_cva,
        "First-to-default weighting should reduce bilateral CVA component: bilateral={} unilateral={}",
        bilateral.cva,
        unilateral_cva
    );
    assert!(
        bilateral_dva < unilateral_dva,
        "First-to-default weighting should reduce bilateral DVA component: bilateral={} unilateral={}",
        bilateral_dva,
        unilateral_dva
    );
    assert!(
        bilateral_fva.abs() < standalone_fva.abs(),
        "Joint-survival weighting should reduce FVA magnitude: bilateral={} standalone={}",
        bilateral_fva,
        standalone_fva
    );
}

#[test]
fn xva_result_serde_roundtrip_with_optional_fields() {
    // Ensure optional legs and the required total survive round-tripping.
    let hazard = flat_hazard_curve(0.02);
    let discount = flat_discount_curve(0.03);
    let times = HALF_YEARLY;
    let profile = uniform_profile(1_000_000.0, times);

    let result =
        compute_cva(&profile, &hazard, &discount, 0.40).expect("CVA computation should work");

    let json = serde_json::to_string(&result).expect("Should serialize");
    let deserialized: XvaResult = serde_json::from_str(&json).expect("Should deserialize");
    assert!(
        (result.cva - 94433.23186240409).abs() < 1e-8,
        "expected 94433.23186240409 but got {}",
        result.cva
    );

    assert!(
        (deserialized.cva - result.cva).abs() < 1e-12,
        "CVA should survive roundtrip"
    );
    assert!(deserialized.dva.is_none());
    assert!(deserialized.fva.is_none());
    assert_eq!(deserialized.total_xva, result.total_xva);
}

/// Host fixture pinned identically by the Python and WASM binding tests:
/// flat 2% Act/365F hazard, unit discounting, EPE 1e6 and ENE 5e5 on annual
/// dates over two years.
#[test]
fn unilateral_legs_match_closed_forms_on_the_host_fixture() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let profile = ExposureProfile {
        as_of,
        currency: Currency::USD,
        basis: crate::xva::types::ExposureBasis::External {
            source_id: "host-grid".into(),
            policy_id: "unsecured".into(),
        },
        dates: vec![
            as_of,
            time::macros::date!(2026 - 01 - 01),
            time::macros::date!(2027 - 01 - 01),
        ],
        times: vec![0.0, 1.0, 2.0],
        mtm_values: vec![1e6; 3],
        epe: vec![1e6; 3],
        ene: vec![5e5; 3],
        diagnostics: crate::xva::types::ExposureDiagnostics {
            total_time_points: 3,
            ..Default::default()
        },
    };
    let hazard = HazardCurve::builder("CPTY")
        .base_date(as_of)
        .knots([(30.0, 0.02)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard curve");
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (5.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let cva = compute_cva(&profile, &hazard, &discount, 0.40).expect("cva");
    assert!((cva.cva - 23_526.336_508_606).abs() < 1e-6);

    let dva = compute_dva(&profile, &hazard, &discount, 0.40).expect("dva");
    assert!(
        (dva - 11763.168254303047).abs() < 1e-6,
        "expected 11763.168254303047 but got {}",
        dva
    );

    let fva = compute_fva(&profile, &discount, 50.0, 25.0).expect("fva");
    assert!((fva - 7_500.0).abs() < 1e-6, "{fva}");
    assert!(compute_fva(&profile, &discount, 25.0, 50.0).is_err());
    assert!(compute_cva(&profile, &hazard, &discount, 1.5).is_err());
}

#[test]
fn h13c_xva_rejects_mismatched_curve_currency_and_future_base_dates() {
    let as_of = date!(2025 - 01 - 01);
    let profile = ExposureProfile {
        as_of,
        currency: Currency::USD,
        basis: crate::xva::types::ExposureBasis::External {
            source_id: "currency-check".into(),
            policy_id: "unsecured".into(),
        },
        dates: vec![as_of, date!(2026 - 01 - 01)],
        times: vec![0.0, 1.0],
        mtm_values: vec![1e6, 1e6],
        epe: vec![1e6, 1e6],
        ene: vec![5e5, 5e5],
        diagnostics: crate::xva::types::ExposureDiagnostics {
            total_time_points: 2,
            ..Default::default()
        },
    };
    let usd_discount = DiscountCurve::flat(
        "USD-OIS",
        as_of,
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("usd discount");
    let usd_hazard = HazardCurve::builder("CPTY-USD")
        .base_date(as_of)
        .currency(Currency::USD)
        .knots([(30.0, 0.02)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("usd hazard");
    compute_cva(&profile, &usd_hazard, &usd_discount, 0.40).expect("matching USD currency passes");

    // Hazard curve tagged EUR rejected on USD profile with explicit currency diagnostic.
    let eur_hazard = HazardCurve::builder("CPTY-EUR")
        .base_date(as_of)
        .currency(Currency::EUR)
        .knots([(30.0, 0.02)])
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("eur hazard");
    let err = compute_cva(&profile, &eur_hazard, &usd_discount, 0.40)
        .expect_err("EUR hazard curve must be rejected on USD profile");
    assert!(
        err.to_string().contains("EUR") && err.to_string().contains("USD"),
        "expected currency mismatch error: {err}"
    );

    // Discount curve with EUR RateCalibrationRecipe rejected on USD profile.
    let eur_recipe: finstack_quant_core::market_data::term_structures::RateCalibrationRecipe =
        serde_json::from_value(serde_json::json!({
            "execution": "benchmark",
            "currency": "EUR",
            "method": "bootstrap",
            "curve_day_count": "act_365f",
            "ois_compounding": null,
            "role": { "discount": { "projection_curve_id": "EUR-ESTR" } },
            "quotes": []
        }))
        .expect("rate calibration recipe");
    let eur_discount = DiscountCurve::builder("EUR-ESTR")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .rate_calibration(eur_recipe)
        .build()
        .expect("eur calibrated discount");
    let err = compute_cva(&profile, &usd_hazard, &eur_discount, 0.40)
        .expect_err("EUR calibrated discount curve must be rejected on USD profile");
    assert!(
        err.to_string().contains("EUR") && err.to_string().contains("USD"),
        "expected currency mismatch error: {err}"
    );

    // Hazard curve with conflicting direct USD currency vs EUR calibration recipe must be rejected.
    let pillar_date = date!(2026 - 01 - 01);
    let recipe_input = finstack_quant_core::market_data::term_structures::HazardCalibrationInput {
        quote: serde_json::json!({
            "type": "cds_par_spread",
            "id": "CDS-1Y",
            "entity": "ACME",
            "convention": { "currency": "EUR", "doc_clause": "isda_cr" },
            "recovery_rate": 0.4,
            "spread_bp": 120.0,
            "pillar": { "date": pillar_date }
        }),
        pillar_date,
        pillar_time: 1.0,
    };
    let eur_hazard_recipe =
        finstack_quant_core::market_data::term_structures::HazardCalibrationRecipe::new(
            finstack_quant_core::market_data::term_structures::HazardCalibrationOrigin::Benchmark,
            serde_json::json!({"curve_id": "USD-CONFLICT", "currency": "EUR"}),
            vec![recipe_input.clone()],
            vec![recipe_input],
            serde_json::json!({}),
        )
        .expect("hazard calibration recipe");
    let conflicting_hazard = HazardCurve::builder("USD-CONFLICT")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .recovery_rate(0.40)
        .currency(Currency::USD)
        .knots([(1.0, 0.02)])
        .hazard_calibration(eur_hazard_recipe.clone())
        .build()
        .expect("conflicting hazard curve");
    let err = compute_cva(&profile, &conflicting_hazard, &usd_discount, 0.40)
        .expect_err("USD hazard curve with EUR calibration recipe must be rejected");
    assert!(
        err.to_string().contains("conflicting")
            && err.to_string().contains("USD")
            && err.to_string().contains("EUR"),
        "expected conflicting currency error: {err}"
    );

    // Hazard curve without direct currency still enforces EUR calibration recipe against USD profile.
    let calibration_only_hazard = HazardCurve::builder("EUR-RECIPE-ONLY")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .recovery_rate(0.40)
        .knots([(1.0, 0.02)])
        .hazard_calibration(eur_hazard_recipe)
        .build()
        .expect("calibration-only hazard curve");
    let err = compute_cva(&profile, &calibration_only_hazard, &usd_discount, 0.40)
        .expect_err("EUR calibration-only hazard curve must be rejected on USD profile");
    assert!(
        err.to_string().contains("EUR") && err.to_string().contains("USD"),
        "expected currency mismatch error: {err}"
    );

    // Future base date yields distinct base-date diagnostic on both curve types.
    let future_discount = DiscountCurve::flat(
        "USD-FUTURE",
        date!(2025 - 02 - 01),
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("future discount");
    let err = compute_cva(&profile, &usd_hazard, &future_discount, 0.40)
        .expect_err("future discount curve base date must be rejected");
    assert!(err.to_string().contains("base date"), "{err}");

    let future_hazard = HazardCurve::flat(
        "CPTY-FUTURE",
        date!(2025 - 02 - 01),
        0.02,
        0.40,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("future hazard");
    let err = compute_cva(&profile, &future_hazard, &usd_discount, 0.40)
        .expect_err("future hazard curve base date must be rejected");
    assert!(err.to_string().contains("base date"), "{err}");
}

#[test]
fn h15_xva_internal_kernels_reject_empty_and_mismatched_slices() {
    // integrate_credit_leg: empty & mismatched lengths return Err instead of panicking.
    assert!(integrate_credit_leg(&[], &[], 0.6, &[], &[], &[]).is_err());
    assert!(
        integrate_credit_leg(
            &[0.0, 1.0],
            &[10.0],
            0.6,
            &[1.0, 0.9],
            &[1.0, 0.9],
            &[1.0, 1.0]
        )
        .is_err()
    );

    let empty_profile = ExposureProfile {
        as_of: date!(2025 - 01 - 01),
        currency: Currency::USD,
        basis: crate::xva::types::ExposureBasis::External {
            source_id: "empty".into(),
            policy_id: "test".into(),
        },
        dates: vec![],
        times: vec![],
        mtm_values: vec![],
        epe: vec![],
        ene: vec![],
        diagnostics: Default::default(),
    };
    let discount = DiscountCurve::flat(
        "USD-OIS",
        date!(2025 - 01 - 01),
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("discount");
    let hazard = HazardCurve::flat(
        "CPTY",
        date!(2025 - 01 - 01),
        0.02,
        0.40,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("hazard");
    assert!(compute_cva(&empty_profile, &hazard, &discount, 0.40).is_err());
    assert!(compute_fva(&empty_profile, &discount, 50.0, 25.0).is_err());
}
