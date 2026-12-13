//! Exposure at Default (EAD) modeling.
//!
//! Provides Credit Conversion Factor (CCF) based EAD computation for
//! facilities with both drawn and undrawn components.
//!
//! # References
//!
//! - Basel Committee (2006). "International Convergence of Capital
//!   Measurement and Capital Standards" (Basel II), paragraphs 310-316. `docs/REFERENCES.md#basel-ii-2006`
//! - Jacobs, M. (2010). "An Empirical Study of Exposure at Default."
//!   Journal of Advanced Studies in Finance. `docs/REFERENCES.md#basel-ii-2006`

use finstack_quant_core::InputError;
use finstack_quant_core::Result;
use finstack_quant_core::validation::{require_finite_f64, validate_f64_non_negative};

/// Credit Conversion Factor (CCF) for off-balance-sheet exposures.
///
/// Represents the fraction of undrawn commitments expected to be drawn
/// at the time of default.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "CreditConversionFactorWire")]
pub struct CreditConversionFactor {
    /// CCF value in \[0, 1\].
    ccf: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct CreditConversionFactorWire {
    #[schemars(with = "finstack_quant_core::wire::ClosedUnitIntervalF64Wire")]
    ccf: f64,
}

impl TryFrom<CreditConversionFactorWire> for CreditConversionFactor {
    type Error = finstack_quant_core::Error;

    fn try_from(wire: CreditConversionFactorWire) -> Result<Self> {
        Self::new(wire.ccf)
    }
}

impl CreditConversionFactor {
    /// Create a CCF.
    ///
    /// # Arguments
    ///
    /// * `ccf` - Finite fraction of undrawn commitment expected to be drawn at
    ///   default, in `[0, 1]`; `0.75` means 75%.
    ///
    /// # Errors
    ///
    /// Returns an error if `ccf` is not in \[0, 1\].
    pub fn new(ccf: f64) -> Result<Self> {
        if !(0.0..=1.0).contains(&ccf) {
            return Err(finstack_quant_core::Error::Validation(
                "credit conversion factor must lie in [0, 1]".to_string(),
            ));
        }
        Ok(Self { ccf })
    }

    /// Full draw assumption (100% CCF).
    pub fn full_draw() -> Self {
        Self { ccf: 1.0 }
    }

    /// CCF value.
    pub fn value(&self) -> f64 {
        self.ccf
    }
}

/// Exposure at Default calculator.
///
/// Computes EAD for facilities with both drawn and undrawn components:
///
/// ```text
/// EAD = drawn + undrawn * CCF
/// ```
///
/// For fully drawn term loans, set `undrawn = 0`.
///
/// Optionally supports Loan Equivalency (LEQ) estimation for revolving
/// facilities where the CCF varies with utilization.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "EadCalculatorWire")]
pub struct EadCalculator {
    /// Currently drawn amount.
    drawn: f64,
    /// Undrawn (available) commitment.
    undrawn: f64,
    /// Credit conversion factor for the undrawn portion.
    ccf: CreditConversionFactor,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct EadCalculatorWire {
    #[schemars(with = "finstack_quant_core::wire::NonNegativeF64Wire")]
    drawn: f64,
    #[schemars(with = "finstack_quant_core::wire::NonNegativeF64Wire")]
    undrawn: f64,
    ccf: CreditConversionFactor,
}

impl TryFrom<EadCalculatorWire> for EadCalculator {
    type Error = finstack_quant_core::Error;

    fn try_from(wire: EadCalculatorWire) -> Result<Self> {
        Self::new(wire.drawn, wire.undrawn, wire.ccf)
    }
}

impl EadCalculator {
    /// Create an EAD calculator.
    ///
    /// # Arguments
    ///
    /// * `drawn` - Finite, non-negative currently drawn exposure in cash units.
    /// * `undrawn` - Finite, non-negative available commitment in the same
    ///   currency and cash units as `drawn`.
    /// * `ccf` - Validated decimal conversion fraction applied to `undrawn`.
    ///
    /// # Errors
    ///
    /// Returns an error if `drawn < 0` or `undrawn < 0`.
    pub fn new(drawn: f64, undrawn: f64, ccf: CreditConversionFactor) -> Result<Self> {
        if !drawn.is_finite() || !undrawn.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "drawn and undrawn exposures must be finite".to_string(),
            ));
        }
        if drawn < 0.0 || undrawn < 0.0 {
            return Err(InputError::NegativeValue.into());
        }
        Ok(Self {
            drawn,
            undrawn,
            ccf,
        })
    }

    /// Create a fully drawn term loan with no undrawn commitment.
    ///
    /// # Arguments
    ///
    /// * `drawn` - Finite nonnegative principal in the facility currency.
    pub fn term_loan(drawn: f64) -> Result<Self> {
        Self::new(drawn, 0.0, CreditConversionFactor::full_draw())
    }

    /// Project cash exposure at default, independently of the full commitment.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the projected amount is unrepresentable.
    pub fn ead(&self) -> Result<f64> {
        let exposure = self.undrawn.mul_add(self.ccf.value(), self.drawn);
        if exposure == 0.0 && self.undrawn > 0.0 && self.ccf.value() > 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "positive EAD underflowed".into(),
            ));
        }
        require_finite_f64(exposure, "exposure at default")
    }

    /// Raw realized loan equivalency, including negative and above-one values.
    ///
    /// # Arguments
    ///
    /// * `observed_ead` - Finite nonnegative realized exposure in the same currency
    ///   and on the same measurement basis as the drawn and undrawn balances.
    ///
    /// # Returns
    ///
    /// The change from drawn exposure divided by undrawn commitment, or
    /// `None` when the facility is fully drawn.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid observation or unrepresentable ratio.
    pub fn leq_from_observed_ead(&self, observed_ead: f64) -> Result<Option<f64>> {
        validate_f64_non_negative(observed_ead, "observed_ead")?;
        if self.undrawn == 0.0 {
            return Ok(None);
        }
        let change = observed_ead - self.drawn;
        let leq = change / self.undrawn;
        if leq == 0.0 && change != 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "nonzero LEQ underflowed".into(),
            ));
        }
        require_finite_f64(leq, "loan equivalency").map(Some)
    }

    /// Drawn share of the commitment, or `None` for zero commitment.
    /// Scaling keeps the fraction available even when the sum overflows.
    pub fn utilization(&self) -> Option<f64> {
        let total = self.drawn + self.undrawn;
        if total == 0.0 {
            return None;
        }
        if total.is_finite() {
            return Some(self.drawn / total);
        }
        // Halving both operands suffices for any two finite balances and
        // preserves the significands of the large components exactly.
        let drawn = self.drawn * 0.5;
        Some(drawn / (drawn + self.undrawn * 0.5))
    }

    /// Total drawn and undrawn cash commitment.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the sum overflows.
    pub fn total_commitment(&self) -> Result<f64> {
        require_finite_f64(self.drawn + self.undrawn, "total commitment")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independently_checked_amounts_preserve_scaled_utilization() {
        let max = f64::MAX;
        let full = EadCalculator::new(max, max, CreditConversionFactor::full_draw()).unwrap();
        assert_eq!(full.utilization(), Some(0.5));
        assert!(full.total_commitment().is_err());
        assert!(full.ead().is_err());
        let partial =
            EadCalculator::new(max, max, CreditConversionFactor::new(0.0).unwrap()).unwrap();
        assert_eq!(partial.ead().unwrap(), max);
        assert_eq!(partial.utilization(), Some(0.5));
        assert!(partial.total_commitment().is_err());
        let large =
            EadCalculator::new(max / 2.0, max / 2.0, CreditConversionFactor::full_draw()).unwrap();
        assert_eq!(large.total_commitment().unwrap(), max);
        assert_eq!(large.ead().unwrap(), max);
    }

    #[test]
    fn observed_ead_is_validated_before_division_or_absence() {
        for available in [0.0, f64::MIN_POSITIVE] {
            let facility =
                EadCalculator::new(1.0, available, CreditConversionFactor::full_draw()).unwrap();
            for observed in [-1.0, f64::INFINITY, f64::NAN] {
                assert!(facility.leq_from_observed_ead(observed).is_err());
            }
            if available == 0.0 {
                assert_eq!(facility.leq_from_observed_ead(1.0).unwrap(), None);
            } else {
                assert!(facility.leq_from_observed_ead(10.0).is_err());
            }
        }
    }

    #[test]
    fn serde_uses_checked_credit_conversion_and_exposure_construction() {
        for value in [-0.1, 1.1] {
            assert!(CreditConversionFactor::new(value).is_err());
            assert!(
                serde_json::from_value::<CreditConversionFactor>(serde_json::json!({"ccf": value}))
                    .is_err()
            );
        }
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(CreditConversionFactor::new(value).is_err());
            assert!(EadCalculator::term_loan(value).is_err());
            assert!(EadCalculator::new(0.0, value, CreditConversionFactor::full_draw()).is_err());
        }
        for wire in [
            serde_json::json!({"drawn": -1.0, "undrawn": 2.0, "ccf": {"ccf": 0.75}}),
            serde_json::json!({"drawn": 1.0, "undrawn": -2.0, "ccf": {"ccf": 0.75}}),
            serde_json::json!({"drawn": 1.0, "undrawn": 2.0, "ccf": {"ccf": 2.0}}),
        ] {
            assert!(serde_json::from_value::<EadCalculator>(wire).is_err());
        }
        for ccf in [0.0, 0.75, 1.0] {
            let wire = serde_json::json!({"drawn": 100.0, "undrawn": 20.0, "ccf": {"ccf": ccf}});
            let restored: EadCalculator =
                serde_json::from_value(wire.clone()).expect("valid exposure wire");
            assert_eq!(restored.ead().unwrap(), 100.0 + 20.0 * ccf);
            assert_eq!(
                serde_json::to_value(restored).expect("canonical wire"),
                wire
            );
        }
    }

    #[test]
    fn ccf_validation() {
        assert!(CreditConversionFactor::new(-0.1).is_err());
        assert!(CreditConversionFactor::new(1.1).is_err());
        assert!(CreditConversionFactor::new(0.75).is_ok());
        assert!(CreditConversionFactor::new(0.0).is_ok());
        assert!(CreditConversionFactor::new(1.0).is_ok());
    }

    #[test]
    fn ccf_presets() {
        assert!((CreditConversionFactor::full_draw().value() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn ead_term_loan() {
        let calc = EadCalculator::term_loan(100.0).expect("valid");
        assert!((calc.ead().unwrap() - 100.0).abs() < 1e-12);
        assert!((calc.utilization().unwrap() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn ead_revolver_with_ccf() {
        let calc = EadCalculator::new(60.0, 40.0, CreditConversionFactor::new(0.75).unwrap())
            .expect("valid");
        // EAD = 60 + 40 * 0.75 = 60 + 30 = 90
        assert!(
            (calc.ead().unwrap() - 90.0).abs() < 1e-12,
            "EAD = {}, expected 90.0",
            calc.ead().unwrap()
        );
    }

    #[test]
    fn ead_utilization() {
        let calc = EadCalculator::new(60.0, 40.0, CreditConversionFactor::new(0.75).unwrap())
            .expect("valid");
        assert!(
            (calc.utilization().unwrap() - 0.60).abs() < 1e-12,
            "utilization = {}, expected 0.60",
            calc.utilization().unwrap()
        );
    }

    #[test]
    fn ead_total_commitment() {
        let calc = EadCalculator::new(60.0, 40.0, CreditConversionFactor::new(0.75).unwrap())
            .expect("valid");
        assert!((calc.total_commitment().unwrap() - 100.0).abs() < 1e-12);
    }

    #[test]
    fn ead_leq_roundtrip() {
        let calc = EadCalculator::new(60.0, 40.0, CreditConversionFactor::new(0.75).unwrap())
            .expect("valid");
        let ead = calc.ead().unwrap(); // 90
        let leq = calc
            .leq_from_observed_ead(ead)
            .unwrap()
            .expect("undrawn > 0");
        // LEQ = (90 - 60) / 40 = 0.75 = CCF
        assert!(
            (leq - 0.75).abs() < 1e-12,
            "LEQ = {}, expected 0.75 (= CCF)",
            leq
        );
    }

    #[test]
    fn ead_leq_returns_raw_realized_values() {
        let calc = EadCalculator::new(60.0, 40.0, CreditConversionFactor::new(0.75).unwrap())
            .expect("valid");

        assert_eq!(calc.leq_from_observed_ead(120.0).unwrap(), Some(1.5));
        assert_eq!(calc.leq_from_observed_ead(40.0).unwrap(), Some(-0.5));
    }

    #[test]
    fn ead_leq_fully_drawn() {
        let calc = EadCalculator::term_loan(100.0).expect("valid");
        assert!(calc.leq_from_observed_ead(100.0).unwrap().is_none());
    }

    #[test]
    fn ead_validation() {
        assert!(EadCalculator::new(-1.0, 40.0, CreditConversionFactor::full_draw()).is_err());
        assert!(EadCalculator::new(60.0, -1.0, CreditConversionFactor::full_draw()).is_err());
        assert!(EadCalculator::term_loan(-1.0).is_err());
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(EadCalculator::new(bad, 40.0, CreditConversionFactor::full_draw()).is_err());
            assert!(EadCalculator::new(60.0, bad, CreditConversionFactor::full_draw()).is_err());
        }
    }

    #[test]
    fn ead_custom_ccf() {
        let ccf = CreditConversionFactor::new(0.50).expect("valid");
        let calc = EadCalculator::new(60.0, 40.0, ccf).expect("valid");
        // EAD = 60 + 40 * 0.50 = 80
        assert!((calc.ead().unwrap() - 80.0).abs() < 1e-12);
    }

    #[test]
    fn ead_zero_commitment() {
        let calc =
            EadCalculator::new(0.0, 0.0, CreditConversionFactor::full_draw()).expect("valid");
        assert!((calc.ead().unwrap() - 0.0).abs() < 1e-12);
        assert_eq!(calc.utilization(), None);
    }

    #[test]
    fn ead_serialization_roundtrip() {
        let calc = EadCalculator::new(60.0, 40.0, CreditConversionFactor::new(0.75).unwrap())
            .expect("valid");
        let json = serde_json::to_string(&calc).expect("serialize");
        let calc2: EadCalculator = serde_json::from_str(&json).expect("deserialize");
        assert!((calc.ead().unwrap() - calc2.ead().unwrap()).abs() < 1e-12);
    }
}
