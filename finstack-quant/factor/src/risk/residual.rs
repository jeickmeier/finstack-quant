//! Checked variance state and one independent residual overlay.

use super::types::{PositionResidualContribution, ResidualContributionSource, RiskDecomposition};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::{
    scaled::{ScaledFloat, scaled_float_sum},
    summation::scaled_sum,
};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Raw variance, allocation or derivative. Use a binary exponent only when
/// storing the amount directly in binary64 would overflow or lose precision.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum VarianceAmount {
    /// Amount in the original units.
    Finite(f64),
    /// Significand times two raised to the supplied exponent.
    Scaled {
        /// Signed fraction of absolute magnitude in [0.5, 1).
        significand: f64,
        /// Base-two exponent for the amount.
        exponent: i32,
    },
}

impl VarianceAmount {
    pub(super) fn new(value: ScaledFloat) -> Self {
        match value.checked_value() {
            Ok(x) if ScaledFloat::new(x) == value => Self::Finite(x),
            _ => Self::Scaled {
                significand: value.significand(),
                exponent: value.exponent(),
            },
        }
    }
    fn scaled(self) -> Result<ScaledFloat> {
        let v = match self {
            Self::Finite(x) if x.is_finite() => ScaledFloat::new(x),
            Self::Scaled {
                significand,
                exponent,
            } if (0.5..1.).contains(&significand.abs()) && (-4096..=4096).contains(&exponent) => {
                ScaledFloat::normalize(significand, exponent)
            }
            _ => return Err(Error::Validation("invalid variance amount".into())),
        };
        if Self::new(v) != self {
            return Err(Error::Validation("noncanonical variance amount".into()));
        }
        Ok(v)
    }
    /// Return the amount in the original units, or None outside binary64 range.
    pub fn as_f64(self) -> Option<f64> {
        self.scaled().ok()?.checked_value().ok()
    }
}

/// Independent total for one residual shock at the common horizon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResidualSource {
    /// Unique shock identity, shared by all hedging positions.
    pub source: ResidualContributionSource,
    /// Nonnegative total in reporting currency squared after netting.
    pub variance: f64,
}

/// Signed allocation to one position from a named source.
#[derive(Debug, Clone)]
pub struct ResidualAllocation {
    /// Holding on the systematic position axis.
    pub position_id: String,
    /// Allocated variance in reporting currency squared.
    pub residual_variance: f64,
    /// Identity of the netted residual shock.
    pub source: ResidualContributionSource,
}

/// All independent shocks and their allocations for one portfolio.
#[derive(Debug, Clone)]
pub struct ResidualOverlay {
    /// Currency used to value the net exposures.
    pub reporting_currency: Currency,
    /// Nonnegative years already applied to the annual variances.
    pub horizon_years: f64,
    /// Must affirm zero covariance between distinct residuals and with factors.
    pub zero_cross_covariance: bool,
    /// Independently calculated nonnegative variance per netted source.
    pub sources: Vec<ResidualSource>,
    /// Signed allocations, including all covered zeros.
    pub allocations: Vec<ResidualAllocation>,
}

// JSON hosts can erase a signed zero. Every nonzero value must still agree exactly.
fn agrees(a: f64, b: f64) -> bool {
    a.partial_cmp(&b) == Some(std::cmp::Ordering::Equal)
}

fn check_sources(d: &RiskDecomposition, positions: &BTreeSet<&String>) -> Result<()> {
    let mut terms = BTreeMap::new();
    let sources = d.residual_sources.as_deref().unwrap_or_default();
    for src in sources {
        if !src.variance.is_finite()
            || src.variance < 0.
            || matches!(&src.source,ResidualContributionSource::FromCreditModel{issuer_id} if issuer_id.trim().is_empty())
            || terms.insert(&src.source, Vec::new()).is_some()
        {
            return Err(Error::Validation(
                "duplicate, blank or invalid residual source".into(),
            ));
        }
    }
    let mut ids = BTreeSet::new();
    for row in &d.position_residual_contributions {
        if !positions.contains(&row.position_id)
            || !ids.insert((&row.source, &row.position_id))
            || !row.residual_variance.is_finite()
        {
            return Err(Error::Validation(format!(
                "invalid residual allocation for {}",
                row.position_id
            )));
        }
        terms
            .get_mut(&row.source)
            .ok_or_else(|| Error::Validation("undeclared residual source".into()))?
            .push(row.residual_variance);
    }
    for src in sources {
        let rows = &terms[&src.source];
        if rows.is_empty() || (src.variance == 0. && rows.iter().any(|x| *x != 0.)) {
            return Err(Error::Validation(
                "missing residual coverage or nonzero allocation on a flat source".into(),
            ));
        }
        super::kernel::verify_net_conservation(src.variance, rows, "residual source")?;
    }
    if !agrees(d.residual_variance, source_total(sources)?) {
        return Err(Error::Validation("residual source totals disagree".into()));
    }
    Ok(())
}

fn source_total(sources: &[ResidualSource]) -> Result<f64> {
    scaled_sum(&sources.iter().map(|s| s.variance).collect::<Vec<_>>())
}

struct Transform {
    variance: ScaledFloat,
    scale: ScaledFloat,
    total: f64,
}
impl Transform {
    fn new(d: &RiskDecomposition) -> Result<Self> {
        d.measure.validate()?;
        let systematic = d.systematic_variance.scaled()?;
        if systematic.significand() < 0.
            || !d.residual_variance.is_finite()
            || d.residual_variance < 0.
        {
            return Err(Error::Validation("invalid variance total".into()));
        }
        let variance = scaled_float_sum([systematic, ScaledFloat::new(d.residual_variance)])?;
        if d.basis.horizon_years == 0. && !variance.is_zero() {
            return Err(Error::Validation("nonzero variance at zero horizon".into()));
        }
        let (scale, total) = match super::signed_sigma_multiplier(d.measure)? {
            None => (ScaledFloat::new(1.), variance.checked_value()?),
            Some(_) if variance.is_zero() => (ScaledFloat::new(0.), 0.),
            Some(m) => {
                let sigma = variance.sqrt()?;
                let k = ScaledFloat::new(m);
                (k.div_scaled(sigma), sigma.mul_scaled(k).checked_value()?)
            }
        };
        Ok(Self {
            variance,
            scale,
            total,
        })
    }
    fn apply(&self, v: ScaledFloat) -> Result<f64> {
        v.mul_scaled(self.scale).checked_value()
    }
    fn factor(
        &self,
        c: &super::FactorContribution,
        measure: crate::RiskMeasure,
    ) -> Result<(f64, Option<f64>, Option<f64>)> {
        let v = c.variance_contribution.scaled()?;
        let deriv = c.variance_derivative.scaled()?;
        let share = if self.variance.is_zero() {
            None
        } else {
            Some(v.div_scaled(self.variance).checked_value()?)
        };
        let marginal = if matches!(measure, crate::RiskMeasure::Variance) {
            Some(deriv.checked_value()?)
        } else if self.variance.is_zero() {
            None
        } else {
            Some(self.apply(deriv.mul_scaled(ScaledFloat::new(0.5)))?)
        };
        Ok((self.apply(v)?, share, marginal))
    }
}

pub(super) fn transform(d: &mut RiskDecomposition) -> Result<()> {
    let t = Transform::new(d)?;
    d.total_risk = t.total;
    d.residual_risk = t.apply(ScaledFloat::new(d.residual_variance))?;
    for c in &mut d.factor_contributions {
        (c.absolute_risk, c.relative_risk, c.marginal_risk) = t.factor(c, d.measure)?;
    }
    for row in &mut d.position_factor_contributions {
        row.risk_contribution = t.apply(row.variance_contribution.scaled()?)?;
    }
    for row in &mut d.position_residual_contributions {
        row.risk_contribution = t.apply(ScaledFloat::new(row.residual_variance))?;
    }
    validate(d)
}

// Verify raw allocations at a common binary scale, including amounts outside f64.
fn variance_closure(total: VarianceAmount, terms: &[ScaledFloat]) -> Result<()> {
    let total = total.scaled()?;
    let mut sum = scaled_float_sum(terms.iter().copied())?;
    // Refine severe offsets just as the exposure reduction does, including
    // raw allocations whose binary exponents lie outside the f64 range.
    if terms
        .iter()
        .any(|term| !term.is_zero() && (sum.is_zero() || term.exponent() > sum.exponent() + 25))
    {
        let mut exact = num_rational::BigRational::default();
        for term in terms {
            exact += term.to_rational()?;
        }
        sum = finstack_quant_core::math::stats::exact::rational_to_scaled_float(&exact)?;
    }
    // Compare at the declared net scale. A large, exactly offsetting pair
    // must not hide a missing smaller position, even in the scaled wire form.
    let tolerance = 64. * f64::EPSILON * (terms.len() as f64 + 1.);
    if total.is_zero() != sum.is_zero()
        || (!total.is_zero()
            && (sum.at_exponent(total.exponent()) - total.significand()).abs()
                > tolerance * total.significand().abs())
    {
        return Err(Error::Validation(
            "variance allocation does not reconcile".into(),
        ));
    }
    Ok(())
}

pub(super) fn validate(d: &RiskDecomposition) -> Result<()> {
    let n = d.factor_contributions.len();
    d.basis.validate(n)?;
    let positions = super::kernel::validate_position_ids(&d.position_ids)?;
    for gap in &d.unmodelled_risk {
        use super::UnmodelledReason;
        let invalid = match &gap.reason {
            UnmodelledReason::UnmatchedDependency { dependency } => dependency.trim().is_empty(),
            UnmodelledReason::UndeclaredFactor { factor_id } => {
                factor_id.as_str().trim().is_empty()
            }
            UnmodelledReason::UncalibratedIssuer { issuer_id } => {
                issuer_id.as_ref().is_some_and(|id| id.trim().is_empty())
            }
        };
        if invalid || !positions.contains(&gap.position_id) {
            return Err(Error::Validation(
                "invalid unmodelled position or reason".into(),
            ));
        }
    }
    if positions.len().checked_mul(n) != Some(d.position_factor_contributions.len()) {
        return Err(Error::Validation("incomplete position-factor grid".into()));
    }
    check_sources(d, &positions)?;
    let t = Transform::new(d)?;
    if !agrees(t.total, d.total_risk)
        || !agrees(
            t.apply(ScaledFloat::new(d.residual_variance))?,
            d.residual_risk,
        )
    {
        return Err(Error::Validation(
            "risk totals inconsistent with variances".into(),
        ));
    }
    let mut factors = BTreeSet::new();
    let mut amounts = Vec::with_capacity(n);
    let mut risks = vec![d.residual_risk];
    let mut raw = Vec::with_capacity(positions.len());
    let mut contributions = Vec::with_capacity(positions.len());
    let zero = d.systematic_variance.scaled()?.is_zero();
    for (j, c) in d.factor_contributions.iter().enumerate() {
        if c.factor_id.as_str().trim().is_empty()
            || !factors.insert(&c.factor_id)
            || (c.absolute_risk, c.relative_risk, c.marginal_risk) != t.factor(c, d.measure)?
            || (zero
                && (!c.variance_contribution.scaled()?.is_zero()
                    || !c.variance_derivative.scaled()?.is_zero()))
        {
            return Err(Error::Validation(format!(
                "invalid factor contribution {}",
                c.factor_id
            )));
        }
        let flat_product = c.variance_derivative.scaled()?.is_zero();
        amounts.push(c.variance_contribution.scaled()?);
        risks.push(c.absolute_risk);
        raw.clear();
        contributions.clear();
        for (i, id) in d.position_ids.iter().enumerate() {
            let row = &d.position_factor_contributions[i * n + j];
            let value = row.variance_contribution.scaled()?;
            if row.position_id != *id
                || row.factor_id != c.factor_id
                || !agrees(row.risk_contribution, t.apply(value)?)
                || (flat_product && !value.is_zero())
            {
                return Err(Error::Validation(format!(
                    "invalid position-factor row {id} / {}",
                    row.factor_id
                )));
            }
            raw.push(value);
            contributions.push(row.risk_contribution);
        }
        variance_closure(c.variance_contribution, &raw)?;
        super::kernel::verify_net_conservation(
            c.absolute_risk,
            &contributions,
            "position-to-factor risk",
        )?;
    }
    variance_closure(d.systematic_variance, &amounts)?;
    super::kernel::verify_net_conservation(d.total_risk, &risks, "factor and residual risk")?;
    contributions.clear();
    for row in &d.position_residual_contributions {
        if !agrees(
            row.risk_contribution,
            t.apply(ScaledFloat::new(row.residual_variance))?,
        ) {
            return Err(Error::Validation("invalid residual contribution".into()));
        }
        contributions.push(row.risk_contribution);
    }
    super::kernel::verify_net_conservation(d.residual_risk, &contributions, "residual risk")?;
    Ok(())
}

/// Add all independent residual variances and transform their combined total once.
///
/// # Arguments
///
/// * `decomposition` - Checked factor-only result. Updated only on success.
/// * `overlay` - Netted source totals and signed allocations in the same
///   currency and horizon, under explicit zero cross-covariance.
///
/// # Errors
///
/// Rejects duplicate application, basis or identity mismatches, missing source
/// evidence, inconsistent allocations and unrepresentable results.
pub fn apply_residual_contributions(
    decomposition: &mut RiskDecomposition,
    overlay: ResidualOverlay,
) -> Result<()> {
    let d = decomposition;
    d.validate()?;
    if d.residual_sources.is_some()
        || !overlay.zero_cross_covariance
        || overlay.reporting_currency != d.basis.reporting_currency
        || !agrees(overlay.horizon_years, d.basis.horizon_years)
    {
        return Err(Error::Validation(
            "repeated overlay or incompatible residual risk basis".into(),
        ));
    }
    let mut next = d.clone();
    next.residual_variance = source_total(&overlay.sources)?;
    next.residual_sources = Some(overlay.sources);
    next.position_residual_contributions = overlay
        .allocations
        .into_iter()
        .map(|a| PositionResidualContribution {
            position_id: a.position_id,
            source: a.source,
            residual_variance: a.residual_variance,
            risk_contribution: 0.,
        })
        .collect();
    transform(&mut next)?;
    *d = next;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::risk::{ResidualContributionSource, decompose_factors};
    use crate::{FactorCovarianceMatrix, FactorId, RiskMeasure, SensitivityMatrix};

    fn base(
        measure: RiskMeasure,
        positions: Vec<String>,
    ) -> finstack_quant_core::Result<RiskDecomposition> {
        let factors = vec![FactorId::new("F")];
        let covariance = FactorCovarianceMatrix::new(factors.clone(), vec![1.0])?;
        let mut sensitivities = SensitivityMatrix::zeros(positions, factors)?;
        sensitivities.set_delta(0, 0, 10.0)?;
        decompose_factors(&sensitivities, &covariance, &measure, &basis())
    }

    fn basis() -> crate::FactorBasis {
        crate::FactorBasis {
            reporting_currency: Currency::USD,
            horizon_years: 0.25,
            sensitivity_units: vec![crate::FactorCoordinate::CreditBp],
            covariance_units: vec![crate::FactorCoordinate::CreditBp],
        }
    }

    fn overlay(total: f64, rows: &[(&str, f64)]) -> ResidualOverlay {
        let source = ResidualContributionSource::Other;
        ResidualOverlay {
            reporting_currency: Currency::USD,
            horizon_years: 0.25,
            zero_cross_covariance: true,
            sources: vec![ResidualSource {
                source: source.clone(),
                variance: total,
            }],
            allocations: rows
                .iter()
                .map(|&(id, value)| ResidualAllocation {
                    position_id: id.into(),
                    residual_variance: value,
                    source: source.clone(),
                })
                .collect(),
        }
    }

    #[test]
    fn source_qualification_and_zero_overlay_are_atomic() -> Result<()> {
        let base = base(RiskMeasure::Variance, vec!["P".into(), "H".into()])?;
        let zero = overlay(0., &[("P", 0.), ("H", 0.)]);
        let mut wrong_currency = zero.clone();
        wrong_currency.reporting_currency = Currency::EUR;
        let mut wrong_horizon = zero.clone();
        wrong_horizon.horizon_years = 1.;
        let mut correlated = zero.clone();
        correlated.zero_cross_covariance = false;
        let mut wrong_source = zero.clone();
        wrong_source.allocations[0].source = ResidualContributionSource::FromCreditModel {
            issuer_id: "ACME".into(),
        };
        for bad in [
            wrong_currency,
            wrong_horizon,
            correlated,
            wrong_source,
            overlay(0., &[("Q", 0.)]),
            overlay(0., &[("P", 0.), ("P", 0.)]),
            overlay(0., &[("P", 1.), ("H", -1.)]),
            overlay(11., &[("P", 22.), ("H", -10.)]),
        ] {
            let mut d = base.clone();
            assert!(apply_residual_contributions(&mut d, bad).is_err());
            assert_eq!(d, base);
        }
        let mut stale = base.clone();
        stale.unmodelled_risk.push(crate::risk::UnmodelledRisk {
            position_id: "Other".into(),
            reason: crate::risk::UnmodelledReason::UncalibratedIssuer { issuer_id: None },
        });
        assert!(serde_json::to_value(stale).is_err());
        let mut edited = base.clone();
        edited.factor_contributions[0].absolute_risk = 99.;
        assert!(serde_json::to_value(&edited).is_err());
        assert!(edited.to_factor_table().is_err());
        assert!(apply_residual_contributions(&mut edited, zero.clone()).is_err());
        let mut d = base;
        apply_residual_contributions(&mut d, zero.clone())?;
        assert_eq!(d.position_residual_contributions.len(), 2);
        assert_eq!(d.position_residual_contributions[1].risk_contribution, 0.);
        assert_eq!(d.total_risk, 100.);
        let before = d.clone();
        assert!(apply_residual_contributions(&mut d, zero).is_err());
        assert_eq!(d, before);
        let mut no_product = before.clone();
        no_product.factor_contributions[0].variance_derivative = VarianceAmount::Finite(0.);
        no_product.factor_contributions[0].marginal_risk = Some(0.);
        assert!(no_product.validate().is_err());
        let mut empty = before;
        empty.residual_sources = Some(vec![]);
        assert!(empty.validate().is_err());
        Ok(())
    }

    #[test]
    fn signed_zero_normalization_preserves_checked_wire_risk() -> Result<()> {
        let d = base(
            RiskMeasure::VaR { confidence: 0.99 },
            vec!["P".into(), "H".into()],
        )?;
        let mut wire = serde_json::to_value(d).unwrap();
        wire["residual_risk"] = 0.into();
        wire["position_factor_contributions"][1]["risk_contribution"] = 0.into();
        let restored: RiskDecomposition = serde_json::from_value(wire).unwrap();
        assert!((restored.total_risk + 23.26347874040841).abs() < 1e-12);
        assert_eq!(
            restored.position_factor_contributions[1].risk_contribution,
            0.
        );
        Ok(())
    }

    #[test]
    fn gross_hedges_cannot_hide_a_residual_shortfall() -> Result<()> {
        let ids = vec![FactorId::new("F")];
        let cov = FactorCovarianceMatrix::new(ids.clone(), vec![1.])?;
        let sens = SensitivityMatrix::from_rows(
            vec!["P".into(), "H".into(), "Q".into()],
            ids,
            vec![vec![10.], vec![-5.], vec![1.]],
        )?;
        let mut d = decompose_factors(&sens, &cov, &RiskMeasure::Variance, &basis())?;
        let before = d.clone();
        // The first two issuer allocations cancel exactly. The net is one.
        let rows = [("P", 1e16), ("H", -1e16), ("Q", 1.)];
        assert!(apply_residual_contributions(&mut d, overlay(100., &rows)).is_err());
        assert_eq!(d, before);
        apply_residual_contributions(&mut d, overlay(1., &rows))?;
        assert_eq!(d.total_risk, 37.);
        let empty = ResidualOverlay {
            sources: vec![],
            allocations: vec![],
            ..overlay(0., &[])
        };
        let mut d = before;
        apply_residual_contributions(&mut d, empty.clone())?;
        assert_eq!(d.total_risk, 36.);
        assert_eq!(d.residual_sources, Some(vec![]));
        assert!(apply_residual_contributions(&mut d, empty).is_err());
        Ok(())
    }

    #[test]
    fn common_quarter_year_overlay_preserves_signed_hedge() -> Result<()> {
        // FACTOR-006. At the quarter horizon, v=25+11=36 USD². The
        // exact contributions are 25/6, 22/6 and -11/6, within two ulps.
        let ids = vec![FactorId::new("F")];
        let cov = FactorCovarianceMatrix::new(ids.clone(), vec![1.])?;
        let sens = SensitivityMatrix::from_rows(
            vec!["P".into(), "H".into()],
            ids,
            vec![vec![10.], vec![-5.]],
        )?;
        let mut d = decompose_factors(&sens, &cov, &RiskMeasure::Volatility, &basis())?;
        apply_residual_contributions(&mut d, overlay(11., &[("P", 22.), ("H", -11.)]))?;
        assert_eq!(d.systematic_variance.as_f64(), Some(25.));
        assert_eq!(d.residual_variance, 11.);
        assert_eq!(d.total_risk, 6.);
        assert!((d.factor_contributions[0].absolute_risk - 4.166666666666667).abs() < 1.7e-15);
        assert!(
            (d.position_residual_contributions[0].risk_contribution - 3.6666666666666665).abs()
                < 8.8e-16
        );
        assert!(
            (d.position_residual_contributions[1].risk_contribution + 1.8333333333333333).abs()
                < 4.4e-16
        );
        Ok(())
    }

    #[test]
    fn repeated_residual_overlay_is_rejected_without_mutation() -> finstack_quant_core::Result<()> {
        // Independent allocation of the 100:25 variance split at each scale.
        for (measure, total, systematic, residual_value) in [
            (RiskMeasure::Variance, 125., 100., 25.),
            (
                RiskMeasure::Volatility,
                11.180339887498949,
                8.94427190999916,
                2.23606797749979,
            ),
            (
                RiskMeasure::VaR { confidence: 0.99 },
                -26.009359928337194,
                -20.807487942669756,
                -5.201871985667439,
            ),
        ] {
            let mut decomposition = base(measure, vec!["P".into()])?;
            apply_residual_contributions(&mut decomposition, overlay(25., &[("P", 25.)]))?;
            let first = decomposition.clone();
            assert!(
                apply_residual_contributions(&mut decomposition, overlay(25., &[("P", 25.)]))
                    .is_err()
            );
            assert_eq!(decomposition, first);
            assert_eq!(decomposition.factor_contributions.len(), 1);
            assert!(
                (decomposition.factor_contributions[0].absolute_risk - systematic).abs() < 1e-12
            );
            assert!((decomposition.residual_risk - residual_value).abs() < 1e-12);
            assert!((decomposition.total_risk - total).abs() < 1e-12);
        }
        Ok(())
    }

    #[test]
    fn residual_allocations_allow_hedges_but_reject_invalid_totals()
    -> finstack_quant_core::Result<()> {
        let mut single = base(RiskMeasure::Variance, vec!["P".into()])?;
        let before = single.clone();
        assert!(
            apply_residual_contributions(&mut single, overlay(25., &[("P", 50.), ("P", -25.)]))
                .is_err()
        );
        assert_eq!(single, before);
        apply_residual_contributions(&mut single, overlay(25., &[("P", 25.)]))?;
        assert_eq!(single.total_risk, 125.);
        assert_eq!(single.residual_risk, 25.);
        let mut decomposition = base(RiskMeasure::Variance, vec!["P".into(), "H".into()])?;
        apply_residual_contributions(&mut decomposition, overlay(25., &[("P", 50.), ("H", -25.)]))?;
        assert_eq!(
            decomposition.position_residual_contributions[0].risk_contribution,
            50.
        );
        assert_eq!(
            decomposition.position_residual_contributions[1].risk_contribution,
            -25.
        );
        assert_eq!(decomposition.total_risk, 125.0);
        assert_eq!(decomposition.residual_risk, 25.0);
        for invalid in [-1.0, f64::NAN, f64::INFINITY] {
            let mut decomposition = base(RiskMeasure::Variance, vec!["P".into()])?;
            let before = decomposition.clone();
            assert!(
                apply_residual_contributions(
                    &mut decomposition,
                    overlay(invalid, &[("P", invalid)])
                )
                .is_err()
            );
            assert_eq!(decomposition, before);
        }
        Ok(())
    }

    #[test]
    fn zero_systematic_plus_residual_updates_shares_and_marginals_cleanly()
    -> finstack_quant_core::Result<()> {
        let factors = vec![FactorId::new("F")];
        let covariance = FactorCovarianceMatrix::new(factors.clone(), vec![1.0])?;
        let sensitivities = SensitivityMatrix::zeros(vec!["P".into()], factors)?;
        let mut decomp = decompose_factors(
            &sensitivities,
            &covariance,
            &RiskMeasure::Volatility,
            &basis(),
        )?;
        assert_eq!(decomp.total_risk, 0.0);
        assert_eq!(decomp.factor_contributions[0].relative_risk, None);
        assert_eq!(decomp.factor_contributions[0].marginal_risk, None);

        apply_residual_contributions(&mut decomp, overlay(9., &[("P", 9.)]))?;
        assert!((decomp.total_risk - 3.0).abs() < 1e-12);
        assert!((decomp.residual_risk - 3.0).abs() < 1e-12);
        assert_eq!(decomp.factor_contributions[0].absolute_risk, 0.0);
        assert_eq!(decomp.factor_contributions[0].relative_risk, Some(0.0));
        assert_eq!(decomp.factor_contributions[0].marginal_risk, Some(0.0));
        Ok(())
    }
}
