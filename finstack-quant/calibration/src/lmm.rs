//! LMM/BGM factor-loading calibration to the swaption volatility surface.
//!
//! The Bermudan LMM pricer uses a flat 2-factor loading structure
//!
//! ```text
//! λ_i = base_vol · ĝ_i,   ĝ_i = [1 − α·f_i, α·f_i, 0],   f_i = i / N
//! ```
//!
//! The shape vectors `ĝ_i` are fixed (a linear-decay proxy for the first two
//! principal components of the forward-rate correlation matrix), but the
//! overall scale `base_vol` is calibrated to the earliest remaining
//! co-terminal European swaption using the Rebonato approximation.
//! Plugging a raw swaption-surface vol straight in as `base_vol`
//! (the previous behaviour) is wrong: the surface quotes the *swap-rate*
//! Black vol, not the *forward-rate* instantaneous vol — the two differ by
//! the Rebonato shape factor `R` derived below.
//!
//! # Rebonato swaption-vol approximation
//!
//! For a European swaption with expiry `T_e` on the co-terminal swap covering
//! forwards `[first, N)`, the forward swap rate is the weighted basket
//! `S = Σ_i w_i F_i` with annuity weights `w_i = τ_i P(0,T_{i+1}) / A`. Its
//! Black variance to expiry is (Rebonato 2002, Ch. 8; Andersen–Piterbarg
//! 2010, §16.5)
//!
//! ```text
//! σ²_swaption · T_e ≈ (1/S²) Σ_i Σ_j w_i w_j F_i F_j ∫₀^{T_e} λ_i(t)·λ_j(t) dt
//! ```
//!
//! With **time-constant** loadings `λ_i = base_vol · ĝ_i` the integral is
//! `base_vol² · (ĝ_i·ĝ_j) · T_e`, so the swaption vol is *exactly linear* in
//! `base_vol`:
//!
//! ```text
//! σ_swaption = base_vol · R,
//! R = sqrt( (1/S²) Σ_i Σ_j w_i w_j F_i F_j (ĝ_i·ĝ_j) )
//! ```
//!
//! Without displacement, calibration is the closed-form
//! `base_vol = σ_market / R`. This matches the market volatility within the
//! frozen-weight Rebonato approximation; it is not an exact multi-forward
//! Monte Carlo repricing guarantee.
//!
//! For displaced (shifted-lognormal) dynamics the same identity holds with
//! `F_i → F_i + d_i` and `S → S + d`, which is the basket level the
//! shifted-lognormal swap rate diffuses. The market surface quotes the
//! *Black lognormal* vol on `S`, while `base_vol · R` is the lognormal vol
//! of the shifted level `S + d`. The market ATM Black premium is therefore
//! inverted at shifted forward and strike `S + d`, at the same expiry, before
//! the `1/R` division. This preserves the finite-expiry premium, including
//! for a single forward where the displaced-lognormal model is exact.
//!
//! # References
//!
//! - Rebonato, R. (2002). *Modern Pricing of Interest-Rate Derivatives*,
//!   Ch. 8, Princeton University Press. `docs/REFERENCES.md#rebonato-2004-volatility-correlation`
//! - Andersen, L. & Piterbarg, V. (2010). *Interest Rate Modeling*, Vol. 2,
//!   §16.5, Atlantic Financial Press. `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::closed_form::black76_price;
use finstack_quant_models::closed_form::{IvControls, OptionModel, implied_vol};
use finstack_quant_valuations_rates::swaption::BermudanSwaption;
use finstack_quant_valuations_rates::swaption::BermudanSwaptionLmmPricer;

/// Inputs describing the co-terminal swap underlying one European swaption
/// slice of a Bermudan exercise schedule, expressed in LMM forward-rate
/// coordinates, already trimmed to the earliest eligible exercise.
#[derive(Debug, Clone)]
struct CoTerminalSlice<'a> {
    /// Tenor dates `T_0..T_N` (year fractions, length `N+1`).
    tenors: &'a [f64],
    /// Accrual factors `τ_i = T_{i+1} − T_i` (length `N`).
    accrual_factors: &'a [f64],
    /// Initial forward rates `F_i(0)` (length `N`).
    initial_forwards: &'a [f64],
    /// Displacements `d_i` (length `N`).
    displacements: &'a [f64],
    /// Unscaled factor-loading shapes `ĝ_i` per forward (length `N`).
    loading_shapes: &'a [[f64; 3]],
}

/// Rebonato decomposition of the co-terminal swap: shape factor plus the
/// basket levels needed to convert between Black and displaced vols.
#[derive(Debug, Clone, Copy)]
struct RebonatoFactors {
    /// Shape factor `R` linking `base_vol` to the *displaced* swaption vol.
    shape_factor: f64,
    /// Unshifted forward swap rate `S = Σ w_i F_i`.
    swap_rate: f64,
    /// Shifted basket level `S + d = Σ w_i (F_i + d_i)`.
    shift: f64,
    #[cfg(test)]
    shifted_level: f64,
}

/// Full Rebonato decomposition; see [`RebonatoFactors`].
fn rebonato_factors(slice: &CoTerminalSlice<'_>) -> Option<RebonatoFactors> {
    let n = slice.accrual_factors.len();
    if n == 0 || slice.tenors.len() != n + 1 {
        return None;
    }

    // Discount factors P(0, T_j) for j = 0..=N from the live forwards.
    // P(0, T_0) is the numeraire base; carry it as 1.0 and divide out via
    // the annuity weights, which is scale-invariant for the basket.
    let mut df = vec![1.0_f64; n + 1];
    for k in 1..=n {
        let idx = k - 1;
        let denom = 1.0 + slice.accrual_factors[idx] * slice.initial_forwards[idx];
        if denom.abs() < 1e-15 {
            return None;
        }
        df[k] = df[k - 1] / denom;
    }

    // Annuity A = Σ τ_j P(0, T_{j+1}).
    let mut annuity = 0.0_f64;
    for k in 0..n {
        annuity += slice.accrual_factors[k] * df[k + 1];
    }
    if annuity.abs() < 1e-15 {
        return None;
    }

    // Shifted basket level S + d = Σ w_j (F_j + d_j), weights w_j = τ_j DF_{j+1}/A.
    // The displaced-lognormal swap rate diffuses about this shifted level.
    // The unshifted swap rate S = Σ w_j F_j is carried alongside for the
    // Black → displaced vol conversion.
    let mut weights = vec![0.0_f64; n];
    let mut basket = 0.0_f64;
    let mut shift = 0.0_f64;
    let mut swap_rate = 0.0_f64;
    for k in 0..n {
        let w = slice.accrual_factors[k] * df[k + 1] / annuity;
        weights[k] = w;
        swap_rate += w * slice.initial_forwards[k];
        shift += w * slice.displacements[k];
        basket += w * (slice.initial_forwards[k] + slice.displacements[k]);
    }
    if !(basket.is_finite()) || basket <= 1e-12 {
        return None;
    }

    // R² = (1/S²) Σ_i Σ_j w_i w_j (F_i+d_i)(F_j+d_j) (ĝ_i·ĝ_j).
    let mut acc = 0.0_f64;
    for i in 0..n {
        let fi = slice.initial_forwards[i] + slice.displacements[i];
        let gi = slice.loading_shapes[i];
        for j in 0..n {
            let fj = slice.initial_forwards[j] + slice.displacements[j];
            let gj = slice.loading_shapes[j];
            let dot = gi[0] * gj[0] + gi[1] * gj[1] + gi[2] * gj[2];
            acc += weights[i] * weights[j] * fi * fj * dot;
        }
    }
    let r_sq = acc / (basket * basket);
    if !(r_sq.is_finite()) || r_sq <= 0.0 {
        return None;
    }
    Some(RebonatoFactors {
        shape_factor: r_sq.sqrt(),
        swap_rate,
        shift,
        #[cfg(test)]
        shifted_level: basket,
    })
}

/// Calibrate the LMM `base_vol` to the market ATM Black premium within the
/// frozen-weight Rebonato approximation.
///
/// The Black vol quotes lognormal dynamics on the unshifted swap rate `S`,
/// while `base_vol · R` is the lognormal vol of the shifted level `S + d`.
/// The Black premium is inverted at shifted forward and strike `S + d` and
/// then divided by `R`. With zero displacement the conversion is the identity.
///
/// # Arguments
///
/// * `factors` - Prepared co-terminal swap rate and unscaled volatility factors.
/// * `market_swaption_vol` - Positive finite annual Black-lognormal volatility,
///   expressed as a decimal, at the unshifted ATM swap rate.
/// * `expiry` - Positive finite ACT/365F time from valuation to exercise, in years.
///
/// # Returns
///
/// Returns an error for invalid expiry or volatility, a degenerate swap, or an
/// ATM premium that cannot be converted to a positive finite loading scale.
fn calibrate_base_vol(
    factors: &RebonatoFactors,
    market_swaption_vol: f64,
    expiry: f64,
) -> Result<f64> {
    if !market_swaption_vol.is_finite()
        || market_swaption_vol <= 0.0
        || !expiry.is_finite()
        || expiry <= 0.0
    {
        return Err(finstack_quant_core::Error::Validation(
            "LMM requires a positive finite expiry, swap rate, shape and market volatility".into(),
        ));
    }
    let shape_factor = factors.shape_factor;
    if shape_factor <= 1e-12 || factors.swap_rate <= 1e-12 {
        return Err(finstack_quant_core::Error::Validation(
            "LMM requires a positive finite expiry, swap rate, shape and market volatility".into(),
        ));
    }
    let displaced_vol = if factors.shift == 0.0 {
        market_swaption_vol
    } else {
        let premium = black76_price(
            factors.swap_rate,
            factors.swap_rate,
            market_swaption_vol,
            expiry,
            finstack_quant_models::types::OptionType::Call,
        )?;
        let model = OptionModel::ShiftedBlack {
            forward: factors.swap_rate,
            strike: factors.swap_rate,
            shift: factors.shift,
            expiry,
            is_call: true,
        };
        implied_vol(
            &model,
            premium,
            &IvControls::new(20.0, 1e-14, 150, 0.0, 1e-9)?,
        )?
    };
    let base_vol = displaced_vol / shape_factor;
    finstack_quant_core::validation::validate_f64_positive(base_vol, "LMM base volatility")?;
    Ok(base_vol)
}

/// Calibrate the explicit flat LMM loading scale for a Bermudan swaption
/// using an explicit authored displacement and loading profile (Rec 09 Cl. 5).
///
/// # Arguments
///
/// * `swaption` - Bermudan contract whose schedule, exercise dates, curve
///   roles, and volatility-surface identifier define the target.
/// * `market` - Immutable market containing discount/projection curves and the
///   Black-lognormal swaption volatility surface with an explicit expiry clock
///   anchored on `as_of`.
/// * `as_of` - Calibration date; only exercise dates strictly after `as_of` are targeted.
/// * `displacement` - Authored shifted-lognormal displacement `d`.
/// * `loading_profile` - Authored two-factor loading profile.
///
/// # Errors
///
/// Returns an error for unsupported LMM contracts, shifted-support violations,
/// invalid surfaces, missing future exercises, or degenerate Rebonato inversion.
pub fn calibrate_bermudan_lmm_base_vol_with_config(
    swaption: &BermudanSwaption,
    market: &MarketContext,
    as_of: Date,
    displacement: f64,
    loading_profile: finstack_quant_valuations_core::instruments::pricing_overrides::LmmLoadingProfile,
) -> Result<f64> {
    market.validate_term_projection(swaption.get_forward_curve_id())?;
    let discount = market.get_discounting(swaption.get_discount_curve_id().as_str())?;
    let structure = BermudanSwaptionLmmPricer::build_lmm_params_checked(
        swaption,
        discount.as_ref(),
        as_of,
        1.0,
        displacement,
        loading_profile,
    )
    .map_err(|error| {
        finstack_quant_core::Error::Validation(format!(
            "LMM structure construction failed for '{}': {error}",
            swaption.id
        ))
    })?;
    calibrate_bermudan_lmm_base_vol_from_structure(swaption, market, as_of, &structure)
}

/// Calibrate the explicit flat LMM loading scale for a Bermudan swaption.
///
/// When `swaption.instrument_pricing_overrides.model_config.lmm_bermudan` is
/// supplied, uses its authored displacement and loading profile directly;
/// otherwise builds the shared structure via `build_lmm_params`.
///
/// # Arguments
///
/// * `swaption` - Bermudan contract whose schedule, exercise dates, curve
///   roles, and volatility-surface identifier define the target.
/// * `market` - Immutable market containing discount/projection curves and the
///   Black-lognormal swaption volatility surface with an explicit expiry clock
///   anchored on `as_of`. The market ATM and exercise must lie inside its grid.
/// * `as_of` - Calibration date used for curve and expiry year fractions;
///   only exercise dates strictly after this date remain eligible.
///
/// # Errors
///
/// Returns an error for invalid schedules, missing curves or surfaces,
/// unsupported LMM contract terms, mis-tagged volatility grids, invalid quotes,
/// a schedule without future exercises, or a degenerate Rebonato map.
/// The pricing engine's single-curve, matching-leg,
/// zero-spread/reset/payment-lag domain applies equally to calibration.
pub fn calibrate_bermudan_lmm_base_vol(
    swaption: &BermudanSwaption,
    market: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    if let Some(lmm_cfg) = swaption
        .instrument_pricing_overrides
        .model_config
        .lmm_bermudan
    {
        return calibrate_bermudan_lmm_base_vol_with_config(
            swaption,
            market,
            as_of,
            lmm_cfg.displacement,
            lmm_cfg.loading_profile,
        );
    }
    market.validate_term_projection(swaption.get_forward_curve_id())?;
    let discount = market.get_discounting(swaption.get_discount_curve_id().as_str())?;
    let structure =
        BermudanSwaptionLmmPricer::build_lmm_params(swaption, discount.as_ref(), as_of, 1.0)
            .map_err(|error| {
                finstack_quant_core::Error::Validation(format!(
                    "LMM structure construction failed for '{}': {error}",
                    swaption.id
                ))
            })?;
    calibrate_bermudan_lmm_base_vol_from_structure(swaption, market, as_of, &structure)
}

fn calibrate_bermudan_lmm_base_vol_from_structure(
    swaption: &BermudanSwaption,
    market: &MarketContext,
    as_of: Date,
    structure: &finstack_quant_models::monte_carlo::process::lmm::LmmParams,
) -> Result<f64> {
    // The shared structure starts at the earliest remaining exercise, so its
    // clock and live forwards are identical to those used by the pricer.
    let expiry = structure.tenors[0];
    let loading_shapes = structure.vol_values.first().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "LMM calibration for '{}' has no loading structure",
            swaption.id
        ))
    })?;
    let slice = CoTerminalSlice {
        tenors: &structure.tenors,
        accrual_factors: &structure.accrual_factors,
        initial_forwards: &structure.initial_forwards,
        displacements: &structure.displacements,
        loading_shapes,
    };
    let factors = rebonato_factors(&slice).ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "LMM calibration for '{}' has a degenerate co-terminal swap",
            swaption.id
        ))
    })?;

    let surface = market.get_surface(swaption.vol_surface_id.as_str())?;
    surface.require_secondary_axis(
        finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
    )?;
    surface.require_quote_type(
        finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
    )?;
    let clock = surface.expiry_clock().ok_or_else(|| {
        finstack_quant_core::Error::Validation(
            "Bermudan LMM calibration requires an explicit surface expiry clock".into(),
        )
    })?;
    if clock.get_reference_date() != as_of {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Bermudan LMM surface reference date {} differs from calibration date {as_of}",
            clock.get_reference_date()
        )));
    }
    let exercise = swaption
        .exercise_schedule
        .effective_dates()
        .into_iter()
        .find(|date| *date > as_of)
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation("Bermudan LMM requires a future exercise".into())
        })?;
    let source_time = clock.expiry_time(exercise)?;
    let quote = finstack_quant_models::volatility::get_surface_vol(
        &surface,
        source_time,
        factors.swap_rate,
    )?;
    // Black premiums depend on total variance. Preserve the market premium
    // when the surface volatility is annualized on a different clock.
    let market_vol = quote * (source_time / expiry).sqrt();
    calibrate_base_vol(&factors, market_vol, expiry)
}

#[cfg(test)]
#[path = "tests/lmm.rs"]
mod tests;

#[cfg(test)]
mod explicit_config_tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor, VolatilityClock};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::Money;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::pricing_overrides::{
        LmmBermudanConfig, LmmLoadingProfile,
    };
    use finstack_quant_valuations_rates::swaption::{BermudanSchedule, BermudanSwaptionParams};

    #[test]
    fn calibrate_bermudan_lmm_honors_explicit_model_config_displacement_and_profile() {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let start = time::macros::date!(2026 - 01 - 01);
        let end = time::macros::date!(2028 - 01 - 01);
        let mut swaption = BermudanSwaption::new(BermudanSwaptionParams {
            id: "LMM-CAL-CFG".into(),
            option_type: OptionType::Call,
            notional: Money::from((10_000_000_i64, Currency::USD)),
            strike: 0.04,
            underlying_start_date: start,
            underlying_maturity: end,
            exercise_schedule: BermudanSchedule::new(vec![start]),
            discount_curve_id: "D".into(),
            forward_curve_id: "D".into(),
            vol_surface_id: "VOL".into(),
        })
        .expect("valid Bermudan");
        swaption.underlying_fixed_leg.frequency = Tenor::annual();
        swaption.underlying_fixed_leg.day_count = DayCount::Act365F;
        swaption.underlying_fixed_leg.business_day_convention = BusinessDayConvention::Unadjusted;
        swaption.underlying_float_leg.frequency = Tenor::annual();
        swaption.underlying_float_leg.day_count = DayCount::Act365F;
        swaption.underlying_float_leg.business_day_convention = BusinessDayConvention::Unadjusted;

        let curve = DiscountCurve::builder("D")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, (-0.04_f64).exp()),
                (2.0, (-0.08_f64).exp()),
                (3.0, (-0.12_f64).exp()),
            ])
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .expect("discount curve");
        let surface = VolSurface::builder("VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiry_clock(
                VolatilityClock::new(as_of, DayCount::Act365F, Default::default())
                    .expect("source clock"),
            )
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[0.01, 0.04, 0.08])
            .row(&[0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20])
            .build()
            .expect("vol surface");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert curve")
            .insert_surface(surface);

        let direct = calibrate_bermudan_lmm_base_vol_with_config(
            &swaption,
            &market,
            as_of,
            0.03,
            LmmLoadingProfile::LinearTwoFactorV1,
        )
        .expect("explicit displacement calibration");
        let zero_disp = calibrate_bermudan_lmm_base_vol_with_config(
            &swaption,
            &market,
            as_of,
            0.0,
            LmmLoadingProfile::LinearTwoFactorV1,
        )
        .expect("zero displacement calibration");
        assert!(
            direct < zero_disp,
            "positive displacement must reduce shifted-lognormal base vol: direct={direct}, zero={zero_disp}"
        );

        let cfg = LmmBermudanConfig {
            displacement: 0.03,
            loading_profile: LmmLoadingProfile::LinearTwoFactorV1,
            train_groups: 200,
            price_groups: 400,
            antithetic: true,
            seed: 42,
            basis_degree: 2,
            min_steps_between_events: 1,
            oos_lsmc: true,
        };
        swaption.instrument_pricing_overrides =
            swaption.instrument_pricing_overrides.with_lmm_bermudan(cfg);
        let via_override =
            calibrate_bermudan_lmm_base_vol(&swaption, &market, as_of).expect("override cal");
        assert!(
            (via_override - direct).abs() < 1e-15,
            "model_config.lmm_bermudan must route through calibrate_bermudan_lmm_base_vol_with_config"
        );
    }
}
