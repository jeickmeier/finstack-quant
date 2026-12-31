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
//!   interpolated bilinearly, with explicit strict or flat boundaries.
//! - An implied surface with butterfly (`g ≤ 0`) or calendar (`∂w/∂T < 0`)
//!   arbitrage has no local volatility; extraction returns an error naming the
//!   first offending node. Smooth the quotes first
//!   ([`LocalVolSurface::from_implied_vol`]) or repair the surface.
//!
//! # Reference
//!
//! - Dupire, B. (1994). "Pricing with a Smile." *Risk*, 7(1), 18-20. `docs/REFERENCES.md#dupire-1994`
//! - Gatheral, J. (2006). *The Volatility Surface: A Practitioner's Guide*.
//!   John Wiley & Sons. Chapters 1-2. `docs/REFERENCES.md#gatheral-volatility-surface`

use super::VolBoundary;
pub use crate::volatility::dupire::ImpliedWingPolicy;
use crate::volatility::dupire::{finite_diff_time, node_density};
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

/// Exact inputs for replay of a pointwise Dupire extraction.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct DupireInputs {
    surface: VolSurface,
    forwards: Vec<f64>,
    wing_policy: ImpliedWingPolicy,
    region: [usize; 4],
    sigma_strikes: Option<f64>,
}

/// Local volatility surface `σ_loc(T, K)` on a rectangular expiry-by-strike
/// grid. Explicit and pointwise grids interpolate bilinearly. Premium-calibrated
/// rows are constant across each preceding tenor interval and linear in strike.
/// Outside the grid only an explicit flat policy extends the nearest boundary.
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
/// let forwards = [100.5012520859401, 101.00501670841679, 102.02013400267558, 104.08107741923882];
/// let local_vol = LocalVolSurface::from_implied_vol(&surface, &forwards, finstack_quant_models::volatility::local_vol::ImpliedWingPolicy::Flat, None, None)?;
///
/// assert_eq!(local_vol.grid_shape(), (4, 5));
/// // A negative skew is steeper in local than in implied volatility.
/// use finstack_quant_models::volatility::VolBoundary::Strict;
/// assert!(local_vol.value(1.0, 90.0, Strict)? > local_vol.value(1.0, 110.0, Strict)?);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawLocalVolSurface")]
pub struct LocalVolSurface {
    /// Grid construction and interpolation convention.
    kind: LocalVolGridKind,
    /// Original implied quotes, forward association and query choices.
    #[serde(skip_serializing_if = "Option::is_none")]
    dupire: Option<Box<DupireInputs>>,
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
    /// Original implied quotes, forward association and query choices.
    #[serde(skip_serializing_if = "Option::is_none")]
    dupire: Option<Box<DupireInputs>>,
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
        if (raw.kind == LocalVolGridKind::Pointwise) != raw.dupire.is_some() {
            return Err(Error::Validation(
                "only pointwise local volatility requires Dupire inputs".into(),
            ));
        }
        if let Some(inputs) = raw.dupire {
            let derived = Self::from_implied_vol(
                &inputs.surface,
                &inputs.forwards,
                inputs.wing_policy,
                Some(inputs.region),
                inputs.sigma_strikes,
            )?;
            if derived.expiries != grid.expiries
                || derived.strikes != grid.strikes
                || derived.local_vols != grid.local_vols
            {
                return Err(Error::Validation(
                    "local volatility does not match its Dupire inputs".into(),
                ));
            }
            return Ok(derived);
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
            dupire: None,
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
        use finstack_quant_core::table::{TableColumn, TableEnvelope};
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
                TableColumn::float64("expiry", exp_col),
                TableColumn::float64("strike", strike_col),
                TableColumn::float64("local_vol", self.local_vols.clone()),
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
    /// * `region` - Half-open original index ranges [first row, end row, first
    ///   column, end column], or `None` for the full grid. Stencils always
    ///   use the full source even for singleton outputs.
    /// * `sigma_strikes` - Positive finite Gaussian smoothing width in strike
    ///   units. Select `None` to use the original implied quotes unchanged.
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
        region: Option<[usize; 4]>,
        sigma_strikes: Option<f64>,
    ) -> Result<Self> {
        validate_diagnostic_grid(surface, forwards)?;
        let expiries = surface.expiries();
        let strikes = surface.secondary_values();
        let region = super::dupire::checked_region(surface, region)?;
        let [r0, r1, c0, c1] = region;
        let size = (r1 - r0)
            .checked_mul(c1 - c0)
            .ok_or_else(|| Error::Validation("Dupire output size overflow".into()))?;
        let mut local_vols = Vec::new();
        local_vols
            .try_reserve_exact(size)
            .map_err(|_| Error::Internal("Dupire output allocation failed".into()))?;
        let smoothed = sigma_strikes
            .map(|width| Self::smooth(surface, width))
            .transpose()?;
        let effective = smoothed.as_ref().unwrap_or(surface);
        for (ei, &t) in expiries.iter().enumerate().take(r1).skip(r0) {
            for (si, &strike) in strikes.iter().enumerate().take(c1).skip(c0) {
                let arbitrage = |what: String| {
                    Error::Validation(format!(
                        "cannot extract local volatility at expiry {t}, strike {strike}: {what}"
                    ))
                };
                let density = node_density(effective, forwards[ei], ei, si)
                    .map_err(|err| arbitrage(err.to_string()))?
                    .ok_or_else(|| arbitrage("implied total variance is not positive".into()))?;
                let slope =
                    finite_diff_time(effective, expiries, forwards, ei, strike, wing_policy)
                        .map_err(|err| arbitrage(err.to_string()))?
                        .ok_or_else(|| {
                            arbitrage("matched strike outside implied volatility support".into())
                        })?;
                if density.significand() <= 0.0 {
                    return Err(arbitrage(
                        "nonpositive Dupire density (butterfly arbitrage)".into(),
                    ));
                }
                if slope.significand() < 0.0 {
                    return Err(arbitrage("total variance falls with expiry at fixed log-moneyness (calendar arbitrage)".into()));
                }
                let local_vol = slope
                    .div_scaled(density)
                    .sqrt()
                    .and_then(|s| s.checked_value())
                    .map_err(|err| arbitrage(err.to_string()))?;
                local_vols.push(local_vol);
            }
        }

        let mut grid = Self::new(
            expiries[r0..r1].to_vec(),
            strikes[c0..c1].to_vec(),
            local_vols,
        )?;
        grid.kind = LocalVolGridKind::Pointwise;
        grid.dupire = Some(Box::new(DupireInputs {
            surface: surface.clone(),
            forwards: forwards.to_vec(),
            wing_policy,
            region,
            sigma_strikes,
        }));
        Ok(grid)
    }

    fn smooth(surface: &VolSurface, sigma_strikes: f64) -> Result<VolSurface> {
        if !sigma_strikes.is_finite() || sigma_strikes <= 0. {
            return Err(Error::Validation(
                "sigma_strikes must be finite and positive".into(),
            ));
        }
        let width = surface.secondary_values().len();
        if surface.vols().len().checked_mul(width).is_none()
            || width
                > finstack_quant_core::math::MAX_WORKSPACE_BYTES
                    / size_of::<finstack_quant_core::math::scaled::ScaledFloat>()
        {
            return Err(Error::Validation(
                "Dupire smoothing exceeds addressable workspace".into(),
            ));
        }
        let expiries = surface.expiries();
        let strikes = surface.secondary_values();
        let mut smoothed_vols = Vec::new();
        smoothed_vols
            .try_reserve_exact(surface.vols().len())
            .map_err(|_| Error::Internal("Dupire smoothing allocation failed".into()))?;
        let mut terms = Vec::new();
        terms
            .try_reserve_exact(width)
            .map_err(|_| Error::Internal("Dupire smoothing workspace allocation failed".into()))?;
        let mut sum = finstack_quant_core::math::scaled::ScaledSum::default();
        for raw in surface.vols().chunks_exact(strikes.len()) {
            if raw.iter().all(|vol| vol.to_bits() == raw[0].to_bits()) {
                smoothed_vols.extend_from_slice(raw);
                continue;
            }
            for &k_center in strikes {
                use finstack_quant_core::math::scaled::ScaledFloat;
                let mut weights = finstack_quant_core::math::summation::NeumaierAccumulator::new();
                terms.clear();
                for (&k_j, &vol) in strikes.iter().zip(raw) {
                    let d = (k_j - k_center) / sigma_strikes;
                    let log_weight = -0.5 * d * d;
                    let weight = log_weight.exp();
                    weights.add(weight)?;
                    let weighted = if weight.is_normal() {
                        ScaledFloat::new(weight).mul_scaled(ScaledFloat::new(vol))
                    } else {
                        // Even a weight below the binary64 range can still
                        // contribute after multiplication by a large quote.
                        ScaledFloat::new((log_weight + vol.ln()).exp())
                    };
                    terms.push(weighted);
                }
                smoothed_vols.push(
                    sum.sum(terms.iter().copied())?
                        .div_scaled(ScaledFloat::new(weights.get_total()?))
                        .checked_value()?,
                );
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

        let smoothed_surface = match surface.expiry_clock() {
            Some(clock) => smoothed_surface.with_expiry_clock(clock.clone()),
            None => smoothed_surface,
        };
        Ok(smoothed_surface)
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

    /// Evaluate annualized local sigma at an elapsed time and spot.
    ///
    /// Calibrated rows apply from the preceding tenor (inclusive) to the row
    /// tenor (exclusive). Explicit and pointwise grids interpolate bilinearly.
    ///
    /// # Arguments
    ///
    /// * `expiry` - Finite nonnegative time in model years from inception.
    /// * `strike` - Positive finite spot in the grid's price units.
    /// * `boundary` - Reject unsupported coordinates or hold the nearest
    ///   boundary flat. Calibrated time buckets start at zero.
    ///
    /// # Errors
    ///
    /// Rejects invalid coordinates, strict extrapolation and unresolved interpolation.
    pub fn value(&self, expiry: f64, strike: f64, boundary: VolBoundary) -> Result<f64> {
        if !expiry.is_finite() || expiry < 0. || !strike.is_finite() || strike <= 0. {
            return Err(Error::Validation(
                "local volatility requires finite nonnegative time and positive spot".into(),
            ));
        }
        let width = self.strikes.len();
        let row = |index: usize| {
            let start = index * width;
            super::source::linear(
                &self.strikes,
                &self.local_vols[start..start + width],
                strike,
                boundary,
            )
        };
        let last = self.expiries.len() - 1;
        if self.kind == LocalVolGridKind::Calibrated {
            if boundary == VolBoundary::Strict && expiry > self.expiries[last] {
                return Err(Error::Validation(
                    "time beyond calibrated volatility support".into(),
                ));
            }
            return row(self.expiries.partition_point(|t| *t <= expiry).min(last));
        }
        let time = match boundary {
            VolBoundary::Strict => expiry,
            VolBoundary::Flat => expiry.clamp(self.expiries[0], self.expiries[last]),
        };
        let (lo, hi) = super::source::segment(&self.expiries, time)?;
        if lo == hi {
            return row(lo);
        }
        let spot = match boundary {
            VolBoundary::Strict => strike,
            VolBoundary::Flat => strike.clamp(self.strikes[0], self.strikes[width - 1]),
        };
        let (l, r) = super::source::segment(&self.strikes, spot)?;
        let v = |i: usize, j: usize| self.local_vols[i * width + j];
        super::source::blend(
            [v(lo, l), v(hi, l), v(lo, r), v(hi, r)],
            super::source::weights(self.expiries[lo], self.expiries[hi], time),
            super::source::weights(self.strikes[l], self.strikes[r], spot),
            false,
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

#[cfg(test)]
#[path = "tests/local_vol.rs"]
mod tests;
