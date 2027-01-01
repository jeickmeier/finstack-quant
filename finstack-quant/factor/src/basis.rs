//! Financial coordinates of factor exposures and covariances.

use crate::{FactorDefinition, FactorType, MarketMapping};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::validation::validate_f64_non_negative;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Unit of one change on an ordered factor axis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FactorCoordinate {
    /// One basis point of annual interest rate.
    RatesBp,
    /// One basis point of CDS par spread, including issuer assignments.
    CreditBp,
    /// One basis point of native annual hazard intensity at fixed recovery.
    HazardBp,
    /// One basis point of annual CPI growth.
    InflationBp,
    /// One percent relative equity spot move.
    EquityPct,
    /// One percent relative commodity price move.
    CommodityPct,
    /// One percent relative move of the ordered currency pair.
    FxPct,
    /// One additive volatility point, equal to 0.01 in decimal sigma.
    VolPoints,
    /// Named user-defined additive curve coordinate.
    Custom {
        /// Exact nonblank risk-family name.
        #[schemars(regex(pattern = r"\S"))]
        name: String,
        /// Basis points, percentage points, or decimal fraction.
        units: BumpUnits,
    },
}

impl From<&FactorDefinition> for FactorCoordinate {
    fn from(factor: &FactorDefinition) -> Self {
        match &factor.factor_type {
            FactorType::Rates => FactorCoordinate::RatesBp,
            FactorType::Credit => match factor.market_mapping {
                MarketMapping::AssignmentCredit | MarketMapping::CreditSpread { .. } => {
                    Self::CreditBp
                }
                _ => Self::HazardBp,
            },
            FactorType::Inflation => FactorCoordinate::InflationBp,
            FactorType::Equity => FactorCoordinate::EquityPct,
            FactorType::Commodity => FactorCoordinate::CommodityPct,
            FactorType::Fx => FactorCoordinate::FxPct,
            FactorType::Volatility => FactorCoordinate::VolPoints,
            FactorType::Custom { name, units } => FactorCoordinate::Custom {
                name: name.clone(),
                units: *units,
            },
        }
    }
}

impl FactorCoordinate {
    /// Conversion unit for one numerical step. The coordinate distinguishes
    /// relative price moves from additive percentage points on volatility.
    #[must_use]
    pub fn bump_units(&self) -> BumpUnits {
        match self {
            Self::RatesBp | Self::CreditBp | Self::HazardBp | Self::InflationBp => {
                BumpUnits::RateBp
            }
            Self::EquityPct | Self::CommodityPct | Self::FxPct | Self::VolPoints => {
                BumpUnits::Percent
            }
            Self::Custom { units, .. } => *units,
        }
    }

    /// Check that the coordinate denotes a supported financial unit.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a blank custom name or a multiplicative unit.
    pub fn validate(&self) -> Result<()> {
        if let Self::Custom { name, units } = self
            && (name.trim().is_empty()
                || !matches!(
                    units,
                    BumpUnits::RateBp | BumpUnits::Percent | BumpUnits::Fraction
                ))
        {
            return Err(Error::Validation(
                "custom factors require a nonblank name and explicit additive curve units".into(),
            ));
        }
        Ok(())
    }
}

/// Declared financial basis of two matrices in their common factor-ID order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorBasis {
    /// Currency of all monetary position sensitivities.
    pub reporting_currency: Currency,
    /// Finite nonnegative years already represented by the supplied covariance.
    #[schemars(range(min = 0.0))]
    pub horizon_years: f64,
    /// Denominators of the monetary sensitivity columns.
    pub sensitivity_units: Vec<FactorCoordinate>,
    /// Coordinates whose changes produced the covariance.
    pub covariance_units: Vec<FactorCoordinate>,
}

impl FactorBasis {
    /// Check the currency tag on a monetary sensitivity matrix before aggregation.
    ///
    /// # Arguments
    ///
    /// * `currency` - Reporting currency attached to the position sensitivities.
    ///
    /// # Errors
    ///
    /// A different currency requires translation before risk calculation.
    pub fn validate_currency(&self, currency: Currency) -> Result<()> {
        if self.reporting_currency != currency {
            return Err(Error::Validation(
                "reporting_currency must match sensitivity base_currency".into(),
            ));
        }
        Ok(())
    }

    /// Describe two matrices produced from the same model definitions.
    ///
    /// # Arguments
    ///
    /// * `factors` - Admitted definitions in the shared matrix order.
    /// * `reporting_currency` - Currency in which every position delta is expressed.
    /// * `horizon_years` - Finite nonnegative covariance horizon in years. No
    ///   additional time scaling takes place at aggregation.
    #[must_use]
    pub fn from_definitions(
        factors: &[FactorDefinition],
        reporting_currency: Currency,
        horizon_years: f64,
    ) -> Self {
        let units: Vec<_> = factors.iter().map(FactorDefinition::coordinate).collect();
        Self {
            reporting_currency,
            horizon_years,
            sensitivity_units: units.clone(),
            covariance_units: units,
        }
    }

    /// Check the declared horizon and exact column-by-column coordinates.
    ///
    /// # Arguments
    ///
    /// * `n` - Number of factors on the common ordered matrix axis.
    ///
    /// # Errors
    ///
    /// Rejects missing, mismatched or invalid coordinates and invalid horizons.
    pub fn validate(&self, n: usize) -> Result<()> {
        validate_f64_non_negative(self.horizon_years, "horizon_years")?;
        if self.sensitivity_units.len() != n || self.sensitivity_units != self.covariance_units {
            return Err(Error::Validation(
                "factor coordinates must match on every sensitivity and covariance axis".into(),
            ));
        }
        self.sensitivity_units
            .iter()
            .try_for_each(FactorCoordinate::validate)
    }
}
