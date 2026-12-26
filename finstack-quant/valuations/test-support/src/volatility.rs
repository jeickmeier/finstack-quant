use finstack_quant_core::dates::{Date, DayCount, DayCountContextState, VolatilityClock};
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};

/// ACT/365F expiry clock for a dated volatility fixture.
///
/// # Arguments
///
/// * `as_of` - Calibration date from which the surface expiry tenors are measured.
pub fn act365f_clock(as_of: Date) -> VolatilityClock {
    VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
        .expect("valid ACT/365F volatility clock")
}

/// Copy of `surface` under a different quote convention.
///
/// Rebuilds the surface through [`VolSurface::from_grid`], keeping its axes,
/// grid, secondary axis and interpolation mode. Displacements carry over only
/// for shifted Black quotes.
///
/// # Arguments
///
/// * `surface` - Surface to relabel; its grid and metadata are copied.
/// * `quote_type` - Quote convention of the copy.
///
/// # Errors
///
/// Returns the validation error `VolSurface::from_grid` reports for an
/// incompatible combination, such as shifted Black without displacements.
pub fn relabel_quote_type(
    surface: &VolSurface,
    quote_type: VolQuoteType,
) -> finstack_quant_core::Result<VolSurface> {
    let displacements = if quote_type == VolQuoteType::ShiftedBlackLognormal {
        surface.displacements()
    } else {
        None
    };
    let relabeled = VolSurface::from_grid(
        surface.id().as_str(),
        surface.expiries(),
        surface.secondary_values(),
        surface.vols(),
        VolGridOpts {
            secondary_axis: surface.secondary_axis(),
            quote_type,
            interpolation_mode: surface.interpolation_mode(),
        },
        displacements,
    )?;
    Ok(match surface.expiry_clock() {
        Some(clock) => relabeled.with_expiry_clock(clock.clone()),
        None => relabeled,
    })
}

/// Build a constant vol surface using provided expiries/strikes grid.
///
/// # Arguments
///
/// * `id` - Surface identifier the market context is keyed by.
/// * `expiries` - Expiry grid in years from the valuation date, ascending.
/// * `strikes` - Strike grid in the surface's quote units, ascending and strictly positive for Black lognormal quotes.
/// * `vol` - Annualised volatility, as a decimal, written at every grid node.
/// * `expiry_clock` - Optional expiry clock attached to the surface; pass `None` to leave the surface undated.
pub fn flat_vol_surface(
    id: &str,
    expiries: &[f64],
    strikes: &[f64],
    vol: f64,
    expiry_clock: Option<VolatilityClock>,
) -> VolSurface {
    flat_vol_surface_with_quote_type(
        id,
        expiries,
        strikes,
        vol,
        VolQuoteType::BlackLognormal,
        expiry_clock,
    )
}

/// Build a constant volatility surface under an explicit quote convention.
///
/// # Arguments
///
/// * `id` - Surface identifier the market context is keyed by.
/// * `expiries` - Expiry grid in years from the valuation date, strictly ascending.
/// * `strikes` - Strike grid in the surface's quote units, strictly ascending and compatible with `quote_type`.
/// * `vol` - Annualised volatility in the units of `quote_type` (decimal lognormal volatility for Black or decimal rate volatility for Bachelier), written at every grid node.
/// * `quote_type` - Quoted volatility convention stored on the surface.
/// * `expiry_clock` - Optional expiry clock attached to the surface; pass `None` to leave the surface undated.
pub fn flat_vol_surface_with_quote_type(
    id: &str,
    expiries: &[f64],
    strikes: &[f64],
    vol: f64,
    quote_type: VolQuoteType,
    expiry_clock: Option<VolatilityClock>,
) -> VolSurface {
    let mut builder = VolSurface::builder(id)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(quote_type)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(expiries)
        .secondary_values(strikes);
    if let Some(clock) = expiry_clock {
        builder = builder.expiry_clock(clock);
    }
    for _ in expiries {
        builder = builder.row(&vec![vol; strikes.len()]);
    }
    builder.build().expect("vol surface should build in tests")
}
