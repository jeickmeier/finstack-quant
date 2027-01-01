//! Monthly SMM/MDR conversion and lognormal shock expectation helpers.

use finstack_quant_cashflows::builder::annual_to_monthly;
use finstack_quant_core::math::{
    elementary,
    integration::gauss_legendre_adaptive_components,
    special_functions::{norm_cdf, norm_pdf},
};
use finstack_quant_core::{Error, Result, validation};
/// Normal-factor quadrature controls for a monthly default or prepayment expectation.
#[derive(
    Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct MonthlyControls {
    /// Positive symmetric limit in standard deviations.
    pub cutoff: f64,
    /// Maximum omitted two-sided probability in (0,1).
    pub tail_budget: f64,
    /// Gauss–Legendre nodes per panel, one of 2, 4, 8 or 16.
    pub order: usize,
    /// Positive absolute error-estimator budget in monthly probability units.
    pub tolerance: f64,
    /// Maximum adaptive bisection depth per interval.
    pub max_depth: usize,
    /// Total callback cap across all intervals.
    pub max_evaluations: usize,
}

/// Monthly probability with unrenormalized quadrature diagnostics.
#[derive(Clone, Copy, Debug)]
pub struct MonthlyEstimate {
    /// Expected monthly probability in `[0, 1]`.
    pub rate: f64,
    /// Normal probability outside the integration limits.
    pub omitted_mass: f64,
    /// Sum of absolute adaptive quadrature discrepancies inside the limits.
    pub estimator: f64,
    /// Number of integrand calls, zero for closed forms.
    pub evaluations: usize,
}

impl MonthlyEstimate {
    pub(super) fn exact(rate: f64) -> Self {
        Self {
            rate,
            omitted_mass: 0.0,
            estimator: 0.0,
            evaluations: 0,
        }
    }
}

impl MonthlyControls {
    pub(super) fn omitted_mass(self) -> Result<f64> {
        validation::validate_f64_open_unit_interval(self.tail_budget, "tail_budget")?;
        if !(self.cutoff.is_finite()
            && self.cutoff > 0.0
            && self.tolerance.is_finite()
            && self.tolerance > 0.0
            && matches!(self.order, 2 | 4 | 8 | 16)
            && self.max_evaluations > 0)
        {
            return Err(Error::Validation(
                "invalid monthly expectation controls".into(),
            ));
        }
        let mass = 2.0 * norm_cdf(-self.cutoff)?;
        if mass > self.tail_budget {
            return Err(Error::Validation(
                "normal cutoff exceeds omitted-mass budget".into(),
            ));
        }
        Ok(mass)
    }
}

#[cfg(test)]
pub(super) const TEST_CONTROLS: MonthlyControls = MonthlyControls {
    cutoff: 10.0,
    tail_budget: 1e-20,
    order: 16,
    tolerance: 1e-12,
    max_depth: 24,
    max_evaluations: 20_000,
};

/// Convert shocked annual CPR/CDR to monthly mortality after clamping to `[0, 1]`.
pub(crate) fn capped_annual_to_monthly(annual: f64) -> finstack_quant_core::Result<f64> {
    annual_to_monthly(annual.clamp(0.0, 1.0))
}

/// Integrate the conditional monthly rate under the same Gaussian law as
/// sampling. A fourth-power change of variables removes the cap cusp at
/// the upper end of an uncapped interval. Integrate the cap by normal mass.
pub(super) fn expected_shocked_smm(
    base_cpr: f64,
    log_loading: f64,
    controls: Option<MonthlyControls>,
) -> Result<MonthlyEstimate> {
    validation::validate_f64_non_negative(base_cpr, "base_cpr")?;
    validation::validate_f64_finite(log_loading, "log_loading")?;
    if base_cpr == 0.0 || log_loading == 0.0 {
        return Ok(MonthlyEstimate::exact(capped_annual_to_monthly(base_cpr)?));
    }
    let c = controls
        .ok_or_else(|| Error::Validation("expected SMM requires integration controls".into()))?;
    let omitted_mass = c.omitted_mass()?;
    let sigma = log_loading.abs();
    let log_base = elementary::log(base_cpr);
    let crossing = -log_base / sigma;
    let upper = crossing.clamp(-c.cutoff, c.cutoff);
    let mut result = MonthlyEstimate {
        omitted_mass,
        ..MonthlyEstimate::exact(norm_cdf(-upper)? - norm_cdf(-c.cutoff)?)
    };
    let knots = [-c.cutoff, upper.min(0.0), upper];
    for pair in knots.windows(2) {
        let width = pair[1] - pair[0];
        if width == 0.0 {
            continue;
        }
        let at_cap = crossing <= c.cutoff && pair[1].to_bits() == upper.to_bits();
        let report = gauss_legendre_adaptive_components(
            |x| {
                let distance = width * elementary::powi(x, 4);
                let z = pair[1] - distance;
                let log_cpr = if at_cap {
                    -sigma * distance
                } else {
                    sigma.mul_add(z, log_base)
                };
                let smm = smm_from_log_cpr(log_cpr)?;
                Ok([smm * norm_pdf(z)? * (4.0 * width * elementary::powi(x, 3))])
            },
            0.0,
            1.0,
            c.order,
            c.tolerance / 2.0,
            c.max_depth,
            c.max_evaluations - result.evaluations,
        )?;
        result.rate += report.values[0];
        result.estimator += report.errors[0];
        result.evaluations += report.evaluations;
    }
    validation::validate_f64_unit_interval(result.rate, "integrated SMM")?;
    if result.rate == 0.0 || result.estimator > c.tolerance {
        return Err(Error::Computation(
            "unresolved positive SMM expectation".into(),
        ));
    }
    Ok(result)
}

/// Shock an annual base in log space before applying the contractual annual cap.
pub(super) fn shocked_smm(
    base: f64,
    loading: f64,
    factors: &[f64],
) -> finstack_quant_core::Result<f64> {
    validation::validate_f64_non_negative(base, "prepayment base")?;
    let [z] = factors else {
        return Err(Error::Validation("one prepayment factor required".into()));
    };
    validation::validate_f64_finite(*z, "prepayment factor")?;
    if base == 0.0 {
        return Ok(0.0);
    }
    let shock = loading * z;
    if shock == 0.0 {
        return capped_annual_to_monthly(base);
    }
    smm_from_log_cpr(elementary::log(base) + shock)
}

fn smm_from_log_cpr(log_rate: f64) -> finstack_quant_core::Result<f64> {
    if log_rate >= 0.0 {
        return Ok(1.0);
    }
    if log_rate > -0.5 {
        let survival = -elementary::expm1(log_rate);
        return Ok(-elementary::expm1(elementary::log(survival) / 12.0));
    }
    let rate = elementary::exp(log_rate);
    if rate == 0.0 {
        return Err(Error::Computation("positive shocked CPR underflow".into()));
    }
    capped_annual_to_monthly(rate)
}

#[cfg(test)]
mod tests {
    use super::{capped_annual_to_monthly, expected_shocked_smm};

    #[test]
    fn shocked_rates_reject_undefined_mortality_but_keep_the_annual_cap() {
        assert!(capped_annual_to_monthly(f64::NAN).is_err());
        assert_eq!(capped_annual_to_monthly(1.5).unwrap(), 1.0);
    }

    #[test]
    fn shocked_smm_expectation_preserves_deterministic_limits() {
        // Independent 50-digit decimal twelfth-root survival complements.
        for (base_cpr, monthly) in [
            (0.0, 0.0),
            (0.001, 0.00008337155219759103),
            (0.20, 0.018423470126248326),
            (1.0, 1.0),
        ] {
            let exact = expected_shocked_smm(base_cpr, 0.0, None).unwrap();
            assert!((exact.rate - monthly).abs() < 1e-14);
            assert_eq!(exact.evaluations, 0);
        }
        assert_eq!(
            expected_shocked_smm(0.0, 1.0, Some(super::TEST_CONTROLS))
                .unwrap()
                .rate,
            0.0
        );
    }

    #[test]
    fn stochastic_smm_checks_requested_tail_and_total_work() {
        assert!(expected_shocked_smm(0.2, 1.0, None).is_err());
        for limits in [
            super::MonthlyControls {
                cutoff: 2.0,
                ..super::TEST_CONTROLS
            },
            super::MonthlyControls {
                max_evaluations: 50,
                ..super::TEST_CONTROLS
            },
        ] {
            assert!(expected_shocked_smm(0.2, 1.0, Some(limits)).is_err());
        }
        let report = expected_shocked_smm(0.2, 1.0, Some(super::TEST_CONTROLS)).unwrap();
        // Independent normal tail erfc(10/√2).
        assert!((report.omitted_mass - 1.523970604832105e-23).abs() < 1e-34);
        assert!(report.evaluations > 0 && report.evaluations <= 20_000);
        assert!(report.estimator <= 1e-12);
    }

    #[test]
    fn shocked_smm_expectation_covers_small_rates_and_the_cpr_cap() {
        for (base_cpr, sigma, mean) in [
            (0.001, 1.0, 0.000137677916434),
            (0.20, 1.0, 0.08176149769578),
            (0.80, 0.4, 0.36629112977692),
            (0.999, 0.001, 0.52684458761249),
        ] {
            assert!(
                (expected_shocked_smm(base_cpr, sigma, Some(super::TEST_CONTROLS))
                    .unwrap()
                    .rate
                    - mean)
                    .abs()
                    < 1e-8
            );
            assert!(
                (expected_shocked_smm(base_cpr, -sigma, Some(super::TEST_CONTROLS))
                    .unwrap()
                    .rate
                    - mean)
                    .abs()
                    < 1e-8
            );
        }
    }
}
