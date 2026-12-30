//! Generative processes for controlled estimation and specification checks.
//!
//! ARMA dynamics use positive-sign moving-average coefficients.
//! See [Bollerslev (1986)](https://doi.org/10.1016/0304-4076(86)90063-1)
//! for conditional variance, [Hamilton (1989)](https://doi.org/10.2307/1912559)
//! for latent regimes and [Pesaran, Shin and Smith (1999)](https://doi.org/10.1080/01621459.1999.10474156)
//! for pooling the long run.

use crate::{VarianceLaw, VarianceModel};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Time-series designs. Rows run forward in time, including burn-in.
/// Unless specified otherwise, all presample shocks and levels are zero.
/// Innovation columns are independent standard normals in the documented order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TimeDesign {
    /// Multiplicative seasonal ARMA on d-th differences. One innovation per date.
    /// Noninvertible MA factors are allowed. The two-sided population
    /// `spectrum` of `stationary` uses cycles per date on `frequency` from zero
    /// to 0.5 by 1/256. Truth includes expanded `ar` and `ma`, scaled `shock`,
    /// and the stationary response `impulse` to a unit shock starting at lag zero.
    Arima {
        /// Stationary ordinary feedback slopes starting at lag one.
        ar: Vec<f64>,
        /// Positive-sign ordinary shock slopes starting at lag one.
        ma: Vec<f64>,
        /// Number of ordinary integrations, zero through two.
        d: usize,
        /// Stationary seasonal feedback starting at lag period.
        #[serde(default)]
        seasonal_ar: Vec<f64>,
        /// Positive-sign seasonal shock slopes starting at lag period.
        #[serde(default)]
        seasonal_ma: Vec<f64>,
        /// Positive seasonal period, one only when both seasonal factors are empty.
        period: usize,
        /// Constant added each step before ordinary integration.
        intercept: f64,
        /// Positive shock standard deviation in stationary equation units.
        sigma: f64,
    },
    /// Random walk with drift plus a damped AR(2) and white measurement noise.
    /// Trend, cycle and measurement innovations occupy consecutive columns.
    TrendCycle {
        /// Deterministic increment of the trend per date.
        drift: f64,
        /// Nonnegative trend shock scale, zero for deterministic trend.
        trend_sigma: f64,
        /// Damping, period and innovation scale of the AR(2) component.
        cycle: TimeCycle,
        /// Measurement error standard deviation, zero for noise-free observation.
        noise_sigma: f64,
    },
    /// AR(2) with complex roots. One innovation per date. Same truth as Arima.
    Ar2Peak {
        /// Root angle, modulus and shock dispersion.
        cycle: TimeCycle,
    },
    /// Unit Gaussian driver followed by an independently noisy delayed response.
    LaggedPair {
        /// Nonnegative delay in observations, shorter than the simulated history.
        lag: usize,
        /// Response per unit of lagged driver.
        gain: f64,
        /// Standard deviation of additive response noise, zero for a noiseless delay.
        sigma: f64,
    },
    /// Linear Gaussian state equation followed by measurement.
    /// Truth `state` is flat in row order. The first row is the transition out of initial.
    /// Process innovations precede measurement innovations. The two loading
    /// matrices may be rectangular and permit singular or correlated shocks.
    StateSpace {
        /// Presample state vector of length k.
        initial: Vec<f64>,
        /// k by k state transition, in rows.
        transition: Vec<Vec<f64>>,
        /// k by q process innovation loadings.
        process: Vec<Vec<f64>>,
        /// One row per observed variable, with k coefficients on the updated state.
        measurement: Vec<Vec<f64>>,
        /// m by r measurement innovation loadings.
        noise: Vec<Vec<f64>>,
        /// One additive drift per state in transition row order.
        drift: Vec<f64>,
        /// One additive intercept per measurement row in output units.
        offset: Vec<f64>,
    },
    /// Matched hypothesis-test samples with common shocks.
    UnitRootPair {
        /// Select the null and alternative paths.
        pair: TimePair,
    },
    /// Linear ARDL or asymmetric distributed lags on cumulative signed changes.
    /// Independent driver and response innovations, in that order.
    /// Truth `long_run` lists the linear effect or the effects on positive
    /// then negative partial sums. `conditional_mean` conditions on current x.
    Ardl {
        /// Stationary feedback slopes starting at lag one.
        ar: Vec<f64>,
        /// Current and lagged driver slopes, or positive partial-sum slopes in NARDL.
        weights: Vec<f64>,
        /// Negative partial-sum slopes, starting at impact. Omit for linear ARDL.
        negative: Option<Vec<f64>>,
        /// Driver persistence in (−1,1]. One gives a random walk.
        rho: f64,
        /// Constant added before the autoregressive and driver contributions.
        intercept: f64,
        /// Positive response disturbance standard deviation per date.
        sigma: f64,
    },
    /// Pooled mean group error correction with independent unit random walks.
    /// Alternating driver and response innovations by group, also the output order.
    /// Truth `spread` lists current deviations in date then group order.
    ///
    /// # References
    ///
    /// Pesaran, Shin and Smith (1999), [Pooled Mean Group Estimation of
    /// Dynamic Heterogeneous Panels](https://doi.org/10.1080/01621459.1999.10474156),
    /// for common long-run coefficients and heterogeneous short-run dynamics.
    Pmg {
        /// Equilibrium response per unit of driver in every group.
        slope: f64,
        /// One adjustment speed per group in (−2,0), at least two groups.
        adjustment: Vec<f64>,
        /// Group slopes on current driver differences.
        impact: Vec<f64>,
        /// Positive response shock scales by group.
        sigma: Vec<f64>,
    },
    /// Any conditional variance recursion with one normal input per date.
    /// Non-Gaussian laws use a normal probability transform.
    ///
    /// # References
    ///
    /// Bollerslev (1986), [Generalized Autoregressive Conditional
    /// Heteroskedasticity](https://doi.org/10.1016/0304-4076(86)90063-1),
    /// for the symmetric GARCH recursion. The selected variance model
    /// determines any threshold, power or fractional terms.
    Garch {
        /// Constant conditional mean in the same units as the simulated return.
        mean: f64,
        /// Positive variance at the first simulated row.
        initial_variance: f64,
        /// Intercept as in the selected variance equation.
        omega: f64,
        /// ARCH, GARCH, threshold, exponential, power, integrated, component or fractional dynamics.
        model: VarianceModel,
        /// Unit-variance law. Generalized error with shape one gives Laplace.
        distribution: VarianceLaw,
    },
    /// Log-variance AR(1) initialized at its mean. The second innovation and
    /// the first return driver jointly determine next period's log variance.
    Sv {
        /// Unconditional log variance mean and initial log variance level.
        mean: f64,
        /// Autoregressive coefficient on centered log variance, strictly between −1 and 1.
        rho: f64,
        /// Positive standard deviation of the log-variance disturbance.
        sigma: f64,
        /// Correlation of today's normal return driver with tomorrow's log-variance shock.
        leverage: f64,
        /// Standardized return law applied after the leverage coupling.
        distribution: VarianceLaw,
    },
    /// Two-regime AR(1). A Markov design uses a transition normal before
    /// the response innovation. Other transitions use only the response shock.
    ///
    /// # References
    ///
    /// Hamilton (1989), [A New Approach to the Economic Analysis of
    /// Nonstationary Time Series and the Business Cycle](https://doi.org/10.2307/1912559),
    /// for latent Markov switching. Here the autoregression has one lag
    /// and the threshold and smooth variants use the lagged response instead.
    Switching {
        /// Conditional intercepts ordered lower regime first, upper second.
        intercept: [f64; 2],
        /// Regime feedback slopes in (−1,1).
        ar: [f64; 2],
        /// Positive regime innovation scales. Smooth transitions mix these linearly.
        sigma: [f64; 2],
        /// Determines the upper-regime weight before drawing the current response.
        transition: TimeTransition,
    },
    /// Mixed-frequency regression with unit-innovation high-frequency AR(1).
    /// Each row contains ratio chronological high-frequency innovations then
    /// one response innovation. The output order is x1 through xN followed by y.
    /// Truth includes `weights`, `aggregate` and stationary `aggregate_variance`
    /// before multiplying by the response slope or adding response noise.
    Midas {
        /// High-frequency observations per low-frequency row, at least two.
        ratio: usize,
        /// Autoregressive coefficient per high-frequency observation, strictly between −1 and 1.
        rho: f64,
        /// Weights starting at the current period's last high-frequency value.
        weights: TimeWeights,
        /// Response per unit of the weighted high-frequency aggregate.
        slope: f64,
        /// Low-frequency response error standard deviation, zero for an exact response.
        sigma: f64,
    },
}

/// Damped stochastic oscillation used by the trend-cycle and AR peak designs.
/// The period controls the root angle and the modulus controls decay per date.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimeCycle {
    /// Root period in observations, greater than two.
    pub period: f64,
    /// Companion root modulus in (0,1).
    pub modulus: f64,
    /// Positive standard deviation of each cycle innovation.
    pub sigma: f64,
}

/// Dated regime rules applied before generating each return.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TimeTransition {
    /// Two-state Markov chain with transitions from a known presample state.
    Markov {
        /// Whether the presample state is upper.
        upper: bool,
        /// Probability of staying in the same regime, by current state.
        stay: [f64; 2],
    },
    /// Self-exciting threshold on the previous observation.
    Threshold {
        /// Strict lower bound for upper membership.
        threshold: f64,
    },
    /// Logistic or exponential smooth transition in the previous observation.
    Smooth {
        /// Lagged response giving half weight for logistic or zero weight for exponential.
        center: f64,
        /// Positive slope in inverse response units, or inverse squared units for exponential.
        speed: f64,
        /// Use one minus a Gaussian kernel instead of the logistic link.
        exponential: bool,
    },
}

/// Temporal aggregation and mixed-frequency lag shapes.
/// The newest high-frequency reading in the row has lag zero. An explicit
/// window can reach back into previous rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TimeWeights {
    /// Sum all values in the current low-frequency period.
    Sum,
    /// Average all values in the current low-frequency period.
    Average,
    /// Explicit finite slopes starting at lag zero, without normalization.
    Fixed {
        /// Nonempty finite weights in newest-to-oldest order, including lag zero.
        values: Vec<f64>,
    },
    /// Normalize exponentiated lag-polynomial values to sum to one.
    ExpAlmon {
        /// Number of high-frequency lags including impact.
        length: usize,
        /// Coefficients on integer lag powers starting at one.
        coefficients: Vec<f64>,
    },
}

/// Paired test designs. Scalar pairs use one innovation and return h0,h1.
/// Dated changes use zero-based indices including burn-in.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TimePair {
    /// Random walk and stationary AR(1) with common deterministic terms.
    Root {
        /// Slope on the stationary component’s previous level, strictly between −1 and 1.
        rho: f64,
        /// Common additive level shift before the deterministic trend.
        constant: f64,
        /// Deterministic trend per date starting at date one.
        trend: f64,
        /// Reverse the order for a stationarity null.
        stationary_null: bool,
    },
    /// Stationary error with a deterministic shift under the alternative.
    Break {
        /// Common stationary error persistence, strictly between −1 and 1.
        rho: f64,
        /// Zero-based first shifted date, strictly after row zero and within the history.
        at: usize,
        /// Immediate additive shift in the alternative path at the break.
        level: f64,
        /// Slope change beginning after the first affected date.
        trend: f64,
    },
    /// Seasonal random walk against stationary seasonal feedback.
    Seasonal {
        /// Seasonal lag of at least two dates, shorter than the simulated history.
        period: usize,
        /// Alternative feedback at the seasonal lag, strictly between −1 and 1.
        rho: f64,
    },
    /// Stationary null against a deterministic sinusoidal component.
    Fourier {
        /// Length of a sinusoidal cycle in observations, greater than two.
        period: f64,
        /// Nonzero signed scale of the alternative’s deterministic sine wave.
        amplitude: f64,
    },
    /// Random walk against an explosive episode.
    Explosive {
        /// First explosive date after the initial observation.
        at: usize,
        /// Explosive autoregressive coefficient strictly above one from the break onward.
        rho: f64,
    },
    /// Two random walks against a driver and cointegrating response.
    /// Innovations are driver then independent error. Columns x,h0,h1 share x.
    Cointegrated {
        /// Nonzero long-run loading of the alternative response on x.
        slope: f64,
        /// Lag-one feedback of the equilibrium error, strictly between −1 and 1.
        rho: f64,
    },
    /// Independent processes against predictive dependence. Columns x,h0,h1.
    Granger {
        /// Nonzero loading on lagged x under the alternative.
        slope: f64,
        /// Common own-lag coefficient for driver and responses, strictly between −1 and 1.
        rho: f64,
    },
    /// Matched panel walks and stationary processes. Common innovation first,
    /// then one idiosyncratic input per group. Output alternates h0 and h1.
    Panel {
        /// Number of groups, at least two.
        groups: usize,
        /// Alternative autoregressive coefficient common to all groups, strictly between −1 and 1.
        rho: f64,
        /// Pairwise innovation correlation in [0,1).
        correlation: f64,
    },
    /// Matched normal and unit-variance Student t observations.
    NonGaussian {
        /// Finite degrees of freedom strictly above two for the unit-variance Student alternative.
        nu: f64,
    },
    /// Matched equal and unequal variance before and after a split.
    Heteroskedastic {
        /// Zero-based first date with the new scale, after row zero and within the history.
        at: usize,
        /// Positive post-split scale different from one.
        scale: f64,
    },
}
