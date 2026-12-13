//! Checked execution inputs, integrated costs and bucketed inventory.

use super::invalid_input;
use finstack_quant_core::math::{
    MAX_WORKSPACE_BYTES, summation::NeumaierAccumulator, time_grid::TimeGrid,
};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Execution assumptions with a caller-selected arrival price.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawTrade")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct TradeParams {
    /// Signed units to execute, positive for purchases.
    quantity: f64,
    /// Execution horizon in trading days.
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    horizon_days: f64,
    /// Daily return standard deviation as a decimal.
    #[schemars(range(min = 0.0))]
    daily_volatility: f64,
    /// Arrival price in currency per unit.
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    reference_price: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTrade {
    quantity: f64,
    horizon_days: f64,
    daily_volatility: f64,
    reference_price: f64,
}

impl TryFrom<RawTrade> for TradeParams {
    type Error = Error;
    fn try_from(raw: RawTrade) -> Result<Self> {
        Self::new(
            raw.quantity,
            raw.horizon_days,
            raw.daily_volatility,
            raw.reference_price,
        )
    }
}

impl TradeParams {
    /// Validate a proposed execution independently of quote statistics.
    ///
    /// # Arguments
    ///
    /// * `quantity` - Finite signed shares or contracts, positive for buys.
    /// * `horizon_days` - Positive finite horizon in trading days.
    /// * `daily_volatility` - Finite nonnegative daily decimal return volatility.
    /// * `reference_price` - Positive finite arrival price in currency per traded unit.
    pub fn new(
        quantity: f64,
        horizon_days: f64,
        daily_volatility: f64,
        reference_price: f64,
    ) -> Result<Self> {
        if !quantity.is_finite() {
            return Err(invalid_input("quantity must be finite"));
        }
        if !horizon_days.is_finite() || horizon_days <= 0.0 {
            return Err(invalid_input("horizon_days must be finite and positive"));
        }
        if !daily_volatility.is_finite() || daily_volatility < 0.0 {
            return Err(invalid_input(
                "daily_volatility must be finite and non-negative",
            ));
        }
        if !reference_price.is_finite() || reference_price <= 0.0 {
            return Err(invalid_input("reference_price must be finite and positive"));
        }
        Ok(Self {
            quantity,
            horizon_days,
            daily_volatility,
            reference_price,
        })
    }
    /// Signed shares or contracts.
    pub fn quantity(&self) -> f64 {
        self.quantity
    }
    /// Trading days available.
    pub fn horizon_days(&self) -> f64 {
        self.horizon_days
    }
    /// Decimal daily return standard deviation.
    pub fn daily_volatility(&self) -> f64 {
        self.daily_volatility
    }
    /// Arrival price in currency per unit.
    pub fn reference_price(&self) -> f64 {
        self.reference_price
    }
}

// Delay exponent restoration until the requested result. Each calculation
// has a bounded number of nonnegative factors and a positive denominator.
#[derive(Clone, Copy)]
pub(super) struct Scaled {
    pub(super) m: f64,
    pub(super) e: i32,
}

impl Scaled {
    pub(super) fn product(factors: &[f64], divisor: f64) -> Self {
        let (d, ed) = libm::frexp(divisor);
        let mut m = 1.0_f64;
        let mut error = 0.0_f64;
        let mut e = -ed;
        for &factor in factors {
            let (f, ef) = libm::frexp(factor);
            let next = m * f;
            error = error.mul_add(f, m.mul_add(f, -next));
            m = next;
            e += ef;
        }
        // Retain the product residual through division. A rounded reciprocal
        // can move a finite result across the overflow threshold.
        let quotient = m / d;
        let residual = (-quotient).mul_add(d, m) + error;
        Self {
            m: quotient + residual / d,
            e,
        }
    }

    fn plus(self, rhs: Self) -> Self {
        if self.m == 0.0 {
            return rhs;
        }
        if rhs.m == 0.0 {
            return self;
        }
        let e = self.e.max(rhs.e);
        Self {
            m: libm::ldexp(self.m, self.e - e) + libm::ldexp(rhs.m, rhs.e - e),
            e,
        }
    }

    fn checked(self) -> Result<f64> {
        let value = libm::ldexp(self.m, self.e);
        if !value.is_finite() || (value == 0.0 && self.m != 0.0) {
            return Err(Error::Internal(
                "execution result outside the representable range".into(),
            ));
        }
        Ok(value)
    }

    fn permanent(gamma: f64, q: f64) -> Self {
        Self::product(&[gamma, q, q], 2.0)
    }

    fn temporary(eta: f64, delta: f64, q: f64, t: f64) -> Self {
        if delta >= 1.0 {
            return Self::product(&[eta, q, q], t);
        }
        if q == 0.0 || eta == 0.0 {
            return Self { m: 0.0, e: 0 };
        }
        let rate = Self::product(&[q], t);
        let exp = delta * f64::from(rate.e);
        let mut amount = Self::product(&[eta, q, rate.m.powf(delta), exp.fract().exp2()], 1.0);
        amount.e += exp.trunc() as i32;
        amount
    }
}

/// Integrated cost and timing risk of a uniform execution.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("required"=["permanent_impact","temporary_impact","total_cost","cost_bp","execution_risk"]))]
pub struct ImpactEstimate {
    /// Integrated permanent impact in currency.
    permanent_impact: f64,
    /// Integrated temporary impact in currency.
    temporary_impact: f64,
    /// Total expected impact in currency.
    total_cost: f64,
    /// Basis points of traded notional, null for a zero trade.
    cost_bp: Option<f64>,
    /// Standard deviation of timing cost in currency.
    execution_risk: f64,
}

impl ImpactEstimate {
    /// Integrated permanent impact in currency.
    pub fn permanent_impact(&self) -> f64 {
        self.permanent_impact
    }
    /// Integrated temporary impact in currency.
    pub fn temporary_impact(&self) -> f64 {
        self.temporary_impact
    }
    /// Total expected impact in currency.
    pub fn total_cost(&self) -> f64 {
        self.total_cost
    }
    /// Basis points of traded notional, absent for a zero trade.
    pub fn cost_bp(&self) -> Option<f64> {
        self.cost_bp
    }
    /// Standard deviation of timing cost in currency.
    pub fn execution_risk(&self) -> f64 {
        self.execution_risk
    }

    pub(super) fn uniform(params: &TradeParams, gamma: f64, eta: f64, delta: f64) -> Result<Self> {
        let q = params.quantity.abs();
        let t = params.horizon_days;
        let permanent = Scaled::permanent(gamma, q);
        let temporary = Scaled::temporary(eta, delta, q, t);
        let total = permanent.plus(temporary);
        let cost_bp = if q == 0.0 {
            None
        } else {
            let notional = Scaled::product(&[q, params.reference_price], 10_000.0);
            Some(
                Scaled {
                    m: total.m / notional.m,
                    e: total.e - notional.e,
                }
                .checked()?,
            )
        };
        Ok(Self {
            permanent_impact: permanent.checked()?,
            temporary_impact: temporary.checked()?,
            total_cost: total.checked()?,
            cost_bp,
            execution_risk: Scaled::product(
                &[params.daily_volatility, params.reference_price, q, t.sqrt()],
                3.0_f64.sqrt(),
            )
            .checked()?,
        })
    }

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
                TableColumn::new(
                    "cost_bp",
                    TableColumnData::NullableFloat64(vec![self.cost_bp]),
                ),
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
                    TableColumnData::NullableFloat64(vec![
                        Some(self.permanent_impact),
                        Some(self.temporary_impact),
                        Some(self.total_cost),
                        self.cost_bp,
                        Some(self.execution_risk),
                    ]),
                ),
            ],
            Default::default(),
        )
    }
}

/// Piecewise-linear execution path and the scores of its actual buckets.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExecutionTrajectory {
    /// Signed trade quantity in each bucket.
    quantities: Vec<f64>,
    /// Signed inventory at each knot, ending at zero.
    remaining: Vec<f64>,
    /// Expected execution cost in currency.
    expected_cost: f64,
    /// Variance of execution cost in currency squared.
    cost_variance: f64,
    /// Trading-day boundaries, including origin and horizon.
    time_points: Vec<f64>,
}

impl ExecutionTrajectory {
    /// Signed trade quantity in each bucket.
    pub fn quantities(&self) -> &[f64] {
        &self.quantities
    }
    /// Signed inventory at each boundary.
    pub fn remaining(&self) -> &[f64] {
        &self.remaining
    }
    /// Expected execution cost in currency.
    pub fn expected_cost(&self) -> f64 {
        self.expected_cost
    }
    /// Execution cost variance in currency squared.
    pub fn cost_variance(&self) -> f64 {
        self.cost_variance
    }
    /// Trading-day boundaries including origin and horizon.
    pub fn time_points(&self) -> &[f64] {
        &self.time_points
    }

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

    pub(super) fn sample(
        params: &TradeParams,
        num_buckets: usize,
        gamma: f64,
        eta: f64,
        risk_aversion: f64,
    ) -> Result<Self> {
        // Core grid times and widths coexist with all three output arrays.
        let knots = num_buckets
            .checked_add(1)
            .ok_or_else(|| invalid_input("bucket count overflow"))?;
        if num_buckets == 0
            || knots
                .checked_mul(5)
                .and_then(|n| n.checked_sub(2))
                .and_then(|n| n.checked_mul(size_of::<f64>()))
                .is_none_or(|n| n > MAX_WORKSPACE_BYTES)
        {
            return Err(invalid_input(format!(
                "num_buckets must be positive and fit the {MAX_WORKSPACE_BYTES} byte trajectory workspace"
            )));
        }
        let t = params.horizon_days;
        if t.to_bits() < num_buckets as u64 {
            return Err(Error::Internal(
                "cannot resolve distinct trajectory knots".into(),
            ));
        }
        let grid = TimeGrid::uniform(t, num_buckets)?;
        let reserve = |n| -> Result<Vec<f64>> {
            let mut v = Vec::new();
            v.try_reserve_exact(n).map_err(|e| {
                Error::Internal(format!("cannot reserve execution trajectory: {e}"))
            })?;
            Ok(v)
        };
        let mut time_points = reserve(knots)?;
        time_points.extend_from_slice(grid.times());
        let mut remaining = reserve(knots)?;
        let mut quantities = reserve(num_buckets)?;
        let q = params.quantity.abs();
        // κT can exceed binary64. Beyond that range every positive interior
        // time in this bounded grid already has zero rounded inventory.
        let urgency = if risk_aversion == 0.0 || params.daily_volatility == 0.0 {
            0.0
        } else {
            let x = Scaled::product(
                &[
                    params.daily_volatility,
                    params.reference_price,
                    t,
                    risk_aversion.sqrt(),
                ],
                eta.sqrt(),
            );
            libm::ldexp(x.m, x.e)
        };
        remaining.push(params.quantity);
        let mut temp = NeumaierAccumulator::new();
        let mut variance = NeumaierAccumulator::new();
        for (i, &width) in grid.dts().iter().enumerate() {
            let a = remaining[i];
            let b = if i + 1 == num_buckets || q == 0.0 {
                0.0
            } else {
                let time = time_points[i + 1];
                inventory(q, time, t, urgency).copysign(params.quantity)
            };
            if !b.is_finite() || b.abs() > a.abs() {
                return Err(Error::Internal("unresolved execution inventory".into()));
            }
            let trade = a - b;
            quantities.push(trade);
            remaining.push(b);
            if q > 0.0 {
                // Normalize by |Q| and T before squaring. Each sum has at
                // least one resolvable contribution on this uniform grid.
                let (a, b, h) = (a / q, b / q, width / t);
                temp.add((trade / q).powi(2) / h)?;
                variance.add(h * (a * a + a * b + b * b))?;
            }
        }
        let permanent = Scaled::permanent(gamma, q);
        let temporary = Scaled::product(&[eta, q, q, temp.get_total()?], t);
        let sigma = params.daily_volatility;
        let price = params.reference_price;
        let cost_variance = Scaled::product(
            &[sigma, sigma, price, price, q, q, t, variance.get_total()?],
            3.0,
        )
        .checked()?;
        Ok(Self {
            quantities,
            remaining,
            time_points,
            expected_cost: permanent.plus(temporary).checked()?,
            cost_variance,
        })
    }
}

// Compute Q sinh(κ(T−t))/sinh(κT) without forming an underflowing
// inventory fraction or overflowing either hyperbolic sine.
fn inventory(q: f64, time: f64, t: f64, urgency: f64) -> f64 {
    let fraction = (t - time) / t;
    if urgency <= 1.0 {
        let sinhc = |x: f64| if x == 0.0 { 1.0 } else { x.sinh() / x };
        return q * (fraction * (sinhc(urgency * fraction) / sinhc(urgency)));
    }
    let decay = urgency * (time / t);
    if decay > 1500.0 {
        return 0.0;
    }
    let correction = (-2.0 * urgency * fraction).exp_m1() / (-2.0 * urgency).exp_m1();
    let half = (-0.5 * decay).exp();
    q * half * half * correction
}
