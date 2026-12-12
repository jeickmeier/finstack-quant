//! Toggle exercise models for PIK/cash coupon decisions.
//!
//! Models the borrower's decision to pay-in-kind (PIK) or pay cash at each
//! coupon date. The toggle decision depends on observable credit state and can
//! follow a hard threshold rule, a stochastic (sigmoid) model, or an optimal
//! exercise strategy via nested Monte Carlo.
//!
//! # Supported Models
//!
//! - **Threshold**: PIK when a credit metric crosses a boundary (above or below).
//! - **Stochastic**: PIK probability is a smooth sigmoid function of credit state.
//! - **OptimalExercise**: Nested MC for optimal toggle decision.
//!
//! # Examples
//!
//! ```
//! use finstack_quant_models::credit::{
//!     CreditState, CreditStateVariable, ThresholdDirection, ToggleExerciseModel,
//! };
//!
//! let model = ToggleExerciseModel::threshold(
//!     CreditStateVariable::HazardRate, 0.15, ThresholdDirection::Above,
//! )?;
//! let state = CreditState::new(0.20, None, 0.0, 0.0, 0.0, None)?;
//! assert!(model.should_pik(&state, 0.5)?);
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

use finstack_quant_core::math::random::Pcg64Rng;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Observable credit state at a point in time.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CreditState {
    /// Current hazard rate (annualised instantaneous default intensity).
    pub hazard_rate: f64,
    /// Distance-to-default (number of standard deviations from the default point).
    pub distance_to_default: Option<f64>,
    /// Leverage ratio (debt / assets).
    pub leverage: f64,
    /// Accreted (PIK-augmented) notional outstanding.
    pub accreted_notional: f64,
    /// Cash coupon amount due at this decision date.
    #[serde(default)]
    pub coupon_due: f64,
    /// Fair value of the firm's assets, if available.
    pub asset_value: Option<f64>,
}

impl CreditState {
    /// Build a credit state, rejecting non-finite values that JSON cannot
    /// carry.
    ///
    /// # Arguments
    ///
    /// * `hazard_rate` - Annualised instantaneous default intensity as a
    ///   decimal (`0.05` is 5% per year).
    /// * `distance_to_default` - Optional distance to default in standard
    ///   deviations; `None` is read as maximally stressed (`0.0`) by a
    ///   distance-to-default toggle rule.
    /// * `leverage` - Debt-to-assets ratio.
    /// * `accreted_notional` - PIK-augmented notional outstanding, in the
    ///   debt's monetary units.
    /// * `coupon_due` - Cash coupon amount due at this decision date, in the
    ///   same units as `accreted_notional`.
    /// * `asset_value` - Optional fair value of the firm's assets, in the same
    ///   units; `None` lets the optimal-exercise rule infer it from leverage.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] naming the first non-finite value.
    pub fn new(
        hazard_rate: f64,
        distance_to_default: Option<f64>,
        leverage: f64,
        accreted_notional: f64,
        coupon_due: f64,
        asset_value: Option<f64>,
    ) -> Result<Self> {
        for (label, value) in [
            ("CreditState: hazard_rate", Some(hazard_rate)),
            ("CreditState: distance_to_default", distance_to_default),
            ("CreditState: leverage", Some(leverage)),
            ("CreditState: accreted_notional", Some(accreted_notional)),
            ("CreditState: coupon_due", Some(coupon_due)),
            ("CreditState: asset_value", asset_value),
        ] {
            if let Some(value) = value {
                finstack_quant_core::validation::validate_f64_finite(value, label)?;
            }
        }
        Ok(Self {
            hazard_rate,
            distance_to_default,
            leverage,
            accreted_notional,
            coupon_due,
            asset_value,
        })
    }

    /// Export this credit state observation as a single-row [`finstack_quant_core::table::TableEnvelope`].
    ///
    /// Columns are `hazard_rate`, nullable `distance_to_default`, `leverage`,
    /// `accreted_notional`, `coupon_due`, and nullable `asset_value`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "hazard_rate",
                    TableColumnData::Float64(vec![self.hazard_rate]),
                ),
                TableColumn::new(
                    "distance_to_default",
                    TableColumnData::NullableFloat64(vec![self.distance_to_default]),
                ),
                TableColumn::new("leverage", TableColumnData::Float64(vec![self.leverage])),
                TableColumn::new(
                    "accreted_notional",
                    TableColumnData::Float64(vec![self.accreted_notional]),
                ),
                TableColumn::new(
                    "coupon_due",
                    TableColumnData::Float64(vec![self.coupon_due]),
                ),
                TableColumn::new(
                    "asset_value",
                    TableColumnData::NullableFloat64(vec![self.asset_value]),
                ),
            ],
            Default::default(),
        )
    }
}

/// Which credit metric drives the toggle decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CreditStateVariable {
    /// Use the hazard rate.
    HazardRate,
    /// Use the distance-to-default.
    DistanceToDefault,
    /// Use the leverage ratio.
    Leverage,
}

/// Direction for threshold comparison.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThresholdDirection {
    /// PIK when state > threshold (e.g., hazard rate above limit).
    Above,
    /// PIK when state < threshold (e.g., distance-to-default below limit).
    Below,
}

/// Toggle exercise model for PIK/cash decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToggleExerciseModel {
    /// Hard threshold: PIK when credit metric crosses boundary.
    Threshold(ThresholdToggle),
    /// Stochastic: PIK probability is smooth sigmoid of credit state.
    Stochastic(StochasticToggle),
    /// Optimal exercise via nested Monte Carlo simulation.
    OptimalExercise(OptimalToggle),
}

/// Hard threshold toggle configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ThresholdToggle {
    /// Credit metric to observe.
    pub state_variable: CreditStateVariable,
    /// Threshold value.
    pub threshold: f64,
    /// Direction for comparison.
    pub direction: ThresholdDirection,
}

/// Stochastic (sigmoid) toggle configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StochasticToggle {
    /// Credit metric to observe.
    pub state_variable: CreditStateVariable,
    /// Intercept of the logistic function: `P(PIK) = 1 / (1 + exp(-(intercept + sensitivity * state)))`.
    pub intercept: f64,
    /// Sensitivity (slope) of the logistic function with respect to the state variable.
    pub sensitivity: f64,
}

/// Optimal toggle configuration using nested Monte Carlo simulation.
///
/// At each coupon date the toggle runs a small nested MC to estimate the
/// equity value (call-option payoff on the firm's assets) under two
/// scenarios:
///
/// 1. **Cash** – the firm pays out the coupon, reducing asset value by
///    the coupon amount while notional stays unchanged.
/// 2. **PIK** – the coupon accretes to notional (no cash outflow), so
///    asset value is preserved but the default barrier rises.
///
/// PIK is elected when the estimated equity value under PIK exceeds
/// that under cash.  The nested simulation uses a simple GBM forward
/// evolution of asset value with a first-passage barrier check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "OptimalToggleWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct OptimalToggle {
    /// Number of nested Monte Carlo paths for continuation value estimation.
    /// Recommended range: 100–500.
    #[schemars(range(min = 1))]
    nested_paths: usize,
    /// Annualised asset volatility for the nested GBM simulation.
    #[schemars(range(min = 0.0))]
    asset_vol: f64,
    /// Risk-free rate (continuous) used as drift in the nested simulation.
    risk_free_rate: f64,
    /// Forward-looking horizon in years for the nested simulation (e.g. 1.0).
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    horizon: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OptimalToggleWire {
    nested_paths: usize,
    asset_vol: f64,
    risk_free_rate: f64,
    horizon: f64,
}

impl TryFrom<OptimalToggleWire> for OptimalToggle {
    type Error = Error;

    fn try_from(wire: OptimalToggleWire) -> Result<Self> {
        Self::new(
            wire.nested_paths,
            wire.asset_vol,
            wire.risk_free_rate,
            wire.horizon,
        )
    }
}

impl OptimalToggle {
    fn new(nested_paths: usize, asset_vol: f64, risk_free_rate: f64, horizon: f64) -> Result<Self> {
        if nested_paths == 0 {
            return Err(Error::Validation(
                "optimal toggle: nested_paths must be at least 1".to_string(),
            ));
        }
        finstack_quant_core::validation::validate_f64_finite(
            risk_free_rate,
            "optimal toggle: risk_free_rate",
        )?;
        finstack_quant_core::validation::validate_f64_non_negative(
            asset_vol,
            "optimal toggle: asset_vol",
        )?;
        finstack_quant_core::validation::validate_f64_positive(horizon, "optimal toggle: horizon")?;
        Ok(Self {
            nested_paths,
            asset_vol,
            risk_free_rate,
            horizon,
        })
    }

    /// Number of Monte Carlo paths used for each exercise decision.
    pub fn get_nested_paths(&self) -> usize {
        self.nested_paths
    }

    /// Annualised decimal volatility of the firm's assets.
    pub fn get_asset_vol(&self) -> f64 {
        self.asset_vol
    }

    /// Continuously compounded annual drift as a decimal.
    pub fn get_risk_free_rate(&self) -> f64 {
        self.risk_free_rate
    }

    /// Forward simulation horizon in years.
    pub fn get_horizon(&self) -> f64 {
        self.horizon
    }
}

/// Extract the relevant state value for the toggle decision.
///
/// **`DistanceToDefault` fallback:** a missing DD (`None`) is read as `0.0`
/// — i.e. maximally stressed. For a `Below`-threshold rule this makes the
/// toggle deterministically choose the stressed leg (PIK). That pessimistic
/// convention is deliberate (an issuer without a computable DD should not be
/// treated as healthy), but callers configuring a `DistanceToDefault` rule
/// should populate `CreditState::distance_to_default` explicitly rather than
/// rely on it.
fn extract_state_value(state: &CreditState, variable: &CreditStateVariable) -> f64 {
    match variable {
        CreditStateVariable::HazardRate => state.hazard_rate,
        CreditStateVariable::DistanceToDefault => state.distance_to_default.unwrap_or(0.0),
        CreditStateVariable::Leverage => state.leverage,
    }
}

// Optimal toggle: nested Monte Carlo

/// Number of time steps per year in the nested GBM simulation.
const NESTED_STEPS_PER_YEAR: usize = 12;

/// Run a small nested Monte Carlo to decide cash vs PIK.
///
/// For each scenario (cash / PIK) we simulate `o.nested_paths` forward paths
/// of asset value using geometric Brownian motion over `o.horizon` years,
/// checking for a first-passage barrier breach at every time step.  The
/// equity payoff is `max(V(T) - barrier, 0)`; if the firm
/// defaults along the path the equity value is zero.
///
/// Returns `true` (elect PIK) when the estimated equity value under PIK
/// exceeds the equity value under cash.
///
/// Cash and PIK use identical draws and compare undiscounted payoff sums.
/// Their common positive discount factor and path count cancel in the decision;
/// omitting both also prevents numerical underflow from turning the decision
/// into a tie.
fn optimal_toggle_decision(o: &OptimalToggle, state: &CreditState, seed_bits: u64) -> Result<bool> {
    let v = state.asset_value.unwrap_or_else(|| {
        if state.leverage > 0.0 {
            state.accreted_notional / state.leverage
        } else {
            state.accreted_notional * 2.0
        }
    });
    let n = state.accreted_notional;

    if n <= 0.0 {
        return Ok(false);
    }

    let coupon = state.coupon_due.max(0.0);
    if coupon == 0.0 {
        return Ok(false);
    }

    let v_cash_start = (v - coupon).max(0.0);
    let barrier_cash = n;

    let v_pik_start = v;
    let barrier_pik = n + coupon;

    if v_cash_start <= barrier_cash {
        return Ok(true);
    }
    if v_pik_start <= barrier_pik {
        return Ok(false);
    }

    let model = NestedEquityMcModel {
        sigma: o.asset_vol,
        risk_free_rate: o.risk_free_rate,
        horizon: o.horizon,
    };

    let equity_cash =
        nested_equity_mc(o.nested_paths, v_cash_start, barrier_cash, model, seed_bits)?;

    let equity_pik = nested_equity_mc(o.nested_paths, v_pik_start, barrier_pik, model, seed_bits)?;

    Ok(equity_pik > equity_cash)
}

/// Derive a full-entropy `u64` seed from a uniform draw `u` in `[0, 1)`.
///
/// The naive `(u * u64::MAX as f64) as u64` is low-entropy: a `[0, 1)` double
/// carries at most ~52 mantissa bits, and scaling then truncating leaves the
/// low ~11 bits of the result effectively zero, so a whole band of distinct
/// uniforms collapses onto the same seed — weakening the antithetic toggle
/// pairing in [`should_pik`](ToggleExerciseModel::should_pik).
///
/// Instead, capture **every** bit of `u` losslessly via [`f64::to_bits`] and
/// run it through the SplitMix64 finalizer (Steele, Lea & Flood, 2014), whose
/// avalanche property diffuses each input bit across all 64 output bits. Two
/// adjacent doubles therefore produce well-separated, distinct seeds.
#[inline]
fn uniform_to_seed(u: f64) -> u64 {
    // SplitMix64 finalizing mix: a bijection on `u64`, so distinct inputs map
    // to distinct outputs (no collisions) while achieving full avalanche.
    let mut z = u.to_bits();
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Sum terminal equity payoffs over common GBM paths with first-passage default checks.
fn nested_equity_mc(
    num_paths: usize,
    v_start: f64,
    barrier: f64,
    model: NestedEquityMcModel,
    base_seed: u64,
) -> Result<f64> {
    let NestedEquityMcModel {
        sigma,
        risk_free_rate,
        horizon,
    } = model;

    // Already in default at start.
    if v_start <= barrier {
        return Ok(0.0);
    }

    let n_steps = ((horizon * NESTED_STEPS_PER_YEAR as f64).ceil() as usize).max(1);
    let dt = horizon / n_steps as f64;
    let sqrt_dt = dt.sqrt();
    let vol_sqrt_dt = sigma * sqrt_dt;
    let drift = (risk_free_rate - 0.5 * sigma * sigma) * dt;
    let log_v0 = v_start.ln();
    let log_barrier = if barrier > 0.0 {
        barrier.ln()
    } else {
        f64::NEG_INFINITY
    };

    let mut total_payoff = 0.0;

    for path_idx in 0..num_paths {
        let mut nested_rng = Pcg64Rng::new(base_seed, path_idx as u64);
        let mut log_v = log_v0;
        let mut defaulted = false;

        for _step in 0..n_steps {
            let z = nested_rng.normal(0.0, 1.0)?;
            log_v += drift + vol_sqrt_dt * z;

            if log_v <= log_barrier {
                defaulted = true;
                break;
            }
        }

        if !defaulted {
            let equity = (log_v.exp() - barrier).max(0.0);
            total_payoff += equity;
        }
    }

    Ok(total_payoff)
}

#[derive(Debug, Clone, Copy)]
struct NestedEquityMcModel {
    sigma: f64,
    risk_free_rate: f64,
    horizon: f64,
}

impl ToggleExerciseModel {
    /// Create a threshold toggle model: elect PIK when `variable` crosses
    /// `threshold` in `direction`.
    ///
    /// # Arguments
    ///
    /// * `variable` - Credit-state metric the rule observes.
    /// * `threshold` - Boundary in the units of `variable` (a decimal hazard
    ///   rate, standard deviations of distance to default, or a leverage
    ///   ratio).
    /// * `direction` - [`ThresholdDirection::Above`] elects PIK when the
    ///   metric exceeds `threshold`; [`ThresholdDirection::Below`] when it is
    ///   under it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `threshold` is non-finite.
    pub fn threshold(
        variable: CreditStateVariable,
        threshold: f64,
        direction: ThresholdDirection,
    ) -> Result<Self> {
        finstack_quant_core::validation::validate_f64_finite(
            threshold,
            "threshold toggle: threshold",
        )?;
        Ok(Self::Threshold(ThresholdToggle {
            state_variable: variable,
            threshold,
            direction,
        }))
    }

    /// Create a stochastic (sigmoid) toggle model with
    /// `P(PIK) = 1 / (1 + exp(-(intercept + sensitivity * state)))`.
    ///
    /// # Arguments
    ///
    /// * `variable` - Credit-state metric the logistic function reads.
    /// * `intercept` - Logistic intercept (log-odds of PIK at a zero state
    ///   value).
    /// * `sensitivity` - Logistic slope per unit of `variable`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `intercept` or `sensitivity` is
    /// non-finite.
    pub fn stochastic(
        variable: CreditStateVariable,
        intercept: f64,
        sensitivity: f64,
    ) -> Result<Self> {
        finstack_quant_core::validation::validate_f64_finite(
            intercept,
            "stochastic toggle: intercept",
        )?;
        finstack_quant_core::validation::validate_f64_finite(
            sensitivity,
            "stochastic toggle: sensitivity",
        )?;
        Ok(Self::Stochastic(StochasticToggle {
            state_variable: variable,
            intercept,
            sensitivity,
        }))
    }

    /// Create an optimal-exercise toggle model decided by nested Monte Carlo
    /// (see [`OptimalToggle`]).
    ///
    /// # Arguments
    ///
    /// * `nested_paths` - Nested Monte Carlo paths per decision; at least 1
    ///   (100-500 is typical).
    /// * `asset_vol` - Annualised asset volatility as a decimal; non-negative.
    /// * `risk_free_rate` - Continuously compounded risk-free drift as a
    ///   decimal.
    /// * `horizon` - Nested-simulation horizon in years; positive.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `nested_paths` is zero, any rate is
    /// non-finite, `asset_vol` is negative or non-finite, or `horizon` is not
    /// finite and positive.
    pub fn optimal(
        nested_paths: usize,
        asset_vol: f64,
        risk_free_rate: f64,
        horizon: f64,
    ) -> Result<Self> {
        OptimalToggle::new(nested_paths, asset_vol, risk_free_rate, horizon)
            .map(Self::OptimalExercise)
    }

    /// Returns `true` if the borrower elects PIK at this coupon date.
    ///
    /// The decision is a pure function of `state` and the uniform draw `u`,
    /// so antithetic Monte Carlo paths can share identical toggle randomness
    /// across the base and antithetic pair, preserving variance reduction
    /// when toggle decisions are active.
    ///
    /// # Arguments
    ///
    /// * `state` - Observable credit state at the coupon date (hazard rate,
    ///   leverage, distance to default, accreted notional, coupon due, asset
    ///   value).
    /// * `u` - Uniform draw in `[0, 1)`. Ignored by the threshold rule; the
    ///   stochastic rule elects PIK when `u` is below the sigmoid PIK
    ///   probability; the optimal-exercise rule derives the nested Monte
    ///   Carlo seed from every bit of `u`.
    pub fn should_pik(&self, state: &CreditState, u: f64) -> Result<bool> {
        match self {
            Self::Threshold(t) => {
                let value = extract_state_value(state, &t.state_variable);
                Ok(match t.direction {
                    ThresholdDirection::Above => value > t.threshold,
                    ThresholdDirection::Below => value < t.threshold,
                })
            }
            Self::Stochastic(s) => {
                let value = extract_state_value(state, &s.state_variable);
                let p = crate::credit::scoring::logistic(s.intercept + s.sensitivity * value);
                Ok(u < p)
            }
            Self::OptimalExercise(o) => {
                // Derive the nested-MC seed with full entropy: see
                // `uniform_to_seed`. The naive `(u * u64::MAX as f64) as u64`
                // discards the low bits of `u` and weakens antithetic pairing.
                let seed_bits = uniform_to_seed(u);
                optimal_toggle_decision(o, state, seed_bits)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::math::random::Pcg64Rng;

    #[test]
    fn credit_state_labels_are_the_serde_names() {
        use finstack_quant_core::wire::serde_parse;
        assert_eq!(
            serde_parse::<CreditStateVariable>("hazard_rate").unwrap(),
            CreditStateVariable::HazardRate
        );
        assert_eq!(
            serde_parse::<CreditStateVariable>("distance_to_default").unwrap(),
            CreditStateVariable::DistanceToDefault
        );
        assert_eq!(
            serde_parse::<CreditStateVariable>("leverage").unwrap(),
            CreditStateVariable::Leverage
        );
        assert!(serde_parse::<CreditStateVariable>("spread").is_err());
        assert_eq!(
            serde_parse::<ThresholdDirection>("above").unwrap(),
            ThresholdDirection::Above
        );
        assert_eq!(
            serde_parse::<ThresholdDirection>("below").unwrap(),
            ThresholdDirection::Below
        );
        assert!(serde_parse::<ThresholdDirection>("crossed").is_err());
    }

    /// The constructors reject non-finite parameters, which JSON cannot
    /// carry (`serde_json` writes them as `null`).
    #[test]
    fn constructors_reject_non_finite_parameters() {
        assert!(CreditState::new(f64::NAN, None, 0.0, 0.0, 0.0, None).is_err());
        assert!(CreditState::new(0.1, Some(f64::INFINITY), 0.0, 0.0, 0.0, None).is_err());
        assert!(CreditState::new(0.1, None, 0.0, 0.0, 0.0, Some(f64::NAN)).is_err());
        let state = CreditState::new(0.1, Some(2.0), 0.5, 100.0, 2.0, Some(200.0)).unwrap();
        assert!((state.hazard_rate - 0.1).abs() < 1e-15);
        assert_eq!(state.asset_value, Some(200.0));

        let variable = CreditStateVariable::HazardRate;
        let above = ThresholdDirection::Above;
        assert!(ToggleExerciseModel::threshold(variable.clone(), f64::NAN, above).is_err());
        assert!(ToggleExerciseModel::stochastic(variable.clone(), f64::NAN, 1.0).is_err());
        assert!(ToggleExerciseModel::stochastic(variable, 1.0, f64::INFINITY).is_err());
        assert!(ToggleExerciseModel::optimal(0, 0.3, 0.03, 1.0).is_err());
        assert!(ToggleExerciseModel::optimal(100, 0.3, f64::NAN, 1.0).is_err());
        assert!(ToggleExerciseModel::optimal(100, -0.3, 0.03, 1.0).is_err());
        assert!(ToggleExerciseModel::optimal(100, 0.3, 0.03, 0.0).is_err());
        assert_eq!(
            ToggleExerciseModel::optimal(100, 0.3, 0.03, 1.0).unwrap(),
            ToggleExerciseModel::OptimalExercise(OptimalToggle {
                nested_paths: 100,
                asset_vol: 0.3,
                risk_free_rate: 0.03,
                horizon: 1.0,
            })
        );
    }

    #[test]
    fn threshold_piks_above_threshold() {
        let model = ToggleExerciseModel::threshold(
            CreditStateVariable::HazardRate,
            0.15,
            ThresholdDirection::Above,
        )
        .unwrap();
        let state_low = CreditState {
            hazard_rate: 0.10,
            ..Default::default()
        };
        let state_high = CreditState {
            hazard_rate: 0.20,
            ..Default::default()
        };
        assert!(!model.should_pik(&state_low, 0.5).unwrap());
        assert!(model.should_pik(&state_high, 0.5).unwrap());
    }

    #[test]
    fn threshold_piks_below_threshold() {
        let model = ToggleExerciseModel::threshold(
            CreditStateVariable::DistanceToDefault,
            2.0,
            ThresholdDirection::Below,
        )
        .unwrap();
        let state_safe = CreditState {
            distance_to_default: Some(3.0),
            ..Default::default()
        };
        let state_stressed = CreditState {
            distance_to_default: Some(1.5),
            ..Default::default()
        };
        assert!(!model.should_pik(&state_safe, 0.5).unwrap());
        assert!(model.should_pik(&state_stressed, 0.5).unwrap());
    }

    #[test]
    fn stochastic_toggle_probability_increases_with_hazard() {
        let model =
            ToggleExerciseModel::stochastic(CreditStateVariable::HazardRate, -3.0, 20.0).unwrap();
        // Run 10k samples at lambda=0.10 and lambda=0.20
        let count_low: usize = (0..10_000)
            .filter(|i| {
                let u = Pcg64Rng::new(42 + *i as u64, 0).uniform();
                let state = CreditState {
                    hazard_rate: 0.10,
                    ..Default::default()
                };
                model.should_pik(&state, u).unwrap()
            })
            .count();
        let count_high: usize = (0..10_000)
            .filter(|i| {
                let u = Pcg64Rng::new(42 + *i as u64, 0).uniform();
                let state = CreditState {
                    hazard_rate: 0.20,
                    ..Default::default()
                };
                model.should_pik(&state, u).unwrap()
            })
            .count();
        assert!(
            count_high > count_low,
            "Higher hazard should have more PIK: low={count_low}, high={count_high}"
        );
    }

    // Optimal toggle (nested MC) tests

    /// Helper to build an `OptimalToggle` with typical parameters.
    ///
    /// Tests set `CreditState::coupon_due` explicitly for each decision.
    fn make_optimal_toggle(nested_paths: usize) -> OptimalToggle {
        OptimalToggle {
            nested_paths,
            asset_vol: 0.30,
            risk_free_rate: 0.03,
            horizon: 1.0,
        }
    }

    #[test]
    fn optimal_toggle_does_not_panic() {
        let model = ToggleExerciseModel::OptimalExercise(make_optimal_toggle(100));
        let state = CreditState {
            hazard_rate: 0.20,
            leverage: 0.50,
            accreted_notional: 100.0,
            coupon_due: 2.0,
            asset_value: Some(200.0),
            ..Default::default()
        };
        let _ = model.should_pik(&state, 0.5).unwrap();
    }

    #[test]
    fn optimal_toggle_prefers_pik_when_stressed() {
        // When the coupon exceeds the equity cushion (V - N < coupon),
        // paying cash would push asset value below the default barrier.
        // PIK preserves cash and is the only viable survival strategy.
        //
        // Setup: V=104, N=100, coupon=5.
        //   Cash: V_start = 104-5 = 99 < barrier(100) → immediate default!
        //   PIK:  V_start = 104, barrier = 105        → cushion of -1 (also tight)
        //
        // The early-exit liquidity check triggers: cash is not viable,
        // so PIK must be elected.
        let model = ToggleExerciseModel::OptimalExercise(OptimalToggle {
            nested_paths: 200,
            asset_vol: 0.30,
            risk_free_rate: 0.03,
            horizon: 1.0,
        });
        let n = 100.0;
        let v = 104.0; // equity cushion = 4, coupon = 5 → cash breaches barrier
        let state = CreditState {
            hazard_rate: 0.30,
            distance_to_default: Some(0.5),
            leverage: n / v,
            accreted_notional: n,
            coupon_due: 5.0,
            asset_value: Some(v),
        };
        assert!(
            model.should_pik(&state, 0.5).unwrap(),
            "Stressed firm where cash breaches barrier should prefer PIK"
        );
    }

    #[test]
    fn optimal_toggle_prefers_cash_on_exact_tie() {
        // With zero drift and zero volatility, paying cash and PIK leave the
        // same terminal equity value. The model breaks economic ties by paying
        // cash, avoiding unnecessary debt accretion.
        let model = ToggleExerciseModel::OptimalExercise(OptimalToggle {
            nested_paths: 32,
            asset_vol: 0.0,
            risk_free_rate: 0.0,
            horizon: 1.0,
        });
        let n = 100.0;
        let v = n * 3.0;
        let state = CreditState {
            hazard_rate: 0.02,
            distance_to_default: Some(5.0),
            leverage: n / v,
            accreted_notional: n,
            coupon_due: 2.0,
            asset_value: Some(v),
        };
        assert!(
            !model.should_pik(&state, 0.5).unwrap(),
            "Equal continuation values should tie-break to cash"
        );
    }

    #[test]
    fn optimal_toggle_deterministic_with_same_uniform() {
        let model = ToggleExerciseModel::OptimalExercise(make_optimal_toggle(200));
        let state = CreditState {
            hazard_rate: 0.10,
            leverage: 0.60,
            accreted_notional: 100.0,
            coupon_due: 2.0,
            asset_value: Some(166.67),
            ..Default::default()
        };

        let result1 = model.should_pik(&state, 0.12345).unwrap();
        let result2 = model.should_pik(&state, 0.12345).unwrap();

        assert_eq!(
            result1, result2,
            "Same uniform must produce the same toggle decision"
        );
    }

    #[test]
    fn optimal_toggle_returns_false_when_notional_zero() {
        let model = ToggleExerciseModel::OptimalExercise(make_optimal_toggle(100));
        let state = CreditState {
            hazard_rate: 0.10,
            leverage: 0.0,
            accreted_notional: 0.0,
            asset_value: Some(200.0),
            ..Default::default()
        };
        assert!(
            !model.should_pik(&state, 0.5).unwrap(),
            "Zero notional should return false (nothing to toggle)"
        );
    }

    #[test]
    fn payoff_sum_comparison_preserves_ordinary_discounted_decisions_without_underflow_ties() {
        let o = make_optimal_toggle(256);
        let mut positive_decisions = 0;
        for asset in [110.0, 120.0, 166.67, 250.0] {
            for coupon in [1.0, 2.0, 4.0] {
                let state = CreditState {
                    accreted_notional: 100.0,
                    coupon_due: coupon,
                    asset_value: Some(asset),
                    ..Default::default()
                };
                let model = NestedEquityMcModel {
                    sigma: o.asset_vol,
                    risk_free_rate: o.risk_free_rate,
                    horizon: o.horizon,
                };
                let cash =
                    nested_equity_mc(o.nested_paths, asset - coupon, 100.0, model, 777).unwrap();
                let pik =
                    nested_equity_mc(o.nested_paths, asset, 100.0 + coupon, model, 777).unwrap();
                let decision = optimal_toggle_decision(&o, &state, 777).unwrap();
                for discount in [0.0_f64, 0.02, 0.05, 0.2] {
                    let common = (-discount * o.horizon).exp() / o.nested_paths as f64;
                    assert_eq!(decision, pik * common > cash * common);
                }
                if decision {
                    positive_decisions += 1;
                    let underflow = (-1000.0_f64 * o.horizon).exp();
                    assert_eq!(pik * underflow, cash * underflow);
                }
            }
        }
        assert!(
            positive_decisions > 0,
            "grid must exercise a decision lost by discounted underflow"
        );
    }

    #[test]
    fn optimal_toggle_rejects_invalid_parameters_on_direct_and_nested_decode() {
        let valid = ToggleExerciseModel::optimal(1, 0.0, -0.01, 1.0).unwrap();
        let wire = serde_json::to_value(&valid).unwrap();
        assert_eq!(
            serde_json::from_value::<ToggleExerciseModel>(wire.clone()).unwrap(),
            valid
        );
        for (field, value) in [
            ("nested_paths", serde_json::json!(0)),
            ("asset_vol", serde_json::json!(-0.1)),
            ("horizon", serde_json::json!(0.0)),
            ("horizon", serde_json::json!(-1.0)),
        ] {
            let mut invalid = wire.clone();
            invalid["optimal_exercise"][field] = value;
            let direct =
                serde_json::from_value::<OptimalToggle>(invalid["optimal_exercise"].clone());
            let nested = serde_json::from_value::<ToggleExerciseModel>(invalid);
            assert!(direct.unwrap_err().to_string().contains(field));
            assert!(nested.unwrap_err().to_string().contains(field));
        }
    }

    #[test]
    fn removed_equity_discount_rate_is_rejected_by_serde() {
        let wire = serde_json::json!({"nested_paths":100, "equity_discount_rate":0.05,
            "asset_vol":0.3, "risk_free_rate":0.03, "horizon":1.0});
        assert!(serde_json::from_value::<OptimalToggle>(wire.clone()).is_err());
        assert!(
            serde_json::from_value::<ToggleExerciseModel>(
                serde_json::json!({"optimal_exercise":wire})
            )
            .is_err()
        );
    }

    #[test]
    fn uniform_to_seed_uses_full_entropy_of_the_mantissa() {
        // The old derivation `(u * u64::MAX as f64) as u64` collapsed the
        // ~52-bit mantissa of `u` into a value whose low ~11 bits were always
        // zero: a whole band of distinct uniforms mapped to the SAME seed,
        // weakening the antithetic toggle pairing. The fixed derivation must
        // give every adjacent double its own well-separated seed.

        // (a) The two smallest-distinguishable uniforms either side of 0.5
        //     must produce distinct seeds.
        let u0 = 0.5_f64;
        let u1 = f64::from_bits(u0.to_bits() + 1); // next representable double
        let u2 = f64::from_bits(u0.to_bits() + 2);
        let s0 = uniform_to_seed(u0);
        let s1 = uniform_to_seed(u1);
        let s2 = uniform_to_seed(u2);
        assert_ne!(s0, s1, "adjacent uniforms must not collide to one seed");
        assert_ne!(s1, s2, "adjacent uniforms must not collide to one seed");
        assert_ne!(s0, s2, "adjacent uniforms must not collide to one seed");

        // (b) A unit change in the low mantissa bit must avalanche across the
        //     whole 64-bit seed, not merely nudge a few high bits. Require a
        //     healthy Hamming distance (a poor mixer leaves most bits equal).
        let hamming = (s0 ^ s1).count_ones();
        assert!(
            hamming >= 16,
            "low-bit change must avalanche across the seed (Hamming distance \
             {hamming} too small — low-entropy derivation)"
        );

        // (c) A sweep of many uniforms differing only in their lowest
        //     mantissa bits must yield all-distinct seeds.
        let base = 0.123_456_789_f64;
        let mut seeds: Vec<u64> = (0..512)
            .map(|k| uniform_to_seed(f64::from_bits(base.to_bits() + k)))
            .collect();
        let count = seeds.len();
        seeds.sort_unstable();
        seeds.dedup();
        assert_eq!(
            seeds.len(),
            count,
            "512 distinct low-bit uniforms must map to 512 distinct seeds"
        );
    }

    #[test]
    fn nested_equity_mc_zero_vol_is_deterministic() {
        // With zero vol the asset value stays constant, so the equity
        // payoff sum is N * max(V * exp(r*T) - barrier, 0).
        let v: f64 = 150.0;
        let barrier: f64 = 100.0;
        let r: f64 = 0.05;
        let horizon: f64 = 1.0;

        let model = super::NestedEquityMcModel {
            sigma: 0.0,
            risk_free_rate: r,
            horizon,
        };
        let result = super::nested_equity_mc(200, v, barrier, model, 42).unwrap();

        let v_terminal = v * (r * horizon).exp();
        let expected = 200.0 * (v_terminal - barrier).max(0.0);

        assert!(
            (result - expected).abs() < 1e-6,
            "Zero-vol MC should match deterministic value: got {result}, expected {expected}"
        );
    }
}
