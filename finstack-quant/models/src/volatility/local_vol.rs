//! Dupire local volatility extraction from an implied volatility surface.
//!
//! The Dupire formula (1994) extracts a local (instantaneous) volatility surface
//! from the implied volatility surface of European options. The local
//! volatility model is `dS = (r − q) S dt + σ_loc(t, S) S dW`.
//! [`LocalVolSurface::calibrate`] fits the quoted European premiums from inception.
//! Pointwise finite differences estimate instantaneous volatility at observed tenors.
//!
//! # Mathematical Foundation
//!
//! With total implied variance `w(k, T) = σ²(k, T)·T` and log-moneyness
//! `k = ln(K / F_T)` (Gatheral 2006, eq. 1.10):
//!
//! ```text
//! σ²_loc(K, T) = (∂w/∂T) / g
//! g = 1 − (k/w)·∂w/∂k + ¼·(−¼ − 1/w + k²/w²)·(∂w/∂k)² + ½·∂²w/∂k²
//! ```
//!
//! The time derivative holds `k` fixed, so rates and dividends enter only
//! through the forwards `F_T`: one forward per expiry carries the whole carry
//! term structure, and no discount curve is needed. `σ_loc(K, T)` is the
//! volatility of the underlying when it trades at level `K` at time `T`.
//!
//! # Implementation Notes
//!
//! - The formula and its finite differences are the ones the arbitrage check
//!   [`check_surface`](crate::volatility::arbitrage::check_surface)
//!   evaluates: central differences inside the grid, one-sided at its edges.
//! - The local volatility is stored on the grid of the implied surface and
//!   interpolated bilinearly, with flat extrapolation outside it.
//! - An implied surface with butterfly (`g ≤ 0`) or calendar (`∂w/∂T < 0`)
//!   arbitrage has no local volatility; extraction returns an error naming the
//!   first offending node. Smooth the quotes first
//!   ([`LocalVolSurface::from_implied_vol_smoothed`]) or repair the surface.
//!
//! # Reference
//!
//! - Dupire, B. (1994). "Pricing with a Smile." *Risk*, 7(1), 18-20. `docs/REFERENCES.md#dupire-1994`
//! - Gatheral, J. (2006). *The Volatility Surface: A Practitioner's Guide*.
//!   John Wiley & Sons. Chapters 1-2. `docs/REFERENCES.md#gatheral-volatility-surface`

pub use crate::volatility::dupire::ImpliedWingPolicy;
use crate::volatility::dupire::dupire_node;
use finstack_quant_core::InputError;
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::{Error, Result};

fn validate_implied_surface(surface: &VolSurface, forwards: &[f64]) -> Result<()> {
    surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
    surface.require_quote_type(VolQuoteType::BlackLognormal)?;
    let expiries = surface.expiries();
    let strikes = surface.secondary_values();
    if forwards.len() != expiries.len() {
        return Err(Error::Validation(format!(
            "local volatility needs one forward per expiry: got {} forwards for {} expiries",
            forwards.len(),
            expiries.len()
        )));
    }
    if forwards.iter().any(|f| !f.is_finite() || *f <= 0.0) {
        return Err(Error::Validation(
            "local volatility forwards must be finite and positive".to_string(),
        ));
    }
    if strikes.iter().any(|k| !k.is_finite() || *k <= 0.0) {
        return Err(Error::Validation(
            "local volatility needs finite positive strikes (log-moneyness is ln(K/F))".to_string(),
        ));
    }
    Ok(())
}

fn validate_diagnostic_grid(surface: &VolSurface, forwards: &[f64]) -> Result<()> {
    validate_implied_surface(surface, forwards)?;
    if surface.expiries().len() < 2 || surface.secondary_values().len() < 3 {
        return Err(InputError::TooFewPoints.into());
    }
    Ok(())
}

/// Origin and time interpretation of a local volatility grid.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LocalVolGridKind {
    /// Caller-specified instantaneous local volatility nodes, bilinear in time and cash strike.
    Explicit,
    /// Pointwise Dupire derivative estimates on observed tenors, for diagnostics.
    Pointwise,
    /// Premium-calibrated local volatilities, constant in time between market tenors.
    Calibrated,
}

/// Local volatility surface `σ_loc(T, K)` on a rectangular expiry-by-strike
/// grid. Explicit and pointwise grids interpolate bilinearly. Premium-calibrated
/// rows are constant across each preceding tenor interval and linear in strike.
/// Outside the grid the nearest boundary value applies.
///
/// # Invariants
///
/// - Expiries and strikes are finite and strictly increasing; expiries are
///   non-negative and strikes positive.
/// - There is one finite, non-negative local volatility per grid node, stored
///   row-major with the expiry as the slow axis.
///
/// Deserialization enforces the same invariants.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::market_data::surfaces::{
///     VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
/// };
/// use finstack_quant_models::volatility::local_vol::LocalVolSurface;
///
/// // Implied vol skewed in strike and flat in expiry.
/// let expiries = [0.25, 0.5, 1.0, 2.0];
/// let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
/// let smile = [0.24, 0.22, 0.20, 0.19, 0.185];
/// let mut builder = VolSurface::builder("SKEW")
///     .expiries(&expiries)
///     .secondary_values(&strikes)
///     .secondary_axis(VolSurfaceAxis::Strike)
///     .quote_type(VolQuoteType::BlackLognormal)
///     .interpolation_mode(VolInterpolationMode::Vol);
/// for _ in &expiries {
///     builder = builder.row(&smile);
/// }
/// let surface = builder.build()?;
///
/// // One forward per expiry: F(T) = S·exp((r − q)·T) with S = 100, r − q = 2%.
/// let forwards: Vec<f64> = expiries.iter().map(|t| 100.0 * (0.02 * t).exp()).collect();
/// let local_vol = LocalVolSurface::from_implied_vol(&surface, &forwards, finstack_quant_models::volatility::local_vol::ImpliedWingPolicy::Flat)?;
///
/// assert_eq!(local_vol.grid_shape(), (4, 5));
/// // A negative skew is steeper in local than in implied volatility.
/// assert!(local_vol.value(1.0, 90.0) > local_vol.value(1.0, 110.0));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawLocalVolSurface")]
pub struct LocalVolSurface {
    /// Grid construction and interpolation convention.
    kind: LocalVolGridKind,
    /// Calibration carry basis indexed by time: inception spot followed by one outright forward per tenor.
    #[serde(skip_serializing_if = "Option::is_none")]
    calibration_forwards: Option<Vec<f64>>,
    /// Expiry axis in years, strictly increasing.
    expiries: Vec<f64>,
    /// Strike axis in price units of the underlying, strictly increasing.
    strikes: Vec<f64>,
    /// Local volatilities as annualized decimals, row-major:
    /// `local_vols[expiry_index * strikes.len() + strike_index]`.
    local_vols: Vec<f64>,
}

/// Unvalidated wire form of [`LocalVolSurface`].
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawLocalVolSurface {
    /// Source and time interpolation policy.
    kind: LocalVolGridKind,
    /// Calibration carry basis indexed by time: inception spot followed by one outright forward per tenor.
    #[serde(skip_serializing_if = "Option::is_none")]
    calibration_forwards: Option<Vec<f64>>,
    /// Expiry axis in years, strictly increasing and non-negative.
    expiries: Vec<f64>,
    /// Strike axis in price units of the underlying, strictly increasing and
    /// positive.
    strikes: Vec<f64>,
    /// Local volatilities as annualized decimals, finite and non-negative,
    /// row-major: `local_vols[expiry_index * strikes.len() + strike_index]`.
    local_vols: Vec<f64>,
}

impl TryFrom<RawLocalVolSurface> for LocalVolSurface {
    type Error = Error;

    fn try_from(raw: RawLocalVolSurface) -> Result<Self> {
        let mut grid = Self::new(raw.expiries, raw.strikes, raw.local_vols)?;
        if raw.kind == LocalVolGridKind::Calibrated && grid.expiries[0] <= 0.0 {
            return Err(Error::Validation(
                "first local volatility calibration tenor must be positive".into(),
            ));
        }
        if (raw.kind == LocalVolGridKind::Calibrated) != raw.calibration_forwards.is_some()
            || raw.calibration_forwards.as_ref().is_some_and(|basis| {
                basis.len() != grid.expiries.len() + 1
                    || basis.iter().any(|f| !f.is_finite() || *f <= 0.0)
            })
        {
            return Err(Error::Validation("calibrated local volatility requires its positive inception spot and one positive forward per tenor".into()));
        }
        grid.calibration_forwards = raw.calibration_forwards;
        grid.kind = raw.kind;
        Ok(grid)
    }
}

impl LocalVolSurface {
    /// Calibrate a time-bucketed local volatility by repricing the original discounted Black calls from inception.
    ///
    /// Within each tenor bucket local volatility interpolates linearly in cash strike with flat wings.
    /// Forwards interpolate log-linearly from spot and between supplied forwards. Strike-flat smiles
    /// bootstrap exactly in integrated variance. For skewed smiles a forward PDE fits each row
    /// successively and independently replays every quoted premium on a finer mesh.
    /// A failed fit retries on up to two finer mesh pairs before rejecting the surface.
    ///
    /// # Arguments
    ///
    /// * `surface` - Unshifted Black implied volatility on positive cash strikes, on one or more positive tenors. A single quoted strike defines a strike-flat smile.
    /// * `spot` - Finite positive underlying price at time zero in the units of the strike grid.
    /// * `forwards` - Positive outright forward per expiry, in the same units as spot.
    /// * `discount_factors` - One finite positive domestic discount factor from inception to each quoted expiry.
    /// * `premium_tolerance` - Maximum absolute discounted pricing error per underlying unit, finite and positive.
    ///
    /// # Errors
    ///
    /// Returns a validation or numerical error for invalid quotes, negative forward variance,
    /// unresolved calibration or any original premium missed on the refined mesh.
    pub fn calibrate(
        surface: &VolSurface,
        spot: f64,
        forwards: &[f64],
        discount_factors: &[f64],
        premium_tolerance: f64,
    ) -> Result<Self> {
        validate_implied_surface(surface, forwards)?;
        let calibrated = super::local_vol_calibration::calibrate_vols(
            surface,
            spot,
            forwards,
            discount_factors,
            premium_tolerance,
        )?;
        let mut result = Self::new(
            surface.expiries().to_vec(),
            surface.secondary_values().to_vec(),
            calibrated,
        )?;
        result.kind = LocalVolGridKind::Calibrated;
        result.calibration_forwards = Some(
            std::iter::once(spot)
                .chain(forwards.iter().copied())
                .collect(),
        );
        Ok(result)
    }

    /// Build a local volatility surface from an explicit grid.
    ///
    /// # Arguments
    ///
    /// * `expiries` - Expiry axis in years: at least one finite, non-negative,
    ///   strictly increasing value.
    /// * `strikes` - Strike axis in price units of the underlying: at least
    ///   one finite, positive, strictly increasing value.
    /// * `local_vols` - Local volatilities as annualized decimals, finite and
    ///   non-negative, one per node in row-major order with the expiry as the
    ///   slow axis (`expiries.len() * strikes.len()` values).
    ///
    /// # Errors
    ///
    /// Returns a validation error when an axis is empty, non-finite or not
    /// strictly increasing, an expiry is negative, a strike is not positive,
    /// the value count does not match the grid, or a volatility is negative
    /// or non-finite.
    pub fn new(expiries: Vec<f64>, strikes: Vec<f64>, local_vols: Vec<f64>) -> Result<Self> {
        let check_axis = |name: &str, axis: &[f64], lower_ok: fn(f64) -> bool| {
            if axis.is_empty()
                || axis.iter().any(|x| !x.is_finite() || !lower_ok(*x))
                || axis.windows(2).any(|pair| pair[1] <= pair[0])
            {
                return Err(Error::Validation(format!(
                    "LocalVolSurface {name} must be non-empty, finite, in range and strictly \
                     increasing"
                )));
            }
            Ok(())
        };
        check_axis("expiries", &expiries, |t| t >= 0.0)?;
        check_axis("strikes", &strikes, |k| k > 0.0)?;
        if expiries.len().checked_mul(strikes.len()) != Some(local_vols.len()) {
            return Err(Error::Validation(format!(
                "LocalVolSurface needs {} x {} local volatilities, got {}",
                expiries.len(),
                strikes.len(),
                local_vols.len()
            )));
        }
        if local_vols.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return Err(Error::Validation(
                "LocalVolSurface local volatilities must be finite and non-negative".to_string(),
            ));
        }
        Ok(Self {
            kind: LocalVolGridKind::Explicit,
            calibration_forwards: None,
            expiries,
            strikes,
            local_vols,
        })
    }

    /// Export the local volatility grid in long `(expiry, strike, local_vol)` form.
    ///
    /// Rows follow row-major expiry-then-strike order matching [`Self::local_vols`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if the stored local-vol vector length disagrees
    /// with `expiries.len() * strikes.len()`.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let expected = self.expiries.len() * self.strikes.len();
        if self.local_vols.len() != expected {
            return Err(Error::Validation(format!(
                "local vol grid has {} values but {} expiries x {} strikes",
                self.local_vols.len(),
                self.expiries.len(),
                self.strikes.len()
            )));
        }
        let mut exp_col = Vec::with_capacity(expected);
        let mut strike_col = Vec::with_capacity(expected);
        for &expiry in &self.expiries {
            for &strike in &self.strikes {
                exp_col.push(expiry);
                strike_col.push(strike);
            }
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("expiry", TableColumnData::Float64(exp_col)),
                TableColumn::new("strike", TableColumnData::Float64(strike_col)),
                TableColumn::new(
                    "local_vol",
                    TableColumnData::Float64(self.local_vols.clone()),
                ),
            ],
            Default::default(),
        )
    }

    /// Extract local volatility from an implied volatility surface using the
    /// Dupire formula in total-variance form.
    ///
    /// At every node of the implied grid the local variance is
    /// `(∂w/∂T) / g` (see the [module documentation](self)), with `∂w/∂T`
    /// taken at fixed log-moneyness `k = ln(K / F_T)`. The wing policy applies if a
    /// remapped strike falls outside the neighbouring expiry's observed support.
    ///
    /// # Arguments
    ///
    /// * `surface` - Unshifted Black (lognormal) implied volatilities as
    ///   annualized decimals, on expiries in years and cash strikes in price
    ///   units of the underlying; at least two expiries and three positive
    ///   strikes.
    /// * `forwards` - Forward price of the underlying for each surface
    ///   expiry, in the units of the strikes and in the order of
    ///   `surface.expiries()`; finite and positive. For a flat carry,
    ///   `F_T = S·exp((r − q)·T)`.
    /// * `wing_policy` - `Strict` requires matched strikes on observed support.
    ///   `Flat` extends the nearest boundary implied volatility beyond each wing.
    ///
    /// # Returns
    ///
    /// The local volatility on the grid of `surface`.
    ///
    /// # Errors
    ///
    /// Returns an input error for fewer than two expiries or three strikes,
    /// and a validation error when the surface does not use a strike axis or
    /// holds normal or displaced quotes, `forwards` has the wrong length or a
    /// non-finite or non-positive entry, a strike is not positive, or the
    /// surface is not arbitrage-free at a node: non-positive implied
    /// variance, non-positive Dupire density `g` (butterfly arbitrage), or
    /// total variance decreasing in expiry at fixed log-moneyness (calendar
    /// arbitrage). The message names the node.
    pub fn from_implied_vol(
        surface: &VolSurface,
        forwards: &[f64],
        wing_policy: ImpliedWingPolicy,
    ) -> Result<Self> {
        validate_diagnostic_grid(surface, forwards)?;
        let expiries = surface.expiries().to_vec();
        let strikes = surface.secondary_values().to_vec();

        let mut local_vols = Vec::with_capacity(expiries.len() * strikes.len());
        for (ei, &t) in expiries.iter().enumerate() {
            for (si, &strike) in strikes.iter().enumerate() {
                let arbitrage = |what: String| {
                    Error::Validation(format!(
                        "cannot extract local volatility at expiry {t}, strike {strike}: {what}"
                    ))
                };
                let node = dupire_node(surface, forwards, ei, si, wing_policy)
                    .ok_or_else(|| arbitrage("implied total variance is not positive".into()))?;
                let dw_dt = node.dw_dt.ok_or_else(|| {
                    arbitrage("matched strike outside implied volatility support".into())
                })?;
                if !(node.density.is_finite() && node.density > 0.0) {
                    return Err(arbitrage(format!(
                        "the Dupire density is {:e}, not positive (butterfly arbitrage)",
                        node.density
                    )));
                }
                if !dw_dt.is_finite() || dw_dt < 0.0 {
                    return Err(arbitrage(format!(
                        "total variance falls with expiry at fixed log-moneyness, slope {dw_dt:e} \
                         (calendar arbitrage)"
                    )));
                }
                let local_vol = (dw_dt / node.density).sqrt();
                if !local_vol.is_finite() {
                    return Err(arbitrage("the local variance is not finite".into()));
                }
                local_vols.push(local_vol);
            }
        }

        let mut grid = Self::new(expiries, strikes, local_vols)?;
        grid.kind = LocalVolGridKind::Pointwise;
        Ok(grid)
    }

    /// Extract local volatility after Gaussian smoothing of the implied
    /// volatilities along the strike axis.
    ///
    /// Each implied volatility is replaced by the Gaussian-kernel weighted
    /// average of its expiry row before [`Self::from_implied_vol`] runs. This
    /// regularises the second strike derivative, which is noisy on
    /// market-calibrated grids and is the usual source of a non-positive
    /// Dupire density.
    ///
    /// # Arguments
    ///
    /// * `surface` - Unshifted Black implied volatilities, as for
    ///   [`Self::from_implied_vol`]; other quote conventions and axes are
    ///   rejected before smoothing.
    /// * `forwards` - Forward price of the underlying for each surface expiry,
    ///   as for [`Self::from_implied_vol`].
    /// * `sigma_strikes` - Standard deviation of the Gaussian kernel in strike
    ///   (price) units, non-negative. Zero disables smoothing and equals
    ///   [`Self::from_implied_vol`].
    ///
    /// * `wing_policy` - Require observed matched strikes or extend the boundary implied sigma flat.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `sigma_strikes` is negative or not
    /// finite, and every error of [`Self::from_implied_vol`], evaluated on
    /// the smoothed surface.
    pub fn from_implied_vol_smoothed(
        surface: &VolSurface,
        forwards: &[f64],
        sigma_strikes: f64,
        wing_policy: ImpliedWingPolicy,
    ) -> Result<Self> {
        validate_diagnostic_grid(surface, forwards)?;
        if !(sigma_strikes.is_finite() && sigma_strikes >= 0.0) {
            return Err(Error::Validation(
                "sigma_strikes must be finite and non-negative".to_string(),
            ));
        }
        if sigma_strikes == 0.0 {
            return Self::from_implied_vol(surface, forwards, wing_policy);
        }

        let expiries = surface.expiries();
        let strikes = surface.secondary_values();
        let mut smoothed_vols = Vec::with_capacity(expiries.len() * strikes.len());
        for raw in surface.vols().chunks_exact(strikes.len()) {
            for &k_center in strikes {
                let mut weight_sum = 0.0;
                let mut value_sum = 0.0;
                for (&k_j, &vol) in strikes.iter().zip(raw) {
                    let d = (k_j - k_center) / sigma_strikes;
                    let w = (-0.5 * d * d).exp();
                    weight_sum += w;
                    value_sum += w * vol;
                }
                smoothed_vols.push(value_sum / weight_sum);
            }
        }

        // Smoothing changes values only, preserving the full artifact contract
        // before the canonical extractor validates it again.
        let smoothed_surface = VolSurface::from_grid(
            surface.id().as_str(),
            expiries,
            strikes,
            &smoothed_vols,
            VolGridOpts {
                secondary_axis: surface.secondary_axis(),
                quote_type: surface.quote_type(),
                interpolation_mode: surface.interpolation_mode(),
            },
            surface.displacements(),
        )?;

        Self::from_implied_vol(&smoothed_surface, forwards, wing_policy)
    }

    /// Returns the origin and time interpolation convention of this grid.
    pub fn kind(&self) -> LocalVolGridKind {
        self.kind
    }

    pub(crate) fn calibration_spot(&self) -> Option<f64> {
        self.calibration_forwards.as_ref().map(|basis| basis[0])
    }

    pub(crate) fn validate_carry(&self, carry: f64) -> Result<()> {
        if let Some(basis) = &self.calibration_forwards {
            for (&time, &forward) in self.expiries.iter().zip(&basis[1..]) {
                let difference = (basis[0].ln() - forward.ln()) + carry * time;
                if !difference.is_finite() || difference.abs() > 1e-10 {
                    return Err(Error::Validation(format!(
                        "the constant simulation carry disagrees with the calibrating forward {forward} at tenor {time}"
                    )));
                }
            }
        }
        Ok(())
    }

    /// Coefficient discontinuities for a diffusion driven by this grid.
    pub(crate) fn tenor_knots(&self) -> &[f64] {
        if self.kind == LocalVolGridKind::Calibrated {
            &self.expiries[..self.expiries.len() - 1]
        } else {
            &[]
        }
    }

    fn bucket_vol(&self, idx: usize, spot: f64) -> f64 {
        let width = self.strikes.len();
        let start = idx.min(self.expiries.len() - 1) * width;
        super::source::linear_clamped(&self.strikes, &self.local_vols[start..start + width], spot)
    }

    /// Evaluate the local volatility at a given (expiry, strike) point.
    ///
    /// Calibrated rows apply from the preceding tenor (inclusive) to the row tenor (exclusive).
    /// Explicit and pointwise grids interpolate bilinearly. For coordinates outside
    /// the grid, clamps to the nearest boundary value (flat extrapolation).
    ///
    /// # Arguments
    ///
    /// * `expiry` - Time in years from the surface's valuation date.
    /// * `strike` - Level of the underlying in price units; in a simulation,
    ///   the spot at that time.
    ///
    /// # Returns
    ///
    /// Local volatility `σ_loc(T, K)` as an annualized decimal; `NaN` if
    /// either coordinate is `NaN`.
    pub fn value(&self, expiry: f64, strike: f64) -> f64 {
        if expiry.is_nan() || strike.is_nan() {
            return f64::NAN;
        }
        if self.kind == LocalVolGridKind::Calibrated {
            let idx = self.expiries.partition_point(|t| *t <= expiry);
            return self.bucket_vol(idx, strike);
        }
        let n_str = self.strikes.len();
        let (e0, e1, u) = super::source::segment_clamped(&self.expiries, expiry);
        let (s0, s1, v) = super::source::segment_clamped(&self.strikes, strike);
        if e0 == e1 && s0 == s1 {
            return self.local_vols[e0 * n_str + s0];
        }
        super::source::bilinear(
            self.local_vols[e0 * n_str + s0],
            self.local_vols[e1 * n_str + s0],
            self.local_vols[e0 * n_str + s1],
            self.local_vols[e1 * n_str + s1],
            u,
            v,
        )
    }

    /// Returns the expiry axis in years.
    pub fn expiries(&self) -> &[f64] {
        &self.expiries
    }

    /// Returns the strike axis in price units of the underlying.
    pub fn strikes(&self) -> &[f64] {
        &self.strikes
    }

    /// Returns the local volatilities as annualized decimals in row-major
    /// order: node (`expiry_index`, `strike_index`) is at
    /// `expiry_index * strikes().len() + strike_index`.
    pub fn local_vols(&self) -> &[f64] {
        &self.local_vols
    }

    /// Grid shape as (n_expiries, n_strikes).
    pub fn grid_shape(&self) -> (usize, usize) {
        (self.expiries.len(), self.strikes.len())
    }
}

/// An arbitrage-free implied surface with a term structure of skew, shared by
/// the local-volatility tests of the extractor, the Monte Carlo process and
/// the PDE.
#[cfg(test)]
pub(crate) mod test_support {
    use finstack_quant_core::market_data::surfaces::VolSurface;

    /// SSVI surface `w(k, θ) = θ/2·(1 + ρφk + √((φk + ρ)² + 1 − ρ²))` with
    /// `θ = σ₀²·T` and `φ = η/√θ` (Gatheral & Jacquier 2014, free of static
    /// arbitrage for `η(1 + |ρ|) ≤ 2`).
    #[derive(Debug, Clone, Copy)]
    pub(crate) struct Ssvi {
        /// At-the-money volatility level.
        pub(crate) sigma0: f64,
        /// Spot-volatility correlation; negative gives an equity skew.
        pub(crate) rho: f64,
        /// Curvature scale.
        pub(crate) eta: f64,
    }

    /// The surface every local-volatility repricing test uses: 20% ATM
    /// volatility with an at-the-money skew of about `-0.15/√T` per unit of
    /// log-moneyness.
    pub(crate) const SKEWED: Ssvi = Ssvi {
        sigma0: 0.2,
        rho: -0.5,
        eta: 0.6,
    };

    impl Ssvi {
        /// Total variance and its exact derivatives
        /// `(w, ∂w/∂T, ∂w/∂k, ∂²w/∂k²)` at log-moneyness `k` and expiry `t`.
        pub(crate) fn total_variance(&self, k: f64, t: f64) -> (f64, f64, f64, f64) {
            let theta = self.sigma0 * self.sigma0 * t;
            let phi = self.eta / theta.sqrt();
            let root = ((phi * k + self.rho).powi(2) + 1.0 - self.rho * self.rho).sqrt();
            let w = 0.5 * theta * (1.0 + self.rho * phi * k + root);
            let dw_dk = 0.5 * theta * phi * (self.rho + (phi * k + self.rho) / root);
            let d2w_dk2 = 0.5 * theta * phi * phi * (1.0 - self.rho * self.rho) / root.powi(3);
            // φ'(θ) = −φ/(2θ).
            let dw_dtheta = 0.5 * (1.0 + self.rho * phi * k + root)
                - 0.25 * phi * k * (self.rho + (phi * k + self.rho) / root);
            (w, self.sigma0 * self.sigma0 * dw_dtheta, dw_dk, d2w_dk2)
        }

        /// Black implied volatility at log-moneyness `k` and expiry `t`.
        pub(crate) fn implied_vol(&self, k: f64, t: f64) -> f64 {
            (self.total_variance(k, t).0 / t).sqrt()
        }

        /// Exact Dupire local volatility at log-moneyness `k` and expiry `t`.
        pub(crate) fn local_vol(&self, k: f64, t: f64) -> f64 {
            let (w, dw_dt, dw_dk, d2w_dk2) = self.total_variance(k, t);
            let density = 1.0 - k / w * dw_dk
                + 0.25 * (-0.25 - 1.0 / w + k * k / (w * w)) * dw_dk * dw_dk
                + 0.5 * d2w_dk2;
            (dw_dt / density).sqrt()
        }

        /// Implied surface sampled on `expiries` x `strikes`, with
        /// `forwards[i]` the forward of `expiries[i]`.
        pub(crate) fn surface(
            &self,
            expiries: &[f64],
            strikes: &[f64],
            forwards: &[f64],
        ) -> VolSurface {
            use finstack_quant_core::market_data::surfaces::{
                VolGridOpts, VolQuoteType, VolSurfaceAxis,
            };
            let mut vols = Vec::with_capacity(expiries.len() * strikes.len());
            for (&t, &forward) in expiries.iter().zip(forwards) {
                for &strike in strikes {
                    vols.push(self.implied_vol((strike / forward).ln(), t));
                }
            }
            VolSurface::from_grid(
                "SSVI",
                expiries,
                strikes,
                &vols,
                VolGridOpts {
                    secondary_axis: VolSurfaceAxis::Strike,
                    quote_type: VolQuoteType::BlackLognormal,
                    interpolation_mode:
                        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
                },
                None,
            )
            .expect("SSVI surface builds")
        }
    }

    /// `count` equally spaced values from `start` to `end` inclusive.
    pub(crate) fn linspace(start: f64, end: f64, count: usize) -> Vec<f64> {
        (0..count)
            .map(|i| start + (end - start) * i as f64 / (count - 1) as f64)
            .collect()
    }

    /// Forwards `spot·exp(carry·T)` for each expiry.
    pub(crate) fn forwards(spot: f64, carry: f64, expiries: &[f64]) -> Vec<f64> {
        expiries.iter().map(|t| spot * (carry * t).exp()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{SKEWED, forwards, linspace};
    use super::*;
    use crate::volatility::arbitrage::{ArbitrageCheckConfig, check_surface};
    use finstack_quant_core::market_data::surfaces::VolInterpolationMode;

    const EXPIRIES: [f64; 4] = [0.25, 0.5, 1.0, 2.0];
    const STRIKES: [f64; 7] = [70.0, 80.0, 90.0, 100.0, 110.0, 120.0, 130.0];

    /// Coarse arbitrage-free skewed surface under a 2% carry.
    fn test_surface() -> (VolSurface, Vec<f64>) {
        let forwards = forwards(100.0, 0.02, &EXPIRIES);
        (SKEWED.surface(&EXPIRIES, &STRIKES, &forwards), forwards)
    }

    fn flat_surface(expiries: &[f64], strikes: &[f64], vol: f64) -> VolSurface {
        VolSurface::from_grid(
            "FLAT",
            expiries,
            strikes,
            &vec![vol; expiries.len() * strikes.len()],
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("flat surface should build")
    }

    #[test]
    fn test_surface_passes_the_arbitrage_checks() {
        let (surface, forwards) = test_surface();
        let report = check_surface(
            &surface,
            &ArbitrageCheckConfig {
                total_variance_abs_tol: Some(1e-10),
                check_local_vol_density: true,
                forward_prices: Some(forwards),
                ..ArbitrageCheckConfig::default()
            },
        )
        .expect("arbitrage check runs");
        assert_ne!(
            report.status,
            crate::volatility::arbitrage::ArbitrageStatus::Failed,
            "{:?}",
            report.violations
        );
    }

    #[test]
    fn local_vol_rejects_unsupported_conventions_before_smoothing() {
        let (base, forwards) = test_surface();
        let shifted = VolSurface::from_grid(
            base.id(),
            base.expiries(),
            base.secondary_values(),
            base.vols(),
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::ShiftedBlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            Some(&[20.0; 4]),
        )
        .expect("shifted surface");
        let normal = VolSurface::from_grid(
            base.id(),
            base.expiries(),
            base.secondary_values(),
            base.vols(),
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::Normal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("normal surface");
        let tenor_grid = VolSurface::from_grid(
            base.id(),
            base.expiries(),
            base.secondary_values(),
            base.vols(),
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Tenor,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("tenor surface");
        for surface in [shifted, normal, tenor_grid] {
            let expected_error = LocalVolSurface::from_implied_vol(
                &surface,
                &forwards,
                crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            )
            .expect_err("unshifted Black extraction must reject incompatible metadata")
            .to_string();
            for width in [0.0, 7.5] {
                let smoothed_error = LocalVolSurface::from_implied_vol_smoothed(
                    &surface,
                    &forwards,
                    width,
                    crate::volatility::local_vol::ImpliedWingPolicy::Flat,
                )
                .expect_err("smoothing must preserve and enforce input convention")
                .to_string();
                assert_eq!(smoothed_error, expected_error);
            }
        }
    }

    #[test]
    fn local_vol_rejects_bad_forwards_and_thin_grids() {
        let (surface, forwards) = test_surface();
        for bad in [
            vec![100.0],
            vec![100.0, 100.0, 100.0, f64::NAN],
            vec![100.0, 100.0, 0.0, 100.0],
            vec![100.0, -1.0, 100.0, 100.0],
        ] {
            let error = LocalVolSurface::from_implied_vol(
                &surface,
                &bad,
                crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            )
            .expect_err("invalid forwards must be rejected");
            assert!(error.to_string().contains("forward"), "{error}");
        }

        let one_expiry = flat_surface(&[1.0], &[80.0, 90.0, 100.0, 110.0, 120.0], 0.2);
        assert!(
            LocalVolSurface::from_implied_vol(
                &one_expiry,
                &[100.0],
                crate::volatility::local_vol::ImpliedWingPolicy::Flat
            )
            .is_err()
        );
        let two_strikes = flat_surface(&[1.0, 2.0], &[90.0, 110.0], 0.2);
        assert!(
            LocalVolSurface::from_implied_vol(
                &two_strikes,
                &[100.0, 100.0],
                crate::volatility::local_vol::ImpliedWingPolicy::Flat
            )
            .is_err()
        );
        assert!(
            LocalVolSurface::from_implied_vol(
                &surface,
                &forwards,
                crate::volatility::local_vol::ImpliedWingPolicy::Flat
            )
            .is_ok()
        );
    }

    /// Pins the row-major (expiry = slow axis, strike = fast axis) storage
    /// contract on an asymmetric grid, so a transposed index would be caught
    /// rather than silently returning a neighbouring cell's volatility.
    #[test]
    fn local_vol_grid_is_row_major_expiry_slow_strike_fast() {
        let (surface, forwards) = test_surface();
        let lv = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("extraction should succeed");

        // 4 expiries x 7 strikes: a transposition would report (7, 4).
        assert_eq!(lv.grid_shape(), (4, 7));
        assert_eq!(lv.expiries(), EXPIRIES);
        assert_eq!(lv.strikes(), STRIKES);
        assert_eq!(lv.local_vols().len(), 28);
        assert_eq!(lv.value(EXPIRIES[1], STRIKES[5]), lv.local_vols()[7 + 5]);

        // Query with the axes swapped: 0.5 is a valid expiry and 100.0 a valid
        // strike, but 100.0 is far outside the expiry axis and 0.5 far below
        // the strike axis, so both clamp to the (max expiry, min strike)
        // corner. If the axes were transposed internally these would agree.
        let in_order = lv.value(0.5, 100.0);
        let swapped = lv.value(100.0, 0.5);
        assert!(in_order.is_finite() && swapped.is_finite());
        assert!(
            (in_order - swapped).abs() > 1e-9,
            "expiry/strike axes appear interchangeable: in_order={in_order}, swapped={swapped}"
        );
    }

    #[test]
    fn local_vol_smoothed_rejects_negative_sigma() {
        let (surface, forwards) = test_surface();
        for width in [-1.0, f64::NAN] {
            let err = LocalVolSurface::from_implied_vol_smoothed(
                &surface,
                &forwards,
                width,
                crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            )
            .expect_err("invalid smoothing width should be rejected");
            assert!(
                err.to_string().contains("sigma_strikes"),
                "unexpected error: {err}"
            );
        }
    }

    #[test]
    fn local_vol_smoothed_zero_sigma_matches_unsmoothed() {
        let (surface, forwards) = test_surface();
        let unsmoothed = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("extraction should succeed");
        let smoothed = LocalVolSurface::from_implied_vol_smoothed(
            &surface,
            &forwards,
            0.0,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("zero smoothing should delegate to unsmoothed extractor");
        assert_eq!(smoothed, unsmoothed);
    }

    #[test]
    fn local_vol_smoothed_positive_sigma_flattens_the_skew() {
        let (surface, forwards) = test_surface();
        let raw = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("raw");
        let lv = LocalVolSurface::from_implied_vol_smoothed(
            &surface,
            &forwards,
            15.0,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("positive smoothing should succeed");

        assert!(lv.local_vols().iter().all(|v| *v > 0.0 && v.is_finite()));
        let skew = |surface: &LocalVolSurface| surface.value(1.0, 80.0) - surface.value(1.0, 120.0);
        assert!(skew(&raw) > 0.0);
        assert!(
            skew(&lv) < skew(&raw),
            "smoothing should flatten the skew: {} vs {}",
            skew(&lv),
            skew(&raw)
        );
    }

    #[test]
    fn local_vol_interpolates_bilinearly_and_extrapolates_flat() {
        let lv = LocalVolSurface::new(
            vec![1.0, 2.0],
            vec![100.0, 200.0],
            vec![0.10, 0.20, 0.30, 0.40],
        )
        .expect("valid grid");

        assert!((lv.value(1.5, 150.0) - 0.25).abs() < 1e-15);
        assert!((lv.value(1.0, 125.0) - 0.125).abs() < 1e-15);
        assert!((lv.value(1.25, 200.0) - 0.25).abs() < 1e-15);
        // Flat outside the grid, on each side of each axis.
        assert_eq!(lv.value(0.0, 50.0), 0.10);
        assert_eq!(lv.value(5.0, 50.0), 0.30);
        assert_eq!(lv.value(0.5, 1e6), 0.20);
        assert_eq!(lv.value(9.0, 1e6), 0.40);
        assert!(lv.value(f64::NAN, 100.0).is_nan());

        let single = LocalVolSurface::new(vec![1.0], vec![100.0], vec![0.3]).expect("one node");
        assert_eq!(single.value(0.2, 80.0), 0.3);
        assert_eq!(single.value(3.0, 120.0), 0.3);
    }

    #[test]
    fn local_vol_new_and_serde_enforce_the_grid_invariants() {
        for (expiries, strikes, vols) in [
            (vec![], vec![100.0], vec![]),
            (vec![1.0], vec![], vec![]),
            (vec![1.0, 1.0], vec![100.0], vec![0.2, 0.2]),
            (vec![2.0, 1.0], vec![100.0], vec![0.2, 0.2]),
            (vec![-1.0, 1.0], vec![100.0], vec![0.2, 0.2]),
            (vec![1.0], vec![0.0, 100.0], vec![0.2, 0.2]),
            (vec![1.0], vec![100.0, f64::INFINITY], vec![0.2, 0.2]),
            (vec![1.0], vec![100.0, 110.0], vec![0.2]),
            (vec![1.0], vec![100.0, 110.0], vec![0.2, -0.1]),
            (vec![1.0], vec![100.0, 110.0], vec![0.2, f64::NAN]),
        ] {
            assert!(
                LocalVolSurface::new(expiries.clone(), strikes.clone(), vols.clone()).is_err(),
                "({expiries:?}, {strikes:?}, {vols:?}) must be rejected"
            );
        }

        let (surface, forwards) = test_surface();
        let lv = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("extraction");
        let json = serde_json::to_string(&lv).expect("serialize");
        let restored: LocalVolSurface = serde_json::from_str(&json).expect("round trip");
        assert_eq!(restored, lv);

        for bad in [
            r#"{"expiries":[1.0],"strikes":[100.0],"local_vols":[0.2],"extra":1}"#,
            r#"{"expiries":[1.0],"strikes":[100.0],"local_vols":[-0.2]}"#,
            r#"{"expiries":[1.0],"strikes":[100.0],"local_vols":[]}"#,
            r#"{"expiries":[],"strikes":[],"local_vols":[]}"#,
        ] {
            assert!(
                serde_json::from_str::<LocalVolSurface>(bad).is_err(),
                "{bad}"
            );
        }
    }

    /// A flat implied volatility is its own local volatility: `w = σ²T` has
    /// `∂w/∂T = σ²`, no strike dependence and density one, whatever the
    /// forwards are. Forward differences of a linear function are exact up to
    /// rounding, so the tolerance is tight.
    #[test]
    fn local_vol_of_a_flat_surface_is_the_implied_vol() {
        let expiries = linspace(0.25, 2.0, 8);
        let strikes = linspace(60.0, 160.0, 21);
        let flat = flat_surface(&expiries, &strikes, 0.20);
        for carry in [0.0, 0.03, -0.02] {
            let lv = LocalVolSurface::from_implied_vol(
                &flat,
                &forwards(100.0, carry, &expiries),
                crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            )
            .expect("extraction should succeed");
            for (index, vol) in lv.local_vols().iter().enumerate() {
                assert!(
                    (vol - 0.20).abs() < 1e-12,
                    "carry {carry}, node {index}: local vol {vol}"
                );
            }
            assert!((lv.value(0.77, 93.0) - 0.20).abs() < 1e-12);
        }
    }

    /// Against the exact SSVI local volatility on a fine grid with sloped
    /// forwards. Interior nodes use second-order central differences.
    #[test]
    fn local_vol_matches_the_exact_ssvi_local_vol() {
        let expiries = linspace(0.1, 2.0, 77);
        let strikes = linspace(50.0, 170.0, 241);
        let forwards = forwards(100.0, 0.02, &expiries);
        let surface = SKEWED.surface(&expiries, &strikes, &forwards);
        let lv = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("extraction");

        let mut worst: f64 = 0.0;
        for (ei, &t) in expiries.iter().enumerate() {
            // Skip the edge rows and columns, which use one-sided differences.
            if ei == 0 || ei == expiries.len() - 1 {
                continue;
            }
            for &strike in &strikes[1..strikes.len() - 1] {
                // Within about three standard deviations of the forward.
                let k = (strike / forwards[ei]).ln();
                if k.abs() > 3.0 * 0.2 * t.sqrt() {
                    continue;
                }
                let exact = SKEWED.local_vol(k, t);
                worst = worst.max((lv.value(t, strike) - exact).abs());
            }
        }
        // Measured 3.7e-4 (under four basis points of volatility), at the short end.
        assert!(worst < 5e-4, "worst local-vol error {worst}");
    }

    /// Per-expiry forwards matter: holding the same cash-strike quotes but
    /// declaring a carry changes the fixed-moneyness time derivative.
    #[test]
    fn local_vol_depends_on_the_forward_term_structure() {
        // w(K,T) = 0.04 T + 0.01 ln(K / 100). The center forward remains
        // 100, so **only** the fixed-moneyness time derivative changes.
        // The remapped strikes are exact nodes in both neighboring rows.
        let expiries = [0.5, 1.0, 1.5];
        let strikes = [50.0_f64, 100.0, 200.0];
        let mut builder = VolSurface::builder("CARRY")
            .expiries(&expiries)
            .secondary_values(&strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol);
        for t in expiries {
            builder = builder.row(&strikes.map(|k| (0.04 + 0.01 * (k / 100.0).ln() / t).sqrt()));
        }
        let surface = builder.build().expect("surface");
        let density = 1.0 - 0.25 * (0.25 + 1.0 / 0.04) * 0.01_f64.powi(2);
        for (forwards, slope) in [
            ([50.0, 100.0, 200.0], 0.04 + 0.02 * std::f64::consts::LN_2),
            ([100.0; 3], 0.04),
        ] {
            let local = LocalVolSurface::from_implied_vol(
                &surface,
                &forwards,
                crate::volatility::local_vol::ImpliedWingPolicy::Flat,
            )
            .expect("positive local variance");
            assert!((local.value(1.0, 100.0) - (slope / density).sqrt()).abs() < 1e-13);
        }
    }

    /// The surface of the type-level doc example.
    #[test]
    fn local_vol_of_a_cash_strike_skew_is_steeper_than_the_implied_skew() {
        let smile = [0.24, 0.22, 0.20, 0.19, 0.185];
        let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
        let mut builder = VolSurface::builder("SKEW")
            .expiries(&EXPIRIES)
            .secondary_values(&strikes)
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol);
        for _ in &EXPIRIES {
            builder = builder.row(&smile);
        }
        let surface = builder.build().expect("surface should build");
        let lv = LocalVolSurface::from_implied_vol(
            &surface,
            &forwards(100.0, 0.02, &EXPIRIES),
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("extraction should succeed");
        assert_eq!(lv.grid_shape(), (4, 5));
        assert!(lv.value(1.0, 90.0) - lv.value(1.0, 110.0) > 0.22 - 0.19);

        // The fixture of the Python and WASM tests and of their parity case.
        let host_forwards = [100.5, 101.0, 102.0, 104.0];
        let host = LocalVolSurface::from_implied_vol(
            &surface,
            &host_forwards,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("host fixture extracts");
        assert!(host.value(1.0, 90.0) - host.value(1.0, 110.0) > 0.22 - 0.19);
        let smoothed = LocalVolSurface::from_implied_vol_smoothed(
            &surface,
            &host_forwards,
            10.0,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("smoothed host fixture extracts");
        assert!(
            smoothed.value(1.0, 80.0) - smoothed.value(1.0, 120.0)
                < host.value(1.0, 80.0) - host.value(1.0, 120.0)
        );
    }

    #[test]
    fn local_vol_rejects_calendar_arbitrage_naming_the_node() {
        let surface = VolSurface::builder("CALENDAR-BAD")
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.25, 0.25, 0.25, 0.25, 0.25])
            .row(&[0.25, 0.25, 0.25, 0.25, 0.25])
            .row(&[0.15, 0.15, 0.15, 0.15, 0.15])
            .build()
            .expect("surface should build");
        let error = LocalVolSurface::from_implied_vol(
            &surface,
            &[100.0; 3],
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect_err("total variance falls from T=1 to T=2, seen by the backward difference at T=2")
        .to_string();
        assert!(
            error.contains("calendar arbitrage") && error.contains("expiry 2, strike 80"),
            "{error}"
        );
    }

    #[test]
    fn local_vol_rejects_butterfly_arbitrage_naming_the_node() {
        let surface = VolSurface::builder("BUTTERFLY-BAD")
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[70.0, 85.0, 100.0, 115.0, 130.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.20, 0.45, 0.20, 0.45, 0.20])
            .row(&[0.21, 0.46, 0.21, 0.46, 0.21])
            .row(&[0.22, 0.47, 0.22, 0.47, 0.22])
            .build()
            .expect("surface should build");
        let error = LocalVolSurface::from_implied_vol(
            &surface,
            &[100.0; 3],
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect_err("a concave smile has negative density")
        .to_string();
        assert!(
            error.contains("butterfly arbitrage") && error.contains("expiry 0.5"),
            "{error}"
        );
        // Heavy smoothing removes the oscillation and the surface extracts.
        LocalVolSurface::from_implied_vol_smoothed(
            &surface,
            &[100.0; 3],
            60.0,
            crate::volatility::local_vol::ImpliedWingPolicy::Flat,
        )
        .expect("smoothed surface is arbitrage-free");
    }
}
