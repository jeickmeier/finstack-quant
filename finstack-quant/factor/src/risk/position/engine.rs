//! Position risk decomposition implementation.

use finstack_quant_core::math::scaled::{ScaledFloat, scaled_float_dot};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{FxHashMap, Result};
use serde::{Deserialize, Serialize};

/// Method used for position-level VaR/ES decomposition.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DecompositionMethod {
    /// Covariance-based using normal distribution assumption.
    ///
    /// O(n^2) Euler allocation in positions, after an O(n^3) pivoted-Cholesky
    /// PSD check of the covariance. Exact Euler property.
    /// Requires a position-level return covariance matrix.
    Parametric,

    /// Full historical simulation with per-position P&L attribution.
    ///
    /// Allocates VaR in proportion to signed position ES.
    /// Handles non-normality and non-linear positions.
    Historical,
}

/// Allocation rule for signed position VaR components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VarAllocation {
    /// Normal Euler allocation by weight times marginal VaR.
    Euler,
    /// Historical allocation in proportion to the position's signed ES.
    EsProportional,
}

/// Risk decomposition result for a single portfolio position.
///
/// All monetary fields are in the same units as the portfolio VaR
/// (typically the portfolio's base currency).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionVarContribution {
    /// Position identifier.
    #[schemars(regex(pattern = r"\S"))]
    pub position_id: String,

    /// Component VaR: position's allocated share of portfolio VaR.
    ///
    /// Sum of all component VaRs reconciles to total portfolio VaR.
    ///
    /// Formula (parametric, loss-signed):
    /// ```text
    /// CVaR_i = -w_i * (Sigma * w)_i / sigma_p * z_alpha
    /// ```
    pub component_var: f64,

    /// Component VaR as a fraction of total portfolio VaR, or `None` when
    /// `portfolio_var` is zero.
    ///
    /// `relative_var = component_var / portfolio_var`. Sums to 1.0 when defined.
    /// A negative value indicates the position is a diversifier.
    pub relative_var: Option<f64>,

    /// Marginal VaR: per-unit sensitivity of portfolio VaR to this position.
    ///
    /// Formula (parametric, loss-signed):
    /// ```text
    /// MVaR_i = -(Sigma * w)_i / sigma_p * z_alpha
    /// ```
    ///
    /// Used as gradient input for mean-variance optimization and
    /// risk-budgeting rebalancing.
    ///
    /// `None` when the engine cannot produce a true gradient (e.g.
    /// historical mode without finite-difference repricing); callers that
    /// need a marginal must choose a fallback or skip rebalancing.
    pub marginal_var: Option<f64>,

    /// Incremental VaR: change in portfolio VaR from removing this position.
    ///
    /// ```text
    /// IVaR_i = VaR(portfolio) - VaR(portfolio \ {i})
    /// ```
    ///
    /// Uses the original remaining weights. `None` for historical risk or
    /// if incremental VaR was not requested.
    pub incremental_var: Option<f64>,
}

/// Expected Shortfall decomposition result for a single portfolio position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionEsContribution {
    /// Position identifier.
    #[schemars(regex(pattern = r"\S"))]
    pub position_id: String,

    /// Component ES: position's contribution to portfolio Expected Shortfall.
    ///
    /// Parametric: analytical formula using truncated normal moments.
    /// ```text
    /// CES_i = -w_i * (Sigma * w)_i / sigma_p * phi(z_alpha) / (1 - alpha)
    /// ```
    ///
    /// Historical: probability-weighted position P&L over the exact loss-tail
    /// mass. Boundary ties share their tail weight equally.
    /// ```text
    /// CES_i = E[L_i | L_portfolio > VaR_portfolio]
    /// ```
    pub component_es: f64,

    /// Component ES as a fraction of total portfolio ES, or `None` when
    /// `portfolio_es` is zero.
    pub relative_es: Option<f64>,

    /// Marginal ES: per-unit sensitivity of portfolio ES to this position.
    ///
    /// `None` when the engine cannot produce a true gradient (e.g.
    /// historical mode without finite-difference repricing).
    pub marginal_es: Option<f64>,
}

// Aggregate result

finstack_quant_core::wire_fields! {
    /// Complete position-level risk decomposition of a portfolio.
    ///
    /// Contains VaR and ES decompositions for every position, along with
    /// portfolio-level totals. Values retain the original exposure basis
    /// (return units or a common reporting currency) and source horizon.
    ///
    /// # Euler Decomposition Property
    ///
    /// Under the parametric (normal) assumption:
    /// ```text
    /// sum(component_var_i) == portfolio_var  (exact)
    /// sum(component_es_i)  == portfolio_es   (exact)
    /// ```
    ///
    /// Historical VaR uses ES-proportional allocation. Both sets of signed
    /// allocations reconcile to their respective loss-clipped totals.
    ///
    /// # References
    ///
    /// - Tasche (2008): Capital allocation with Euler's method. `docs/REFERENCES.md#tasche-2008-capital-allocation`
    /// - Meucci (2005): Risk and Asset Allocation. `docs/REFERENCES.md#meucci-risk-and-asset-allocation`
    /// - Litterman (1996): Hot Spots and Hedges. `docs/REFERENCES.md#litterman-1996-hotspots`
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct PositionRiskDecomposition {
        /// Unclipped signed boundary VaR P&L before loss clamping (`min(raw, 0)`).
        ///
        /// Equals [`Self::portfolio_var`] in parametric mode. Preserves positive
        /// signed gain tails in historical mode when [`Self::portfolio_var`] is `0.0`.
        pub raw_portfolio_var: f64,

        /// Unclipped signed tail mean ES P&L before loss clamping (`min(raw, 0)`).
        ///
        /// Equals [`Self::portfolio_es`] in parametric mode. Preserves positive
        /// signed gain tails in historical mode when [`Self::portfolio_es`] is `0.0`.
        pub raw_portfolio_es: f64,

        /// Total portfolio VaR (loss-clipped at zero for historical tails).
        ///
        /// Loss convention (workspace-wide): VaR follows the P&L sign, so
        /// losses are reported as **negative** numbers, matching the
        /// factor-level engines and `analytics::value_at_risk`.
        pub portfolio_var: f64,

        /// Total portfolio Expected Shortfall (loss-clipped at zero for historical tails).
        ///
        /// Same loss convention as [`Self::portfolio_var`]; ES lies at or
        /// beyond VaR in the loss tail (`portfolio_es <= portfolio_var`).
        pub portfolio_es: f64,

        /// Confidence level used for both VaR and ES.
        pub confidence: f64,

        /// Empirical tail mass `(1 - confidence) * n_scenarios` in observation
        /// equivalents (`None` in parametric mode). Confidence uses its shortest
        /// round-trip decimal spelling. Only the published mass is rounded to
        /// binary64. Two observations qualify a calculation without establishing
        /// statistical adequacy.
        pub tail_mass: Option<f64>,

        /// Method used for decomposition.
        pub method: DecompositionMethod,

        /// Rule used to allocate signed VaR to positions.
        pub var_allocation: VarAllocation,

        /// Per-position VaR decomposition.
        pub var_contributions: Vec<PositionVarContribution>,

        /// Per-position ES decomposition.
        pub es_contributions: Vec<PositionEsContribution>,

        /// Number of positions in the portfolio.
        pub n_positions: usize,

        /// Residual from Euler decomposition (should be near zero).
        ///
        /// `residual = portfolio_var - sum(component_var_i)`.
        /// Only meaningful for the parametric engine, where a non-zero residual
        /// signals a numerical issue (ill-conditioned covariance, floating-point
        /// accumulation error).
        ///
        /// `None` in historical mode. ES-proportional allocation makes the
        /// residual algebraically zero by construction, so it carries no
        /// diagnostic information.
        pub euler_residual: Option<f64>,
    }

    #[serde(remote = "PositionRiskDecomposition", deny_unknown_fields)]
    struct DecompositionWire;
}

finstack_quant_core::checked_wire!(
    PositionRiskDecomposition,
    DecompositionWire,
    PositionRiskDecomposition::validate_positions
);

impl PositionRiskDecomposition {
    pub(in crate::risk) fn validate_positions(&self) -> Result<()> {
        if !matches!(
            (self.method, self.var_allocation),
            (DecompositionMethod::Parametric, VarAllocation::Euler)
                | (
                    DecompositionMethod::Historical,
                    VarAllocation::EsProportional
                )
        ) {
            return Err(finstack_quant_core::Error::Validation(
                "var_allocation does not match decomposition method".into(),
            ));
        }
        let var = validate_position_ids(self.var_contributions.iter().map(|row| &row.position_id))?;
        let es = validate_position_ids(self.es_contributions.iter().map(|row| &row.position_id))?;
        // ES rows are joined by ID and cannot introduce positions.
        if var.len() != self.n_positions || !es.is_subset(&var) {
            return Err(finstack_quant_core::Error::Validation(
                "VaR position_ids must match n_positions and include all ES position_ids".into(),
            ));
        }
        finstack_quant_core::validation::validate_tail_confidence(self.confidence, "confidence")?;
        let historical = self.method == DecompositionMethod::Historical;
        let raw = (self.raw_portfolio_var, self.raw_portfolio_es);
        let clipped = (self.portfolio_var, self.portfolio_es);
        let valid_mass = match self.tail_mass {
            Some(mass) if historical => {
                mass.is_finite()
                    && if self.n_positions == 0 {
                        mass == 0.0
                    } else {
                        mass >= 2.0
                    }
            }
            None => !historical,
            _ => false,
        };
        if !valid_mass
            || !self.raw_portfolio_var.is_finite()
            || !self.raw_portfolio_es.is_finite()
            || clipped
                != (
                    self.raw_portfolio_var.min(0.0),
                    self.raw_portfolio_es.min(0.0),
                )
            || (!historical && clipped != raw)
            || self.euler_residual.is_some() == historical
            || self.euler_residual.is_some_and(|x| !x.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(
                "risk totals, residual or tail mass disagree with the method".into(),
            ));
        }
        let es_by_id: FxHashMap<_, _> = self
            .es_contributions
            .iter()
            .map(|row| (row.position_id.as_str(), row))
            .collect();
        let normal_ratio = if historical {
            if self.raw_portfolio_es > self.raw_portfolio_var {
                return Err(finstack_quant_core::Error::Validation(
                    "historical ES cannot exceed the signed VaR boundary".into(),
                ));
            }
            None
        } else {
            let (z, multiplier) = tail_multipliers(self.confidence)?;
            let ratio = z / multiplier;
            if !valid_product(self.portfolio_var, self.portfolio_es, ratio) {
                return Err(finstack_quant_core::Error::Validation(
                    "normal VaR/ES disagree with confidence".into(),
                ));
            }
            Some(ratio)
        };
        for row in &self.es_contributions {
            validate_component(
                row.component_es,
                self.portfolio_es,
                row.relative_es,
                row.marginal_es,
                historical,
            )?;
        }
        // Removal risk is elected once for the entire portfolio.
        let incremental = self
            .var_contributions
            .first()
            .is_some_and(|row| row.incremental_var.is_some());
        for row in &self.var_contributions {
            if row.incremental_var.is_some() != incremental {
                return Err(finstack_quant_core::Error::Validation(
                    "partial incremental VaR vector".into(),
                ));
            }
            validate_component(
                row.component_var,
                self.portfolio_var,
                row.relative_var,
                row.marginal_var,
                historical,
            )?;
            // Removing a position leaves nonpositive signed VaR. The
            // last removal always leaves an empty portfolio.
            if row.incremental_var.is_some_and(|x| {
                historical
                    || !x.is_finite()
                    || x < self.portfolio_var
                    || (self.n_positions == 1 && Some(x) != Some(self.portfolio_var))
            }) {
                return Err(finstack_quant_core::Error::Validation(
                    "invalid incremental VaR".into(),
                ));
            }
            // A standalone display projection can omit ES rows. A report
            // requires every ID and therefore checks every linked pair.
            let Some(ces) = es_by_id.get(row.position_id.as_str()) else {
                continue;
            };
            if let Some(ratio) = normal_ratio {
                if row.relative_var != ces.relative_es
                    || !valid_product(row.component_var, ces.component_es, ratio)
                    || row
                        .marginal_var
                        .zip(ces.marginal_es)
                        .is_some_and(|(v, e)| !valid_product(v, e, ratio))
                {
                    return Err(finstack_quant_core::Error::Validation(
                        "inconsistent normal VaR/ES allocation".into(),
                    ));
                }
            } else {
                let expected = historical_component_var(
                    ces.component_es,
                    self.portfolio_var,
                    self.portfolio_es,
                )?;
                if row.component_var.partial_cmp(&expected) != Some(std::cmp::Ordering::Equal) {
                    return Err(finstack_quant_core::Error::Validation(
                        "historical VaR allocation disagrees with position ES".into(),
                    ));
                }
            }
        }
        let components: Vec<_> = self
            .var_contributions
            .iter()
            .map(|row| row.component_var)
            .collect();
        let sum =
            super::super::verify_conservation(self.portfolio_var, &components, "component VaR")
                .map_err(|error| finstack_quant_core::Error::Validation(error.to_string()))?;
        if !historical && self.euler_residual != Some(self.portfolio_var - sum) {
            return Err(finstack_quant_core::Error::Validation(
                "inconsistent Euler residual".into(),
            ));
        }
        if es.len() == self.n_positions {
            let components: Vec<_> = self
                .es_contributions
                .iter()
                .map(|row| row.component_es)
                .collect();
            super::super::verify_conservation(self.portfolio_es, &components, "component ES")
                .map_err(|error| finstack_quant_core::Error::Validation(error.to_string()))?;
        }
        Ok(())
    }

    /// Export one row per VaR contribution with ES values matched by position ID.
    ///
    /// Rows keep the order of the VaR contributions. Positions without a
    /// matching ES contribution have null ES columns. VaR and ES monetary
    /// fields use the portfolio's base currency and the loss-signed convention.
    ///
    /// # Errors
    ///
    /// Rejects blank, duplicate or inconsistent position IDs, invalid
    /// decomposition fields or nonconserving complete allocations.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate_positions()?;
        let es_by_position: FxHashMap<_, _> = self
            .es_contributions
            .iter()
            .map(|row| (row.position_id.as_str(), row))
            .collect();
        let rows = &self.var_contributions;
        let matched_es: Vec<_> = rows
            .iter()
            .map(|row| es_by_position.get(row.position_id.as_str()).copied())
            .collect();
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "position_id",
                    TableColumnData::String(
                        rows.iter().map(|row| row.position_id.clone()).collect(),
                    ),
                ),
                TableColumn::new(
                    "component_var",
                    TableColumnData::Float64(rows.iter().map(|row| row.component_var).collect()),
                ),
                TableColumn::new(
                    "relative_var",
                    TableColumnData::NullableFloat64(
                        rows.iter().map(|row| row.relative_var).collect(),
                    ),
                ),
                TableColumn::new(
                    "marginal_var",
                    TableColumnData::NullableFloat64(
                        rows.iter().map(|row| row.marginal_var).collect(),
                    ),
                ),
                TableColumn::new(
                    "incremental_var",
                    TableColumnData::NullableFloat64(
                        rows.iter().map(|row| row.incremental_var).collect(),
                    ),
                ),
                TableColumn::new(
                    "component_es",
                    TableColumnData::NullableFloat64(
                        matched_es
                            .iter()
                            .map(|row| row.map(|es| es.component_es))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "relative_es",
                    TableColumnData::NullableFloat64(
                        matched_es
                            .iter()
                            .map(|row| row.and_then(|es| es.relative_es))
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "marginal_es",
                    TableColumnData::NullableFloat64(
                        matched_es
                            .iter()
                            .map(|row| row.and_then(|es| es.marginal_es))
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }

    /// Look up one position's component VaR by identifier.
    ///
    /// # Arguments
    ///
    /// * `position_id` - Position identifier exactly as it appears in
    ///   [`PositionVarContribution::position_id`].
    ///
    /// # Returns
    ///
    /// The position's allocated component VaR (loss convention, same
    /// units as [`Self::portfolio_var`]).
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::InputError::NotFound`] when the
    /// decomposition holds no contribution for `position_id`, and a validation
    /// error for invalid identifiers, incompatible method and tail fields
    /// or nonconserving complete allocations.
    pub fn component_var(&self, position_id: &str) -> finstack_quant_core::Result<f64> {
        self.validate_positions()?;
        self.var_contributions
            .iter()
            .find(|row| row.position_id == position_id)
            .map(|row| row.component_var)
            .ok_or_else(|| {
                finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound {
                    id: format!("position '{position_id}' in decomposition"),
                })
            })
    }
}

// Shared math helpers

use super::super::{PreparedHistoricalScenarios, kernel::validate_position_ids, tail_multipliers};

// Normal components, totals and shares are rounded independently from
// scaled quantities. Compare in one binary exponent to avoid intermediate
// overflow, including an absolute rounding quantum for subnormal operands.
fn valid_product(value: f64, lhs: f64, rhs: f64) -> bool {
    if value == 0.0 || lhs == 0.0 || rhs == 0.0 {
        return value == 0.0 && (lhs == 0.0 || rhs == 0.0);
    }
    let product = ScaledFloat::new(lhs).mul_scaled(ScaledFloat::new(rhs));
    let actual = ScaledFloat::new(value);
    let exponent = product.exponent().max(actual.exponent());
    // Each subnormal operand carries at most half a binary64 quantum
    // of absolute error. Propagate that uncertainty in product units:
    // q for the output and q*(|lhs|+|rhs|+q) for its two factors.
    let q = ScaledFloat::normalize(1., -1075);
    let bound = 16.0 * f64::EPSILON
        + q.at_exponent(exponent)
        + q.mul_scaled(ScaledFloat::new(lhs.abs()))
            .at_exponent(exponent)
        + q.mul_scaled(ScaledFloat::new(rhs.abs()))
            .at_exponent(exponent)
        + q.mul_scaled(q).at_exponent(exponent);
    value.is_sign_negative() == product.significand().is_sign_negative()
        && (product.at_exponent(exponent) - actual.at_exponent(exponent)).abs() <= bound
}

fn validate_component(
    component: f64,
    total: f64,
    share: Option<f64>,
    marginal: Option<f64>,
    historical: bool,
) -> Result<()> {
    let valid = component.is_finite()
        && share.is_none_or(f64::is_finite)
        && marginal.is_none_or(f64::is_finite)
        && if total == 0.0 {
            component == 0.0 && share.is_none() && marginal.is_none()
        } else if historical {
            marginal.is_none() && share == super::super::kernel::loss_share(component, total)?
        } else {
            marginal.is_some_and(|x| x != 0.0 || component == 0.0)
                && share.is_some_and(|fraction| valid_product(component, total, fraction))
        };
    if !valid {
        return Err(finstack_quant_core::Error::Validation(
            "invalid component, signed share or marginal".into(),
        ));
    }
    Ok(())
}

// Validation helpers

fn validate_decomposition_inputs(
    weights: &[f64],
    covariance: &[f64],
    position_ids: &[String],
    confidence: f64,
) -> finstack_quant_core::Result<()> {
    validate_position_ids(position_ids)?;
    let n = weights.len();

    if n != position_ids.len() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "weights length ({n}) must match position_ids length ({})",
            position_ids.len()
        )));
    }

    if n.checked_mul(n) != Some(covariance.len()) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "covariance length ({}) must be {n}x{n}",
            covariance.len()
        )));
    }

    finstack_quant_core::validation::validate_tail_confidence(confidence, "confidence")?;

    if weights.iter().any(|v| !v.is_finite()) {
        return Err(finstack_quant_core::Error::Validation(
            "weight entries must be finite".to_string(),
        ));
    }

    // Finiteness, symmetry and positive semi-definiteness via the
    // pivoted Cholesky supplied by core. The factor-level engine instead
    // consumes an immutable, already validated `FactorCovarianceMatrix`. A
    // strict positive-definite factorization
    // would reject rank-deficient PSD covariance — perfectly collinear
    // positions, factor structure `B Σ_f Bᵀ + D` with singular `Σ_f`, or
    // sample covariance with fewer observations than positions — all of
    // which are valid risk inputs: Euler allocation only requires
    // `σ_p = √(wᵀΣw) ≥ 0`.
    if n > 0 {
        crate::covariance::validate_covariance_matrix(covariance, n)?;
    }

    Ok(())
}

// Parametric engine

/// Decompose portfolio VaR and ES into position contributions via parametric
/// Euler allocation.
///
/// Uses the multivariate normal assumption to decompose VaR and ES
/// analytically via Euler allocation. Fast and exact under normality.
///
/// # Mathematical Background
///
/// Under the normal model, portfolio return `r_p = w'r` has:
/// ```text
/// sigma_p = sqrt(w' * Sigma * w)
/// VaR_p   = -z_alpha * sigma_p  (zero-mean assumption; losses negative)
/// ```
///
/// The Euler decomposition exploits the positive homogeneity of VaR:
/// ```text
/// VaR_p = sum_i (w_i * dVaR/dw_i) = sum_i CVaR_i
/// ```
///
/// # Arguments
///
/// * `position_ids` - Ordered, unique, nonblank position identifiers matching
///   the weights and both covariance axes.
/// * `weights` - Signed dimensionless weights for return risk or exposures in
///   one currency for monetary risk. These are used without normalization.
/// * `covariance` - Position-return covariance matrix (`n x n`, row-major,
///   symmetric positive semidefinite) for the requested common horizon.
///   The kernel applies no time scaling. Use [`crate::risk::position_risk_report`]
///   to carry the horizon and units explicitly.
/// * `confidence` - Tail confidence as a decimal probability strictly inside
///   `(0.5, 1)`.
/// * `compute_incremental` - Whether to compute leave-one-out incremental VaR
///   (one reduced covariance calculation per position).
///
/// # Errors
///
/// Returns a validation error if position IDs repeat, dimensions disagree, the covariance
/// matrix is invalid, or the confidence level is out of bounds.
///
/// # References
///
/// - Litterman (1996): Hot Spots and Hedges. `docs/REFERENCES.md#litterman-1996-hotspots`
/// - Tasche (2008): Capital allocation with Euler's method. `docs/REFERENCES.md#tasche-2008-capital-allocation`
pub fn parametric_var_decomposition(
    position_ids: &[String],
    weights: &[f64],
    covariance: &[f64],
    confidence: f64,
    compute_incremental: bool,
) -> finstack_quant_core::Result<PositionRiskDecomposition> {
    validate_decomposition_inputs(weights, covariance, position_ids, confidence)?;

    let n = weights.len();

    if n == 0 {
        return Ok(PositionRiskDecomposition {
            raw_portfolio_var: 0.0,
            raw_portfolio_es: 0.0,
            portfolio_var: 0.0,
            portfolio_es: 0.0,
            confidence,
            tail_mass: None,
            method: DecompositionMethod::Parametric,
            var_allocation: VarAllocation::Euler,
            var_contributions: Vec::new(),
            es_contributions: Vec::new(),
            n_positions: 0,
            euler_residual: Some(0.0),
        });
    }

    let quad = finstack_quant_core::math::linalg::symmetric_quadratic_form(covariance, weights)?;
    let (z_alpha, es_multiplier) = tail_multipliers(confidence)?;

    let portfolio_var = quad.scaled_total(-z_alpha)?;
    let portfolio_es = quad.scaled_total(-es_multiplier)?;

    let mut var_contributions = Vec::with_capacity(n);
    let mut es_contributions = Vec::with_capacity(n);
    let mut comp_vars = Vec::with_capacity(n);
    let mut comp_ess = Vec::with_capacity(n);

    for (i, position_id) in position_ids.iter().enumerate() {
        let component_var = quad.scaled_component(i, -z_alpha)?;
        let marginal_var = quad.scaled_marginal(i, -z_alpha)?;
        let relative_var = quad.relative_share(i)?;

        let component_es = quad.scaled_component(i, -es_multiplier)?;
        let marginal_es = quad.scaled_marginal(i, -es_multiplier)?;
        let relative_es = quad.relative_share(i)?;

        comp_vars.push(component_var);
        comp_ess.push(component_es);

        var_contributions.push(PositionVarContribution {
            position_id: position_id.clone(),
            component_var,
            relative_var,
            marginal_var,
            incremental_var: None,
        });

        es_contributions.push(PositionEsContribution {
            position_id: position_id.clone(),
            component_es,
            relative_es,
            marginal_es,
        });
    }

    let sum_component_var =
        super::super::verify_conservation(portfolio_var, &comp_vars, "parametric position VaR")?;
    super::super::verify_conservation(portfolio_es, &comp_ess, "parametric position ES")?;

    // Leave-one-out incremental VaR using checked quadratic evaluation on original weights.
    if compute_incremental && n > 1 {
        // Rationalize sigma - sigma_without. Direct subtraction of the
        // rounded risks can erase a representable incremental VaR entirely.
        // v - v_without = w_k * row_k dot (2w with w_k counted only once).
        let sigma = quad.volatility_scaled()?;
        let mut doubled: Vec<_> = weights
            .iter()
            .map(|&w| ScaledFloat::normalize(w, 1))
            .collect();
        for (k, contribution) in var_contributions.iter_mut().enumerate() {
            let reduced = finstack_quant_core::math::linalg::symmetric_quadratic_form_excluding(
                covariance, weights, k,
            )?;
            let without = reduced.volatility_scaled()?;
            let change = if weights[k] == 0.0 {
                0.0
            } else if without.is_zero() {
                portfolio_var
            } else if sigma.is_zero() || without.exponent() + 2 <= sigma.exponent() {
                // With the smaller volatility below half the larger,
                // subtraction is well conditioned. Add the nonnegative
                // removal benefit directly so rounding can never produce
                // an increment below full VaR near a zero reduced book.
                sigma
                    .mul_scaled(ScaledFloat::new(-z_alpha))
                    .add_scaled(without.mul_scaled(ScaledFloat::new(z_alpha)))
                    .checked_value()?
            } else {
                let weight = ScaledFloat::new(weights[k]);
                doubled[k] = weight;
                let variance_delta =
                    scaled_float_dot(&covariance[k * n..(k + 1) * n], &doubled)?.mul_scaled(weight);
                doubled[k] = ScaledFloat::normalize(weights[k], 1);
                variance_delta
                    .div_scaled(sigma.add_scaled(without))
                    .mul_scaled(ScaledFloat::new(-z_alpha))
                    .checked_value()?
            };
            contribution.incremental_var = Some(change);
        }
    } else if compute_incremental && n == 1 {
        var_contributions[0].incremental_var = Some(portfolio_var);
    }

    let euler_residual = Some(portfolio_var - sum_component_var);

    Ok(PositionRiskDecomposition {
        raw_portfolio_var: portfolio_var,
        raw_portfolio_es: portfolio_es,
        portfolio_var,
        portfolio_es,
        confidence,
        tail_mass: None,
        method: DecompositionMethod::Parametric,
        var_allocation: VarAllocation::Euler,
        var_contributions,
        es_contributions,
        n_positions: n,
        euler_residual,
    })
}

// Historical simulation engine

fn historical_component_var(
    component_es: f64,
    portfolio_var: f64,
    portfolio_es: f64,
) -> Result<f64> {
    if portfolio_var == 0.0 {
        return Ok(0.0);
    }
    if portfolio_es >= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "negative VaR requires negative ES".into(),
        ));
    }
    // The ratio can be smaller than binary64 even when every requested
    // component is representable. Keep its exponent until after scaling.
    let ratio = ScaledFloat::new(portfolio_var).div_scaled(ScaledFloat::new(portfolio_es));
    ScaledFloat::new(component_es)
        .mul_scaled(ratio)
        .checked_value()
}

/// Decompose portfolio VaR and ES from per-position scenario P&Ls via
/// historical simulation.
///
/// Decomposes VaR and ES by attributing portfolio losses to individual
/// positions within the exact empirical tail mass. Position ES contributions
/// use the same probability weights as portfolio ES and sum to its total.
///
/// # Algorithm
///
/// 1. Compute portfolio P&L for each scenario: PnL_p(s) = sum_i PnL_i(s)
/// 2. Sort scenarios by portfolio P&L (ascending = worst first)
/// 3. Assign exactly `(1-confidence) * n_scenarios` observations of tail mass,
///    sharing fractional boundary mass equally across tied portfolio P&Ls.
/// 4. Component ES: weighted mean of each position's signed P&L in that tail.
/// 5. Component VaR: CVaR_i = CES_i * (VaR_p / ES_p) when VaR is negative.
///    A clipped zero measure has zero components and undefined shares.
///
/// The scenarios arrive already validated and sorted by
/// `PreparedHistoricalScenarios::prepare`, which is shared with the stress
/// attribution of the same request in [`crate::risk::position_risk_report`].
///
/// # References
///
/// - Hallerbach (2003): Decomposing portfolio Value-at-Risk. `docs/REFERENCES.md#hallerbach-2003-decomposing-var`
pub(in crate::risk) fn historical_var_decomposition_prepared(
    prepared: &PreparedHistoricalScenarios<'_>,
) -> Result<PositionRiskDecomposition> {
    let position_ids = prepared.position_ids;
    let n_scenarios = prepared.n_scenarios;
    let confidence = prepared.confidence;
    let n = position_ids.len();

    if n == 0 || n_scenarios == 0 {
        return Ok(PositionRiskDecomposition {
            raw_portfolio_var: 0.0,
            raw_portfolio_es: 0.0,
            portfolio_var: 0.0,
            portfolio_es: 0.0,
            confidence,
            tail_mass: Some(0.0),
            method: DecompositionMethod::Historical,
            var_allocation: VarAllocation::EsProportional,
            var_contributions: Vec::new(),
            es_contributions: Vec::new(),
            n_positions: n,
            euler_residual: None,
        });
    }

    let tail = &prepared.tail;
    let portfolio_pnls = &prepared.portfolio_pnls;
    // Every row on the weighted boundary has the same signed portfolio P&L.
    let raw_portfolio_var = portfolio_pnls[tail.before_boundary].1;
    let raw_portfolio_es = prepared.portfolio_tail_mean;
    let portfolio_var = raw_portfolio_var.min(0.0);
    let portfolio_es = raw_portfolio_es.min(0.0);
    if !raw_portfolio_var.is_finite()
        || !raw_portfolio_es.is_finite()
        || !portfolio_var.is_finite()
        || !portfolio_es.is_finite()
    {
        return Err(finstack_quant_core::Error::Validation(
            "historical portfolio VaR/ES is not finite".into(),
        ));
    }

    let component_es_vec = if portfolio_es == 0.0 {
        vec![0.0; n]
    } else {
        prepared.position_tail_means.clone()
    };
    if let Some(&bad) = component_es_vec.iter().find(|v| !v.is_finite()) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "non-finite historical component ES ({bad})"
        )));
    }

    // ES-proportional VaR allocation: CVaR_i = CES_i * (VaR / ES).
    // No small-ES cutoff: a tiny nonzero ES still allocates portfolio VaR
    // unless VaR itself or ES is genuinely zero.
    let component_var_vec: Vec<f64> = component_es_vec
        .iter()
        .map(|&ces| historical_component_var(ces, portfolio_var, portfolio_es))
        .collect::<Result<_>>()?;

    super::super::verify_conservation(portfolio_es, &component_es_vec, "historical component ES")?;
    super::super::verify_conservation(
        portfolio_var,
        &component_var_vec,
        "historical component VaR",
    )?;

    // Marginal VaR/ES are not analytically available from raw scenario
    // P&Ls: they require either position weights (to differentiate)
    // or a finite-difference repricing engine. Report None rather than
    // a misleading proxy value.
    let mut var_contributions = Vec::with_capacity(n);
    let mut es_contributions = Vec::with_capacity(n);

    for i in 0..n {
        let relative_var = super::super::kernel::loss_share(component_var_vec[i], portfolio_var)?;
        let relative_es = prepared.position_loss_shares[i];

        var_contributions.push(PositionVarContribution {
            position_id: position_ids[i].clone(),
            component_var: component_var_vec[i],
            relative_var,
            marginal_var: None,
            incremental_var: None,
        });

        es_contributions.push(PositionEsContribution {
            position_id: position_ids[i].clone(),
            component_es: component_es_vec[i],
            relative_es,
            marginal_es: None,
        });
    }

    Ok(PositionRiskDecomposition {
        raw_portfolio_var,
        raw_portfolio_es,
        portfolio_var,
        portfolio_es,
        confidence,
        tail_mass: Some(tail.tail_mass),
        method: DecompositionMethod::Historical,
        var_allocation: VarAllocation::EsProportional,
        var_contributions,
        es_contributions,
        n_positions: n,
        euler_residual: None,
    })
}

/// Flatten per-position scenario P&Ls into a scenario-major buffer.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when the number of rows
/// does not equal `n_positions`, rows have inconsistent scenario counts, or the
/// flattened buffer size overflows `usize`.
///
/// # Arguments
///
/// * `position_pnls` - Position-major P&L matrix with one row per position.
/// * `n_positions` - Expected number of position rows.
pub fn flatten_position_pnls(
    position_pnls: &[Vec<f64>],
    n_positions: usize,
) -> finstack_quant_core::Result<(Vec<f64>, usize)> {
    if position_pnls.len() != n_positions {
        return Err(finstack_quant_core::Error::Validation(format!(
            "position_pnls must have {n_positions} rows, got {}",
            position_pnls.len()
        )));
    }
    if n_positions == 0 {
        return Ok((Vec::new(), 0));
    }
    let n_scenarios = position_pnls[0].len();
    for (index, row) in position_pnls.iter().enumerate() {
        if row.len() != n_scenarios {
            return Err(finstack_quant_core::Error::Validation(format!(
                "position_pnls row {index} has {} scenarios, expected {n_scenarios}",
                row.len()
            )));
        }
    }
    let capacity = n_scenarios.checked_mul(n_positions).ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "flattened P&L buffer size overflows usize for n_scenarios ({n_scenarios}) * \
             n_positions ({n_positions})"
        ))
    })?;
    let mut flat = Vec::with_capacity(capacity);
    for scenario in 0..n_scenarios {
        for row in position_pnls {
            flat.push(row[scenario]);
        }
    }
    Ok((flat, n_scenarios))
}
