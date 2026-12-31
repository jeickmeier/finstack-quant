//! Volatility evaluation over core market-data artifacts.

use finstack_quant_core::math::scaled::ScaledFloat;
use std::sync::Arc;

use finstack_quant_core::{
    Error, InputError, Result,
    market_data::context::MarketContext,
    market_data::surfaces::{
        FxDeltaVolSurface, VolConstruction, VolCube, VolCubeExpirySlice, VolGridOpts,
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    },
    types::CurveId,
};

use super::convert::VolatilityConvention;
use super::fx::get_fx_delta_vol;
use super::sabr::SabrParameters;

/// How to handle coordinates beyond a sampled volatility grid.
#[derive(
    Debug, Copy, Clone, Eq, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum VolBoundary {
    /// Refuse coordinates outside the represented support.
    Strict,
    /// Hold the nearest boundary volatility constant.
    Flat,
}

/// Concrete computational view over the core volatility artifacts.
#[derive(Clone, Debug)]
pub enum VolSource {
    /// Strike- or tenor-grid implied-volatility observations, or a flat surface.
    ///
    /// Flat surfaces have no sampled axes. A pricing quote still validates the
    /// requested coordinates against its strike or tenor convention.
    Surface(Arc<VolSurface>),
    /// SABR parameter and forward nodes on an expiry-tenor grid.
    Cube(Arc<VolCube>),
    /// Tenor-by-strike quotes at one fixed option expiry.
    CubeExpirySlice(Arc<VolCubeExpirySlice>),
    /// FX ATM/risk-reversal/butterfly quotes in forward-delta space.
    FxDelta(Arc<FxDeltaVolSurface>),
}

/// Coordinates in the source's own units, before or after boundary handling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VolPoint {
    /// Expiry-by-absolute-strike sigma surface.
    Strike {
        /// Positive option expiry in source years.
        expiry: f64,
        /// Absolute strike in the underlying's quoted units.
        strike: f64,
    },
    /// Expiry-by-tenor sigma matrix, with reference strike qualified by the caller.
    Tenor {
        /// Positive option expiry in source years.
        expiry: f64,
        /// Positive underlying tenor in years.
        tenor: f64,
    },
    /// SABR cube on its own construction forwards.
    Cube {
        /// Positive option expiry in source years.
        expiry: f64,
        /// Positive underlying tenor in years.
        tenor: f64,
        /// Absolute strike in the construction forward's units.
        strike: f64,
        /// Requested output family. Shifted Black requires a common displacement.
        output: VolQuoteType,
    },
    /// Sampled tenor-by-strike quotes at a fixed expiry.
    Slice {
        /// Must match the fixed option expiry exactly, even with flat boundaries.
        expiry: f64,
        /// Positive underlying tenor in years.
        tenor: f64,
        /// Absolute strike in the sampled grid's units.
        strike: f64,
    },
    /// Forward-delta FX smile for the selected delivery.
    FxDelta {
        /// Positive option expiry in source years.
        expiry: f64,
        /// Positive domestic price per unit of foreign currency.
        strike: f64,
        /// Positive delivery forward in the same units and ordered pair.
        forward: f64,
        /// Maximum relative error in (0,1) on the smaller delta tail.
        delta_rel_tol: f64,
    },
}

/// One resolved annual quote. The borrowed source retains its ID, interpolation
/// mode and any construction forwards or sampled-grid provenance.
#[derive(Debug, Clone, Copy)]
pub struct VolQuote<'a> {
    /// Native annual sigma, relative for Black or absolute for normal.
    pub sigma: f64,
    /// Actual convention, including the exact common displacement where applicable.
    pub convention: VolatilityConvention,
    /// Active artifact and its namespace.
    pub source: &'a VolSource,
    /// Original expiry clock. Numeric sources may have no calendar basis.
    pub expiry_clock: Option<&'a finstack_quant_core::dates::VolatilityClock>,
    /// Coordinates requested by the pricing owner.
    pub requested: VolPoint,
    /// Coordinates used by the kernel after applying the boundary policy.
    pub effective: VolPoint,
    /// Selected policy for eligible sampled axes.
    pub boundary: VolBoundary,
}

impl VolQuote<'_> {
    /// Require the exact annual quote convention before using the sigma.
    ///
    /// # Arguments
    ///
    /// * `expected` - Pricing convention, including the signed additive shift
    ///   in underlying units for a displaced Black quote.
    pub fn require_convention(self, expected: VolatilityConvention) -> Result<Self> {
        if self.convention != expected {
            return Err(Error::Validation(format!(
                "volatility source '{}' has convention {:?}, expected {expected:?}",
                self.source.get_id(),
                self.convention
            )));
        }
        Ok(self)
    }
}

fn coordinate(axis: &[f64], x: f64, boundary: VolBoundary) -> Result<f64> {
    if !x.is_finite() {
        return Err(Error::Validation(
            "volatility coordinates must be finite".into(),
        ));
    }
    if boundary == VolBoundary::Flat {
        Ok(x.clamp(axis[0], axis[axis.len() - 1]))
    } else {
        segment(axis, x)?;
        Ok(x)
    }
}

impl VolSource {
    /// Resolve a source-specific observation in native annual units.
    ///
    /// # Arguments
    ///
    /// * `requested` - Coordinates matching the selected source and axis. A cube
    ///   also requires the output family. FX delta quotes require the delivery forward.
    /// * `boundary` - Refuse unsupported coordinates or hold eligible sampled
    ///   axes flat. FX expiry and fixed-slice identity always remain strict.
    ///
    /// # Errors
    ///
    /// Rejects incompatible axes, unsupported coordinates, mixed quote shifts,
    /// invalid Black domains and unresolved arithmetic.
    pub fn quote(&self, requested: VolPoint, boundary: VolBoundary) -> Result<VolQuote<'_>> {
        let (sigma, convention, effective, expiry_clock) = match (self, requested) {
            (Self::Surface(surface), VolPoint::Strike { expiry, strike }) => {
                surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
                let (expiry, strike) = surface_coordinates(surface, expiry, strike, boundary)?;
                (
                    get_surface_vol(surface, expiry, strike)?,
                    grid_convention(
                        surface.quote_type(),
                        surface.displacements(),
                        surface.expiries(),
                        expiry,
                    )?,
                    VolPoint::Strike { expiry, strike },
                    surface.expiry_clock(),
                )
            }
            (Self::Surface(surface), VolPoint::Tenor { expiry, tenor }) => {
                surface.require_secondary_axis(VolSurfaceAxis::Tenor)?;
                let (expiry, tenor) = surface_coordinates(surface, expiry, tenor, boundary)?;
                (
                    get_surface_vol(surface, expiry, tenor)?,
                    grid_convention(
                        surface.quote_type(),
                        surface.displacements(),
                        surface.expiries(),
                        expiry,
                    )?,
                    VolPoint::Tenor { expiry, tenor },
                    surface.expiry_clock(),
                )
            }
            (
                Self::CubeExpirySlice(slice),
                VolPoint::Slice {
                    expiry,
                    tenor,
                    strike,
                },
            ) => {
                segment(&[slice.expiry()], expiry)?;
                if tenor <= 0.0 {
                    return Err(InputError::NonPositiveValue.into());
                }
                let tenor = coordinate(slice.tenors(), tenor, boundary)?;
                check_strike(
                    slice.quote_type(),
                    slice.displacements(),
                    slice.tenors(),
                    tenor,
                    strike,
                )?;
                let strike = coordinate(slice.strikes(), strike, boundary)?;
                (
                    get_cube_expiry_slice_vol(slice, tenor, strike)?,
                    grid_convention(
                        slice.quote_type(),
                        slice.displacements(),
                        slice.tenors(),
                        tenor,
                    )?,
                    VolPoint::Slice {
                        expiry,
                        tenor,
                        strike,
                    },
                    slice.expiry_clock(),
                )
            }
            (
                Self::Cube(cube),
                VolPoint::Cube {
                    expiry,
                    tenor,
                    strike,
                    output,
                },
            ) => {
                if expiry <= 0.0 || tenor <= 0.0 {
                    return Err(InputError::NonPositiveValue.into());
                }
                let expiry = coordinate(cube.expiries(), expiry, boundary)?;
                let tenor = coordinate(cube.tenors(), tenor, boundary)?;
                let (sigma, convention) = cube_quote(cube, expiry, tenor, strike, output)?;
                (
                    sigma,
                    convention,
                    VolPoint::Cube {
                        expiry,
                        tenor,
                        strike,
                        output,
                    },
                    cube.expiry_clock(),
                )
            }
            (
                Self::FxDelta(surface),
                VolPoint::FxDelta {
                    expiry,
                    strike,
                    forward,
                    delta_rel_tol,
                },
            ) => {
                let quote =
                    get_fx_delta_vol(surface, expiry, strike, forward, boundary, delta_rel_tol)?;
                (
                    quote.sigma,
                    VolatilityConvention::Lognormal,
                    VolPoint::FxDelta {
                        expiry,
                        strike: quote.effective_strike,
                        forward,
                        delta_rel_tol,
                    },
                    surface.expiry_clock(),
                )
            }
            _ => {
                return Err(Error::Validation(format!(
                    "coordinates {requested:?} do not match volatility source '{}'",
                    self.get_id()
                )));
            }
        };
        Ok(VolQuote {
            sigma,
            convention,
            source: self,
            expiry_clock,
            requested,
            effective,
            boundary,
        })
    }

    /// Return the core artifact identifier.
    pub fn get_id(&self) -> &CurveId {
        match self {
            Self::Surface(surface) => surface.id(),
            Self::Cube(cube) => cube.id(),
            Self::CubeExpirySlice(slice) => slice.id(),
            Self::FxDelta(surface) => surface.id(),
        }
    }
}

fn surface_coordinates(
    surface: &VolSurface,
    expiry: f64,
    secondary: f64,
    boundary: VolBoundary,
) -> Result<(f64, f64)> {
    if !expiry.is_finite() || expiry <= 0.0 || !secondary.is_finite() {
        return Err(Error::Validation(
            "surface lookup requires a positive finite expiry and finite secondary coordinate"
                .into(),
        ));
    }
    check_surface_query(surface, expiry, secondary)?;
    if surface.is_flat() {
        return Ok((expiry, secondary));
    }
    Ok((
        coordinate(surface.expiries(), expiry, boundary)?,
        coordinate(surface.secondary_values(), secondary, boundary)?,
    ))
}

/// A stored shifted-Black quote has one displacement, including between rows.
fn active_shift(shifts: Option<&[f64]>, lo: usize, hi: usize) -> Result<Option<f64>> {
    let Some(shifts) = shifts else {
        return Ok(None);
    };
    if shifts[lo].partial_cmp(&shifts[hi]) != Some(std::cmp::Ordering::Equal) {
        return Err(Error::Validation(
            "cannot blend volatility quotes with different displacements".into(),
        ));
    }
    Ok(Some(shifts[lo]))
}

fn grid_convention(
    quote_type: VolQuoteType,
    shifts: Option<&[f64]>,
    axis: &[f64],
    coordinate: f64,
) -> Result<VolatilityConvention> {
    Ok(match quote_type {
        VolQuoteType::Normal => VolatilityConvention::Normal,
        VolQuoteType::BlackLognormal => VolatilityConvention::Lognormal,
        VolQuoteType::ShiftedBlackLognormal => {
            let (lo, hi) = segment(axis, coordinate.clamp(axis[0], axis[axis.len() - 1]))?;
            let shift = active_shift(shifts, lo, hi)?.ok_or_else(|| {
                Error::Validation("shifted Black quotes are missing displacement metadata".into())
            })?;
            VolatilityConvention::ShiftedLognormal { shift }
        }
    })
}

pub(super) fn segment(axis: &[f64], value: f64) -> Result<(usize, usize)> {
    if axis.is_empty() {
        return Err(InputError::TooFewPoints.into());
    }
    if !value.is_finite() {
        return Err(Error::Validation(format!(
            "volatility coordinate must be finite, got {value}"
        )));
    }
    if value < axis[0] || value > axis[axis.len() - 1] {
        return Err(Error::Validation(format!(
            "volatility coordinate {value} is out of bounds [{}, {}]",
            axis[0],
            axis[axis.len() - 1]
        )));
    }
    let upper = axis.partition_point(|node| *node <= value);
    let lower = upper - 1;
    if axis[lower].partial_cmp(&value) == Some(std::cmp::Ordering::Equal) {
        return Ok((lower, lower));
    }
    Ok((lower, upper))
}

/// Keep both endpoint distances in scale. In particular, the weight of the
/// lower node can be positive even when the upper weight rounds to one.
pub(super) fn weights(lo: f64, hi: f64, value: f64) -> [ScaledFloat; 2] {
    let scale = ScaledFloat::new;
    if lo.to_bits() == hi.to_bits() {
        return [scale(1.), scale(0.)];
    }
    let width = scale(hi).add_scaled(scale(-lo));
    [
        scale(hi).add_scaled(scale(-value)).div_scaled(width),
        scale(value).add_scaled(scale(-lo)).div_scaled(width),
    ]
}

fn variance_weights(lo: f64, hi: f64, expiry: f64) -> [ScaledFloat; 2] {
    let [a, b] = weights(lo, hi, expiry);
    let time = ScaledFloat::new(expiry);
    [
        a.mul_scaled(ScaledFloat::new(lo)).div_scaled(time),
        b.mul_scaled(ScaledFloat::new(hi)).div_scaled(time),
    ]
}

#[inline]
pub(super) fn linear(xs: &[f64], ys: &[f64], x: f64, boundary: VolBoundary) -> Result<f64> {
    let x = match boundary {
        VolBoundary::Strict => x,
        VolBoundary::Flat => x.clamp(xs[0], xs[xs.len() - 1]),
    };
    let (lo, hi) = segment(xs, x)?;
    if lo == hi {
        return Ok(ys[lo]);
    }
    finstack_quant_core::math::interp::Interpolator::linear_segment(
        (xs[lo], ys[lo]),
        (xs[hi], ys[hi]),
        x,
    )
}

pub(super) fn blend(
    values: [f64; 4],
    [t0, t1]: [ScaledFloat; 2],
    [u0, u1]: [ScaledFloat; 2],
    variance: bool,
) -> Result<f64> {
    if values.iter().all(|v| v.to_bits() == values[0].to_bits()) {
        return Ok(values[0]);
    }
    let terms = [
        t0.mul_scaled(u0),
        t1.mul_scaled(u0),
        t0.mul_scaled(u1),
        t1.mul_scaled(u1),
    ];
    let mut sum = ScaledFloat::new(0.);
    for (weight, value) in terms.into_iter().zip(values) {
        let v = ScaledFloat::new(value);
        let term = if variance { v.mul_scaled(v) } else { v };
        sum = sum.add_scaled(weight.mul_scaled(term));
    }
    if variance {
        sum.sqrt()?.checked_value()
    } else {
        sum.checked_value()
    }
}

/// Evaluate a core surface with checked coordinates.
///
/// An observed grid answers only inside its stored axes; a coordinate outside
/// them is refused, never extrapolated. A flat surface (`VolSurface::flat`)
/// is the one exception: it returns its level at any finite coordinate with a
/// positive expiry. The exception follows the surface's own mark
/// (`VolSurface::is_flat`), not its shape, so a one-node observed grid is
/// still refused away from its node.
///
/// # Arguments
///
/// * `surface` - Structurally validated observed volatility grid, or a flat surface.
/// * `expiry` - Option expiry in years: within the stored expiry axis of a grid,
///   or any positive value on a flat surface.
/// * `strike` - Secondary-axis coordinate (strike or tenor, as the surface
///   declares): within the stored grid, or any finite value on a flat surface.
///
/// # Errors
///
/// Returns an input error for a non-finite coordinate, for a coordinate outside
/// the axes of a grid, and for a non-positive expiry on a flat surface; and a
/// validation error for invalid total variance or different active quote displacements.
pub fn get_surface_vol(surface: &VolSurface, expiry: f64, strike: f64) -> Result<f64> {
    if surface.is_flat() {
        return flat_surface_level(surface, expiry, strike);
    }
    let (e0, e1) = segment(surface.expiries(), expiry)?;
    active_shift(surface.displacements(), e0, e1)?;
    let (s0, s1) = segment(surface.secondary_values(), strike)?;
    let columns = surface.secondary_values().len();
    let values = surface.vols();
    let (lo, hi) = (surface.expiries()[e0], surface.expiries()[e1]);
    let variance = surface.interpolation_mode() == VolInterpolationMode::TotalVariance;
    let t = if variance {
        variance_weights(lo, hi, expiry)
    } else {
        weights(lo, hi, expiry)
    };
    let u = weights(
        surface.secondary_values()[s0],
        surface.secondary_values()[s1],
        strike,
    );
    blend(
        [
            values[e0 * columns + s0],
            values[e1 * columns + s0],
            values[e0 * columns + s1],
            values[e1 * columns + s1],
        ],
        t,
        u,
        variance,
    )
}

/// The level of a flat surface at any finite coordinate with a positive expiry.
fn flat_surface_level(surface: &VolSurface, expiry: f64, secondary: f64) -> Result<f64> {
    if !expiry.is_finite() || !secondary.is_finite() {
        return Err(Error::Validation(format!(
            "volatility coordinates must be finite, got expiry {expiry} and secondary coordinate {secondary}"
        )));
    }
    if expiry <= 0.0 {
        return Err(Error::Validation(format!(
            "volatility expiry must be positive, got {expiry}"
        )));
    }
    surface
        .vols()
        .first()
        .copied()
        .ok_or_else(|| InputError::TooFewPoints.into())
}

fn check_strike(
    family: VolQuoteType,
    shifts: Option<&[f64]>,
    axis: &[f64],
    coordinate: f64,
    strike: f64,
) -> Result<()> {
    if family == VolQuoteType::Normal {
        return Ok(());
    }
    let displacement = if let Some(shifts) = shifts {
        let (lo, hi) = segment(axis, coordinate.clamp(axis[0], axis[axis.len() - 1]))?;
        active_shift(Some(shifts), lo, hi)?.unwrap_or(0.)
    } else {
        0.
    };
    let adjusted = strike + displacement;
    if !adjusted.is_finite() || adjusted <= 0. {
        return Err(Error::Validation(
            "Black strike must be finite and positive after displacement before clamping".into(),
        ));
    }
    Ok(())
}

fn check_surface_query(surface: &VolSurface, expiry: f64, secondary: f64) -> Result<()> {
    match surface.secondary_axis() {
        VolSurfaceAxis::Strike => check_strike(
            surface.quote_type(),
            surface.displacements(),
            surface.expiries(),
            expiry,
            secondary,
        ),
        VolSurfaceAxis::Tenor if secondary <= 0. => Err(InputError::NonPositiveValue.into()),
        VolSurfaceAxis::Tenor => Ok(()),
    }
}

/// Evaluate a core surface after clamping finite coordinates to its axes.
///
/// # Arguments
///
/// * `surface` - Structurally validated observed volatility grid.
/// * `expiry` - Positive finite option expiry in years, clamped to the stored range.
/// * `strike` - Secondary-axis coordinate; finite values are clamped.
///
/// # Errors
///
/// Returns a validation error for invalid coordinates, incompatible displacements
/// or unresolved interpolation.
pub fn get_surface_vol_clamped(surface: &VolSurface, expiry: f64, strike: f64) -> Result<f64> {
    // A flat level has no sampled axes. Pricing quotes still check the
    // requested strike or tenor against their convention in VolSource.
    if surface.is_flat() {
        return flat_surface_level(surface, expiry, strike);
    }
    let (expiry, strike) = surface_coordinates(surface, expiry, strike, VolBoundary::Flat)?;
    get_surface_vol(surface, expiry, strike)
}

/// Measure closing minus opening implied volatility at a fixed strike or tenor.
///
/// Both surfaces must have the same secondary-axis meaning, annual quote basis,
/// and effective displacement at the requested points. A Black move from 0.20
/// to 0.21 returns 0.01. A normal move from 0.008 to 0.009 returns 0.001 in
/// underlying units per square-root year.
///
/// # Arguments
///
/// * `vol_surface_id` - Identifier of the same underlying volatility surface in both market contexts.
/// * `market_t0` - Opening market containing the observed surface.
/// * `market_t1` - Closing market containing the observed surface.
/// * `expiry_t0` - Opening expiry in source years, strictly inside or on its observed grid.
/// * `expiry_t1` - Closing expiry in source years for the comparable contract or tenor.
/// * `secondary` - Absolute strike in underlying units or underlying tenor in years, as declared on both grids.
///
/// # Errors
///
/// Returns an error for missing surfaces, incompatible quote conventions or
/// annual clock bases, an out-of-grid coordinate, or inconsistent shifts.
pub fn measure_vol_surface_shift(
    vol_surface_id: impl AsRef<str>,
    market_t0: &MarketContext,
    market_t1: &MarketContext,
    expiry_t0: f64,
    expiry_t1: f64,
    secondary: f64,
) -> Result<f64> {
    let surface_t0 = market_t0.get_surface(&vol_surface_id)?;
    let surface_t1 = market_t1.get_surface(&vol_surface_id)?;
    let compatible_clocks = match (surface_t0.expiry_clock(), surface_t1.expiry_clock()) {
        (None, None) => true,
        (Some(opening), Some(closing)) => {
            opening.get_day_count() == closing.get_day_count()
                && opening.get_context() == closing.get_context()
        }
        _ => false,
    };
    if surface_t0.secondary_axis() != surface_t1.secondary_axis()
        || surface_t0.quote_type() != surface_t1.quote_type()
        || !compatible_clocks
    {
        return Err(Error::Validation(format!(
            "incompatible quote type, secondary axis or annual volatility clock basis for '{}'",
            vol_surface_id.as_ref()
        )));
    }
    let axis = surface_t0.secondary_axis();
    let reference = |expiry| match axis {
        VolSurfaceAxis::Strike => VolPoint::Strike {
            expiry,
            strike: secondary,
        },
        VolSurfaceAxis::Tenor => VolPoint::Tenor {
            expiry,
            tenor: secondary,
        },
    };
    let opening = VolSource::Surface(surface_t0);
    let closing = VolSource::Surface(surface_t1);
    let start = opening.quote(reference(expiry_t0), VolBoundary::Strict)?;
    let end = closing
        .quote(reference(expiry_t1), VolBoundary::Strict)?
        .require_convention(start.convention)?;
    Ok(end.sigma - start.sigma)
}

fn cube_params(cube: &VolCube, expiry: f64, tenor: f64) -> Result<(SabrParameters, f64)> {
    let (e0, e1) = segment(cube.expiries(), expiry)?;
    let (n0, n1) = segment(cube.tenors(), tenor)?;
    let columns = cube.tenors().len();
    let index = |e: usize, n: usize| e * columns + n;
    let p00 = &cube.params()[index(e0, n0)];
    if e0 == e1 && n0 == n1 {
        return Ok((SabrParameters::from(*p00), cube.forwards()[index(e0, n0)]));
    }
    let t = weights(cube.expiries()[e0], cube.expiries()[e1], expiry);
    let u = weights(cube.tenors()[n0], cube.tenors()[n1], tenor);
    let p10 = &cube.params()[index(e1, n0)];
    let p01 = &cube.params()[index(e0, n1)];
    let p11 = &cube.params()[index(e1, n1)];
    // segment collapses exact coordinates to one index, so these corners
    // reference only the nodes that contribute at this expiry and tenor.
    let beta = p00.beta();
    if [p10, p01, p11]
        .iter()
        .any(|node| node.beta().partial_cmp(&beta) != Some(std::cmp::Ordering::Equal))
    {
        return Err(Error::Validation(format!(
            "SABR cube '{}' cannot interpolate different beta values at expiry {expiry}, tenor {tenor}",
            cube.id()
        )));
    }
    let shift = match [p00.shift(), p10.shift(), p01.shift(), p11.shift()] {
        [None, None, None, None] => None,
        [Some(s00), Some(s10), Some(s01), Some(s11)] => {
            if [s10, s01, s11]
                .iter()
                .all(|shift| shift.partial_cmp(&s00) == Some(std::cmp::Ordering::Equal))
            {
                Some(s00)
            } else {
                Some(blend([s00, s10, s01, s11], t, u, false)?)
            }
        }
        _ => {
            return Err(Error::Validation(format!(
                "SABR cube '{}' mixes absent and explicit displacements in one parameter interpolation",
                cube.id()
            )));
        }
    };
    let params = SabrParameters::new(
        blend(
            [p00.alpha(), p10.alpha(), p01.alpha(), p11.alpha()],
            t,
            u,
            false,
        )?,
        beta,
        blend([p00.nu(), p10.nu(), p01.nu(), p11.nu()], t, u, false)?,
        blend([p00.rho(), p10.rho(), p01.rho(), p11.rho()], t, u, false)?,
        shift,
    )?;
    let forward = blend(
        [
            cube.forwards()[index(e0, n0)],
            cube.forwards()[index(e1, n0)],
            cube.forwards()[index(e0, n1)],
            cube.forwards()[index(e1, n1)],
        ],
        t,
        u,
        false,
    )?;
    Ok((params, forward))
}

/// Evaluate a complete row in its stored model coordinates, then enforce
/// the requested output family before blending any two expiry rows.
fn cube_quote(
    cube: &VolCube,
    expiry: f64,
    tenor: f64,
    strike: f64,
    output: VolQuoteType,
) -> Result<(f64, VolatilityConvention)> {
    if !strike.is_finite() {
        return Err(Error::Validation("strike must be finite".into()));
    }
    let row = |time| {
        let (params, forward) = cube_params(cube, time, tenor)?;
        let convention = match (output, params.shift()) {
            (VolQuoteType::Normal, _) => VolatilityConvention::Normal,
            (VolQuoteType::BlackLognormal, None) => VolatilityConvention::Lognormal,
            (VolQuoteType::ShiftedBlackLognormal, Some(shift)) => {
                VolatilityConvention::ShiftedLognormal { shift }
            }
            _ => {
                return Err(Error::Validation(format!(
                    "SABR cube '{}' displacement does not match {output} at expiry {time} and tenor {tenor}",
                    cube.id()
                )));
            }
        };
        let sigma = params.implied_vol(forward, strike, time, convention)?;
        Ok((sigma, convention))
    };
    if cube.interpolation_mode() != VolInterpolationMode::TotalVariance {
        return row(expiry);
    }
    let (e0, e1) = segment(cube.expiries(), expiry)?;
    let t0 = cube.expiries()[e0];
    let (v0, convention) = row(t0)?;
    if e0 == e1 {
        return Ok((v0, convention));
    }
    let t1 = cube.expiries()[e1];
    let (v1, second) = row(t1)?;
    if convention != second {
        return Err(Error::Validation(format!(
            "SABR cube '{}' cannot blend Black total variances across different displacements",
            cube.id()
        )));
    }
    let sigma = blend(
        [v0, v1, v0, v1],
        variance_weights(t0, t1, expiry),
        weights(strike, strike, strike),
        true,
    )?;
    if !sigma.is_finite() || sigma <= 0.0 {
        return Err(Error::Validation(format!(
            "vol cube '{}' produced invalid total variance at expiry {expiry}",
            cube.id()
        )));
    }
    Ok((sigma, convention))
}

/// Evaluate checked SABR cube volatility in one output convention.
///
/// # Arguments
///
/// * `cube` - Structurally validated SABR parameter and forward grid.
/// * `expiry` - Option expiry in years within the stored expiry axis.
/// * `tenor` - Underlying tenor in years within the stored tenor axis.
/// * `strike` - Strike in the same decimal-rate units as the cube forwards.
/// * `convention` - Native annual output family. Normal uses absolute units.
///   Black requires absent shifts. Shifted Black requires a stored displacement
///   on every active row, equal across rows blended in total variance.
///
/// # Errors
///
/// Returns an input error for non-finite or out-of-grid coordinates, a
/// validation error for a mismatched quote family, and a validation
/// error when the interpolated SABR expansion is undefined.
pub fn get_cube_vol(
    cube: &VolCube,
    expiry: f64,
    tenor: f64,
    strike: f64,
    convention: VolQuoteType,
) -> Result<f64> {
    Ok(cube_quote(cube, expiry, tenor, strike, convention)?.0)
}

/// Evaluate clamped SABR cube volatility in one output convention.
///
/// # Arguments
///
/// * `cube` - Structurally validated SABR parameter and forward grid.
/// * `expiry` - Positive option expiry in years; finite values are clamped to the grid.
/// * `tenor` - Positive underlying tenor in years; finite values are clamped to the grid.
/// * `strike` - Strike in the same decimal-rate units as the cube forwards.
/// * `convention` - Native annual output family. Normal uses absolute units.
///   Black requires absent shifts. Shifted Black requires a stored displacement
///   on every active row, equal across rows blended in total variance.
///
/// # Errors
///
/// Returns a validation error for invalid coordinates, conventions or expansions.
pub fn get_cube_vol_clamped(
    cube: &VolCube,
    expiry: f64,
    tenor: f64,
    strike: f64,
    convention: VolQuoteType,
) -> Result<f64> {
    if !expiry.is_finite() || !tenor.is_finite() || !strike.is_finite() {
        return Err(Error::Validation("SABR coordinates must be finite".into()));
    }
    if expiry <= 0.0 || tenor <= 0.0 {
        return Err(InputError::NonPositiveValue.into());
    }
    let expiry = expiry.clamp(
        cube.expiries()[0],
        cube.expiries()[cube.expiries().len() - 1],
    );
    let tenor = tenor.clamp(cube.tenors()[0], cube.tenors()[cube.tenors().len() - 1]);
    get_cube_vol(cube, expiry, tenor, strike, convention)
}

/// Materialize a cube tenor slice as a core surface artifact.
///
/// # Arguments
///
/// * `output_id` - Nonblank market identifier for the new sampled grid.
/// * `cube` - Source SABR cube.
/// * `tenor` - Underlying tenor in years within the stored cube axis.
/// * `strikes` - Non-empty finite strike grid in the cube forward's units.
/// * `convention` - Native annual output family. Normal uses absolute units.
///   Black requires absent shifts. Shifted Black requires a stored displacement
///   on every active row, equal across rows blended in total variance.
///
/// * `interpolation_mode` - Output sigma-grid expiry interpolation, chosen independently of the SABR cube evaluator.
///
/// # Errors
///
/// Returns a validation error for an incompatible output family, and an
/// input or structural-validation error when the requested grid cannot form a
/// valid surface artifact.
pub fn materialize_cube_tenor_slice(
    cube: &VolCube,
    tenor: f64,
    strikes: &[f64],
    convention: VolQuoteType,
    interpolation_mode: VolInterpolationMode,
    output_id: &str,
) -> Result<VolSurface> {
    let (values, displacements) =
        evaluate_cube_slice_grid(cube, CubeSliceAxis::Tenor(tenor), strikes, convention)?;
    // Each expiry can carry its own shift. Only an actual blend between
    // rows requires a common displacement, checked by active_shift.
    let mut surface = VolSurface::from_grid(
        output_id,
        cube.expiries(),
        strikes,
        &values,
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: convention,
            interpolation_mode,
        },
        displacements.as_deref(),
    )?;
    if let Some(clock) = cube.expiry_clock() {
        surface = surface.with_expiry_clock(clock.clone());
    }
    surface.with_construction(VolConstruction::Cube {
        cube: cube.clone(),
        tenor,
    })
}

enum CubeSliceAxis {
    Tenor(f64),
    Expiry(f64),
}

fn evaluate_cube_slice_grid(
    cube: &VolCube,
    axis: CubeSliceAxis,
    strikes: &[f64],
    convention: VolQuoteType,
) -> Result<(Vec<f64>, Option<Vec<f64>>)> {
    let (label, fixed_axis, fixed_coord, sampled_axis) = match axis {
        CubeSliceAxis::Tenor(tenor) => ("tenor", cube.tenors(), tenor, cube.expiries()),
        CubeSliceAxis::Expiry(expiry) => ("expiry", cube.expiries(), expiry, cube.tenors()),
    };
    if strikes.is_empty()
        || !fixed_coord.is_finite()
        || strikes.iter().any(|value| !value.is_finite())
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label} slice needs a finite {label} and a non-empty, finite strike grid"
        )));
    }
    segment(fixed_axis, fixed_coord)?;
    let coords = |sample: f64| match axis {
        CubeSliceAxis::Tenor(tenor) => (sample, tenor),
        CubeSliceAxis::Expiry(expiry) => (expiry, sample),
    };
    if strikes.windows(2).any(|pair| pair[1] <= pair[0]) {
        return Err(Error::Validation(
            "materialized strikes must increase strictly".into(),
        ));
    }
    let count = sampled_axis
        .len()
        .checked_mul(strikes.len())
        .ok_or(InputError::DimensionMismatch)?;
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| Error::Validation("materialized cube exceeds allocation limits".into()))?;
    let mut displacements = (convention == VolQuoteType::ShiftedBlackLognormal).then(Vec::new);
    if let Some(shifts) = &mut displacements {
        shifts.try_reserve_exact(sampled_axis.len()).map_err(|_| {
            Error::Validation("materialized shifts exceed allocation limits".into())
        })?;
    }
    for &sample in sampled_axis {
        let (expiry, tenor) = coords(sample);
        for (index, &strike) in strikes.iter().enumerate() {
            let (sigma, actual) = cube_quote(cube, expiry, tenor, strike, convention)?;
            values.push(sigma);
            if index == 0
                && let Some(shifts) = &mut displacements
                && let VolatilityConvention::ShiftedLognormal { shift } = actual
            {
                shifts.push(shift);
            }
        }
    }
    Ok((values, displacements))
}

/// Materialize quotes on tenor and strike axes at one fixed expiry.
///
/// # Arguments
///
/// * `output_id` - Nonblank market identifier for the new sampled grid.
/// * `interpolation_mode` - Blend the sampled sigma or its variance at this fixed option expiry.
/// * `cube` - Source SABR cube.
/// * `expiry` - Option expiry in years within the stored cube axis.
/// * `strikes` - Non-empty finite strike grid in the cube forward's units.
/// * `convention` - Native annual output family. Normal uses absolute units.
///   Black requires absent shifts. Shifted Black requires a stored displacement
///   on every active row, equal across rows blended in total variance.
///
/// # Errors
///
/// Returns a validation error for an incompatible output family, and an
/// input or structural-validation error when the requested grid cannot form a
/// valid tenor-axis surface artifact.
pub fn materialize_cube_expiry_slice(
    cube: &VolCube,
    expiry: f64,
    strikes: &[f64],
    convention: VolQuoteType,
    interpolation_mode: VolInterpolationMode,
    output_id: &str,
) -> Result<VolCubeExpirySlice> {
    let (values, displacements) =
        evaluate_cube_slice_grid(cube, CubeSliceAxis::Expiry(expiry), strikes, convention)?;
    let mut slice = VolCubeExpirySlice::from_grid(
        output_id,
        expiry,
        cube.tenors(),
        strikes,
        &values,
        convention,
        displacements.as_deref(),
    )?;
    if let Some(clock) = cube.expiry_clock() {
        slice = slice.with_expiry_clock(clock.clone());
    }
    slice.with_construction(cube.clone(), interpolation_mode)
}

/// Interpolate fixed-expiry volatility over the slice's tenor and strike axes.
///
/// # Arguments
///
/// * `slice` - Structurally validated fixed-expiry quotes with explicit tenor and strike coordinates.
/// * `tenor` - Finite underlying tenor in years within the stored axis.
/// * `strike` - Finite strike in forward-price or rate units within the stored axis.
///
/// # Errors
///
/// Returns a validation error for non-finite or out-of-grid coordinates.
pub fn get_cube_expiry_slice_vol(
    slice: &VolCubeExpirySlice,
    tenor: f64,
    strike: f64,
) -> Result<f64> {
    let (t0, t1) = segment(slice.tenors(), tenor)?;
    active_shift(slice.displacements(), t0, t1)?;
    let (s0, s1) = segment(slice.strikes(), strike)?;
    let cols = slice.strikes().len();
    let values = slice.vols();
    blend(
        [
            values[t0 * cols + s0],
            values[t1 * cols + s0],
            values[t0 * cols + s1],
            values[t1 * cols + s1],
        ],
        weights(slice.tenors()[t0], slice.tenors()[t1], tenor),
        weights(slice.strikes()[s0], slice.strikes()[s1], strike),
        slice.interpolation_mode() == VolInterpolationMode::TotalVariance,
    )
}

/// Interpolate fixed-expiry quotes with flat tenor and strike extrapolation.
///
/// # Arguments
///
/// * `slice` - Validated fixed-expiry tenor-by-strike quote grid.
/// * `tenor` - Positive underlying tenor in years; finite values are clamped to the stored axis.
/// * `strike` - Strike in forward-price or rate units; finite values are clamped to the stored axis.
///
/// # Errors
///
/// Non-finite coordinates and mixed quote displacements return validation errors.
pub fn get_cube_expiry_slice_vol_clamped(
    slice: &VolCubeExpirySlice,
    tenor: f64,
    strike: f64,
) -> Result<f64> {
    if !tenor.is_finite() || !strike.is_finite() {
        return Err(Error::Validation("slice coordinates must be finite".into()));
    }
    if tenor <= 0. {
        return Err(InputError::NonPositiveValue.into());
    }
    check_strike(
        slice.quote_type(),
        slice.displacements(),
        slice.tenors(),
        tenor,
        strike,
    )?;
    get_cube_expiry_slice_vol(
        slice,
        tenor.clamp(slice.tenors()[0], slice.tenors()[slice.tenors().len() - 1]),
        strike.clamp(
            slice.strikes()[0],
            slice.strikes()[slice.strikes().len() - 1],
        ),
    )
}
