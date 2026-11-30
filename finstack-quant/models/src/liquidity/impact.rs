//! Shared market impact types.
//!
//! Defines the data structures for trade parameters, impact estimates, and
//! execution trajectories consumed by [`super::AlmgrenChrissModel`] and
//! [`super::KyleLambdaModel`].

use serde::{Deserialize, Serialize};

use super::types::LiquidityProfile;

/// Input parameters for a market impact calculation.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TradeParams {
    /// Total quantity to execute (positive = buy, negative = sell).
    pub quantity: f64,

    /// Execution horizon in trading days.
    pub horizon_days: f64,

    /// Daily return volatility of the instrument.
    pub daily_volatility: f64,

    /// Liquidity profile for the instrument.
    pub profile: LiquidityProfile,

    /// Risk aversion parameter for trajectory optimization; `None` falls
    /// back to the model's internal default (currently `1e-6` in the
    /// Almgren-Chriss trajectory solver).
    pub risk_aversion: Option<f64>,

    /// Finite, strictly positive reference price used to convert the return-space volatility
    /// `daily_volatility` into a currency-space risk term (execution risk,
    /// variance, etc.).
    ///
    /// `None` means fall back to `profile.mid`, which matches the
    /// historical default. Set explicitly when the arrival price or
    /// decision-time price differs materially from the profile mid (e.g.
    /// when the profile was calibrated from a snapshot stale relative to
    /// the order).
    #[serde(default)]
    pub reference_price: Option<f64>,
}

impl TradeParams {
    /// Validate the inputs consumed by execution-cost and trajectory models.
    pub(crate) fn validate(&self) -> finstack_quant_core::Result<()> {
        if !self.quantity.is_finite() {
            return Err(super::invalid_input("quantity must be finite"));
        }
        if !self.horizon_days.is_finite() || self.horizon_days <= 0.0 {
            return Err(super::invalid_input(
                "horizon_days must be finite and positive",
            ));
        }
        if !self.daily_volatility.is_finite() || self.daily_volatility <= 0.0 {
            return Err(super::invalid_input(
                "daily_volatility must be finite and positive",
            ));
        }
        let reference_price = self.effective_reference_price();
        if !reference_price.is_finite() || reference_price <= 0.0 {
            return Err(super::invalid_input(
                "reference_price must be finite and positive",
            ));
        }
        Ok(())
    }

    /// Return the reference price used to convert return-space volatility
    /// into currency units, falling back to `profile.mid` when unset.
    pub fn effective_reference_price(&self) -> f64 {
        self.reference_price.unwrap_or(self.profile.mid)
    }
}

/// Estimated market-impact execution *costs* from a trade.
///
/// All monetary fields are costs in currency units (impact integrated over
/// the executed quantity, e.g. `½·γ·Q²` for a linear permanent impact), not
/// per-share price displacements. The field names keep their historical
/// `*_impact` spelling for wire stability.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ImpactEstimate {
    /// Permanent-impact component of the expected execution cost, in
    /// currency units (information leakage, irreversible). Despite the
    /// name, this is a cost, not a price displacement.
    pub permanent_impact: f64,

    /// Temporary-impact component of the expected execution cost, in
    /// currency units (order-flow pressure, mean-reverts). Despite the
    /// name, this is a cost, not a price displacement.
    pub temporary_impact: f64,

    /// Total expected execution cost (permanent + temporary), in currency
    /// units.
    pub total_cost: f64,

    /// Cost as basis points of notional value.
    pub cost_bp: f64,

    /// Execution risk (standard deviation of cost).
    pub execution_risk: f64,
}

impl ImpactEstimate {
    /// Export the five impact cost metrics as a single-row [`finstack_quant_core::table::TableEnvelope`].
    ///
    /// Columns are `permanent_impact`, `temporary_impact`, `total_cost`,
    /// `cost_bp`, and `execution_risk`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "permanent_impact",
                    TableColumnData::Float64(vec![self.permanent_impact]),
                ),
                TableColumn::new(
                    "temporary_impact",
                    TableColumnData::Float64(vec![self.temporary_impact]),
                ),
                TableColumn::new(
                    "total_cost",
                    TableColumnData::Float64(vec![self.total_cost]),
                ),
                TableColumn::new("cost_bp", TableColumnData::Float64(vec![self.cost_bp])),
                TableColumn::new(
                    "execution_risk",
                    TableColumnData::Float64(vec![self.execution_risk]),
                ),
            ],
            Default::default(),
        )
    }

    /// Export the five impact cost metrics as a two-column `(metric, impact)` series table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_series_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "metric",
                    TableColumnData::String(vec![
                        "permanent_impact".into(),
                        "temporary_impact".into(),
                        "total_cost".into(),
                        "cost_bp".into(),
                        "execution_risk".into(),
                    ]),
                ),
                TableColumn::new(
                    "impact",
                    TableColumnData::Float64(vec![
                        self.permanent_impact,
                        self.temporary_impact,
                        self.total_cost,
                        self.cost_bp,
                        self.execution_risk,
                    ]),
                ),
            ],
            Default::default(),
        )
    }

    pub(crate) fn from_components(
        params: &TradeParams,
        permanent_impact: f64,
        temporary_impact: f64,
    ) -> Self {
        let total_cost = permanent_impact + temporary_impact;
        let q_abs = params.quantity.abs();
        let reference_price = params.effective_reference_price();
        let notional = q_abs * reference_price;
        let cost_bp = if notional > 0.0 {
            total_cost / notional * 10_000.0
        } else {
            0.0
        };
        let execution_risk =
            params.daily_volatility * (params.horizon_days / 3.0).sqrt() * q_abs * reference_price;
        Self {
            permanent_impact,
            temporary_impact,
            total_cost,
            cost_bp,
            execution_risk,
        }
    }
}

/// Optimal execution schedule for a trade.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExecutionTrajectory {
    /// Quantity to trade in each time bucket.
    pub quantities: Vec<f64>,

    /// Remaining position after each bucket.
    pub remaining: Vec<f64>,

    /// Expected cost of the optimal trajectory.
    pub expected_cost: f64,

    /// Variance of the cost under the optimal trajectory.
    pub cost_variance: f64,

    /// Time points (in trading days) for each bucket boundary.
    pub time_points: Vec<f64>,
}

impl ExecutionTrajectory {
    /// Export the trajectory schedule as a columnar [`finstack_quant_core::table::TableEnvelope`].
    ///
    /// Columns are `t` (trading-day grid boundaries), `holdings` (remaining
    /// position at each boundary), and `trade` (quantity traded over each
    /// interval, starting with `0.0` at `t = 0`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if trajectory vector lengths disagree.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let mut trade = Vec::with_capacity(self.remaining.len());
        if !self.remaining.is_empty() {
            trade.push(0.0);
        }
        trade.extend(self.quantities.iter().copied());
        TableEnvelope::new(
            vec![
                TableColumn::new("t", TableColumnData::Float64(self.time_points.clone())),
                TableColumn::new("holdings", TableColumnData::Float64(self.remaining.clone())),
                TableColumn::new("trade", TableColumnData::Float64(trade)),
            ],
            Default::default(),
        )
    }

    pub(crate) fn uniform_steps(
        quantity: f64,
        horizon_days: f64,
        num_buckets: usize,
    ) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let dt = horizon_days / num_buckets as f64;
        let per_bucket = quantity / num_buckets as f64;
        let mut quantities = Vec::with_capacity(num_buckets);
        let mut remaining = Vec::with_capacity(num_buckets + 1);
        let mut time_points = Vec::with_capacity(num_buckets + 1);
        remaining.push(quantity);
        time_points.push(0.0);
        for j in 1..=num_buckets {
            quantities.push(per_bucket);
            let rem = if j == num_buckets {
                0.0
            } else {
                quantity - per_bucket * j as f64
            };
            remaining.push(rem);
            time_points.push(j as f64 * dt);
        }
        (quantities, remaining, time_points)
    }

    pub(crate) fn piecewise_linear_variance(remaining: &[f64], dt: f64, sigma: f64) -> f64 {
        let sigma_sq = sigma * sigma;
        remaining
            .windows(2)
            .map(|w| {
                let (a, b) = (w[0], w[1]);
                sigma_sq * (a * a + a * b + b * b) / 3.0 * dt
            })
            .sum()
    }
}
