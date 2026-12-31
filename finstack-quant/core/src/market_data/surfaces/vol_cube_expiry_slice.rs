//! Observed volatility by tenor and strike at one fixed option expiry.

use super::{VolCube, VolInterpolationMode, VolQuoteType, VolSurfaceAxis};
use crate::{Error, Result, dates::VolatilityClock, types::CurveId};

/// A fixed-expiry slice of a volatility cube with truthful tenor and strike axes.
///
/// Values are annualized decimal volatilities in tenor-major order. Unlike an
/// expiry surface, the first grid axis is the underlying tenor, so interpolation
/// never treats tenor as elapsed option time. Computation lives in models.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "VolCubeExpirySliceWire", into = "VolCubeExpirySliceWire")]
#[schemars(try_from = "VolCubeExpirySliceWire")]
pub struct VolCubeExpirySlice {
    construction: Option<Box<SliceConstruction>>,
    id: CurveId,
    expiry: f64,
    tenors: Box<[f64]>,
    strikes: Box<[f64]>,
    vols: Box<[f64]>,
    quote_type: VolQuoteType,
    displacements: Option<Box<[f64]>>,
    expiry_clock: Option<VolatilityClock>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct SliceConstruction {
    cube: VolCube,
    interpolation_mode: VolInterpolationMode,
}

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct VolCubeExpirySliceWire {
    #[serde(skip_serializing_if = "Option::is_none")]
    construction: Option<Box<SliceConstruction>>,
    id: String,
    expiry: f64,
    tenors: Vec<f64>,
    strikes: Vec<f64>,
    vols_row_major: Vec<f64>,
    quote_type: VolQuoteType,
    #[serde(skip_serializing_if = "Option::is_none")]
    displacements: Option<Vec<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expiry_clock: Option<VolatilityClock>,
}

impl From<VolCubeExpirySlice> for VolCubeExpirySliceWire {
    fn from(slice: VolCubeExpirySlice) -> Self {
        Self {
            construction: slice.construction,
            id: slice.id.to_string(),
            expiry: slice.expiry,
            tenors: slice.tenors.into_vec(),
            strikes: slice.strikes.into_vec(),
            vols_row_major: slice.vols.into_vec(),
            quote_type: slice.quote_type,
            displacements: slice.displacements.map(Vec::from),
            expiry_clock: slice.expiry_clock,
        }
    }
}

impl TryFrom<VolCubeExpirySliceWire> for VolCubeExpirySlice {
    type Error = Error;
    fn try_from(raw: VolCubeExpirySliceWire) -> Result<Self> {
        let mut slice = Self::from_grid(
            raw.id,
            raw.expiry,
            &raw.tenors,
            &raw.strikes,
            &raw.vols_row_major,
            raw.quote_type,
            raw.displacements.as_deref(),
        )?;
        slice.expiry_clock = raw.expiry_clock;
        if let Some(basis) = raw.construction {
            slice = slice.with_construction(basis.cube, basis.interpolation_mode)?;
        }
        Ok(slice)
    }
}

impl VolCubeExpirySlice {
    /// Construct a fixed-expiry tenor-by-strike volatility artifact.
    ///
    /// # Arguments
    ///
    /// * `id` - Stable market-data identifier retained for auditing and serialization.
    /// * `expiry` - Finite, strictly positive option expiry in years, held fixed for every row.
    /// * `tenors` - Nonempty, strictly increasing positive underlying tenors in years.
    /// * `strikes` - Nonempty, strictly increasing finite strikes in forward-price or rate units.
    /// * `vols_row_major` - Nonnegative finite annualized decimal quotes, flattened in tenor-major order.
    /// * `quote_type` - Black, displaced Black, or normal units of every volatility quote.
    /// * `displacements` - One finite additive shift per tenor for displaced Black quotes; absent for other conventions.
    ///
    /// # Errors
    ///
    /// Returns an input or validation error for invalid axes, dimensions, quote values,
    /// expiry, or displacement metadata inconsistent with the quote convention.
    pub fn from_grid(
        id: impl AsRef<str>,
        expiry: f64,
        tenors: &[f64],
        strikes: &[f64],
        vols_row_major: &[f64],
        quote_type: VolQuoteType,
        displacements: Option<&[f64]>,
    ) -> Result<Self> {
        if id.as_ref().trim().is_empty() {
            return Err(Error::Validation("slice id cannot be blank".into()));
        }
        if !expiry.is_finite() || expiry <= 0.0 || tenors.iter().any(|t| *t <= 0.0) {
            return Err(Error::Validation(
                "slice expiry and tenors must be positive and finite".into(),
            ));
        }
        // Share canonical axis/grid validation; only the resulting slice's
        // truthful tenor/strike fields are retained or serialized.
        super::vol_surface::validate_grid(tenors, strikes, vols_row_major)?;
        super::vol_surface::validate_displacements(quote_type, displacements, tenors.len())?;
        super::vol_surface::validate_secondary_domain(
            VolSurfaceAxis::Strike,
            quote_type,
            strikes,
            displacements,
        )?;
        Ok(Self {
            construction: None,
            id: CurveId::new(id.as_ref()),
            expiry,
            tenors: tenors.into(),
            strikes: strikes.into(),
            vols: vols_row_major.into(),
            quote_type,
            displacements: displacements.map(Into::into),
            expiry_clock: None,
        })
    }

    /// Source clock used to measure option expiry, when available.
    pub const fn expiry_clock(&self) -> Option<&VolatilityClock> {
        self.expiry_clock.as_ref()
    }

    /// Attach the source clock without transforming existing expiry coordinates.
    ///
    /// # Arguments
    ///
    /// * `clock` - Origin and day count originally used for the stored option expiry.
    pub fn with_expiry_clock(mut self, clock: VolatilityClock) -> Self {
        if self.expiry_clock.as_ref() != Some(&clock) {
            self.construction = None;
        }
        self.expiry_clock = Some(clock);
        self
    }

    /// Bind a sampled fixed-expiry grid to its original cube.
    ///
    /// # Arguments
    ///
    /// * `cube` - Source SABR parameters and construction forwards on the
    ///   same clock and tenor axis, covering the fixed expiry.
    /// * `interpolation_mode` - Blend the output quotes in annual sigma
    ///   or total variance at the fixed expiry.
    pub fn with_construction(
        mut self,
        cube: VolCube,
        interpolation_mode: VolInterpolationMode,
    ) -> Result<Self> {
        if cube.tenors() != self.tenors()
            || cube.expiry_clock() != self.expiry_clock()
            || self.expiry < cube.expiries()[0]
            || self.expiry > cube.expiries()[cube.expiries().len() - 1]
        {
            return Err(Error::Validation(
                "fixed expiry slice and source cube disagree".into(),
            ));
        }
        self.construction = Some(Box::new(SliceConstruction {
            cube,
            interpolation_mode,
        }));
        Ok(self)
    }

    /// Original source for a sampled slice. Direct observations have no cube.
    pub fn source_cube(&self) -> Option<&VolCube> {
        self.construction.as_ref().map(|basis| &basis.cube)
    }

    /// Sampled quote interpolation. Directly supplied grids use native sigma.
    pub fn interpolation_mode(&self) -> VolInterpolationMode {
        self.construction
            .as_ref()
            .map_or(VolInterpolationMode::Vol, |basis| basis.interpolation_mode)
    }

    /// Identifier of this fixed-expiry grid.
    pub fn id(&self) -> &CurveId {
        &self.id
    }
    /// Fixed option expiry in years.
    pub fn expiry(&self) -> f64 {
        self.expiry
    }
    /// Underlying tenor axis in years.
    pub fn tenors(&self) -> &[f64] {
        &self.tenors
    }
    /// Strike axis in forward-price or decimal-rate units.
    pub fn strikes(&self) -> &[f64] {
        &self.strikes
    }
    /// Annualized decimal volatility quotes in tenor-major order.
    pub fn vols(&self) -> &[f64] {
        &self.vols
    }
    /// Every node as `(tenor, strike, vol)` in tenor-major order.
    pub fn grid_points(&self) -> impl Iterator<Item = (f64, f64, f64)> + '_ {
        let n_strikes = self.strikes.len();
        self.vols.iter().enumerate().map(move |(index, &vol)| {
            (
                self.tenors[index / n_strikes],
                self.strikes[index % n_strikes],
                vol,
            )
        })
    }
    /// Units and pricing convention of the stored volatility quotes.
    pub fn quote_type(&self) -> VolQuoteType {
        self.quote_type
    }
    /// Additive displaced-Black shifts aligned with tenors; absent for other conventions.
    pub fn displacements(&self) -> Option<&[f64]> {
        self.displacements.as_deref()
    }
    /// Number of tenor rows and strike columns.
    pub fn grid_shape(&self) -> (usize, usize) {
        (self.tenors.len(), self.strikes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_rejects_missing_displacement_and_invalid_expiry() {
        assert!(
            VolCubeExpirySlice::from_grid(
                "BAD",
                1.0,
                &[5.0],
                &[0.03],
                &[0.2],
                VolQuoteType::ShiftedBlackLognormal,
                None
            )
            .is_err()
        );
        assert!(
            VolCubeExpirySlice::from_grid(
                "BAD",
                f64::NAN,
                &[5.0],
                &[0.03],
                &[0.2],
                VolQuoteType::BlackLognormal,
                None
            )
            .is_err()
        );
        let slice = VolCubeExpirySlice::from_grid(
            "SHIFT",
            1.0,
            &[5.0],
            &[0.03],
            &[0.2],
            VolQuoteType::ShiftedBlackLognormal,
            Some(&[0.02]),
        )
        .unwrap();
        let mut raw = serde_json::to_value(slice).unwrap();
        raw["displacements"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<VolCubeExpirySlice>(raw).is_err());
        for expiry in [0.0, -1.0] {
            assert!(
                VolCubeExpirySlice::from_grid(
                    "BAD",
                    expiry,
                    &[5.0],
                    &[0.03],
                    &[0.2],
                    VolQuoteType::BlackLognormal,
                    None,
                )
                .is_err()
            );
        }
        for bad_strike in [0.0, -0.02] {
            assert!(
                VolCubeExpirySlice::from_grid(
                    "BAD-BLACK-K",
                    1.0,
                    &[5.0],
                    &[bad_strike],
                    &[0.2],
                    VolQuoteType::BlackLognormal,
                    None,
                )
                .is_err()
            );
        }
        assert!(
            VolCubeExpirySlice::from_grid(
                "BAD-SHIFT-K",
                1.0,
                &[5.0],
                &[-0.02],
                &[0.2],
                VolQuoteType::ShiftedBlackLognormal,
                Some(&[0.02]),
            )
            .is_err()
        );
        assert!(
            VolCubeExpirySlice::from_grid(
                "OK-NORMAL-K",
                1.0,
                &[5.0],
                &[-0.02],
                &[0.005],
                VolQuoteType::Normal,
                None,
            )
            .is_ok()
        );
    }
}
