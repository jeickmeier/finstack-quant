//! Convertible pricing pipeline and public pricing helpers.

use finstack_quant_core::InputError;
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::PriceId;
use finstack_quant_core::{Error, Result};

use crate::convertible::{
    ConvertibleBond, ConvertibleGreeks, market_inputs::resolve_dividend_yield,
};
use crate::{ConversionEvent, ConversionPolicy};
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_valuations_core::instruments::{GreekBumps, Instrument};
use finstack_quant_valuations_core::metrics::{
    bump_discount_curve_parallel, bump_surface_vol_absolute, min_grid_vol, replace_scalar_value,
};

use super::credit_tree::{CreditTreeEngine, CreditTreeMarketInputs, terminal_payoff};
use super::valuator::ConvertibleBondValuator;
use finstack_quant_valuations_core::pricer::ModelKey;

/// Credit model of the convertible lattice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConvertibleModel {
    /// Jump-to-default equity lattice with recovery of principal
    /// ([`ModelKey::Tree`]).
    DefaultableEquity,
    /// Tsiveriotis-Fernandes split cash/equity discounting
    /// ([`ModelKey::TsiveriotisFernandes`]).
    TsiveriotisFernandes,
    /// One constant spread on the cash part of the claim, the convertible's OAS.
    /// It uses the Tsiveriotis-Fernandes lattice and reads no hazard curve or
    /// recovery. The OAS metric prices with it; no pricing model selects it.
    FlatSpread {
        /// Spread as a decimal on `compounding`.
        spread: f64,
        /// Compounding of the spread, added to the risk-free rate on that basis.
        compounding: Compounding,
        /// Settlement date of the quote, from which the spread applies.
        from: Date,
    },
}

impl ConvertibleModel {
    /// Resolve the lattice from the pricing model a valuation selected.
    ///
    /// `None` is a valuation outside the pricer registry, which prices with
    /// the instrument's default model.
    pub(crate) fn from_model_key(model: Option<ModelKey>) -> Result<Self> {
        match model {
            None | Some(ModelKey::Tree) => Ok(Self::DefaultableEquity),
            Some(ModelKey::TsiveriotisFernandes) => Ok(Self::TsiveriotisFernandes),
            Some(other) => Err(Error::Validation(format!(
                "convertible bonds price with the tree or tsiveriotis_fernandes model, got {other}"
            ))),
        }
    }

    /// Issuer hazard curve the model reads, if any.
    pub(super) fn hazard(
        self,
        bond: &ConvertibleBond,
        market: &MarketContext,
    ) -> Result<Option<std::sync::Arc<HazardCurve>>> {
        match self {
            Self::FlatSpread { .. } => Ok(None),
            Self::DefaultableEquity | Self::TsiveriotisFernandes => bond
                .credit_curve_id
                .as_ref()
                .map(|id| market.get_hazard(id.as_str()))
                .transpose(),
        }
    }

    /// Credit discount of promised cash from `end` to `start`: survival on the
    /// defaultable-equity lattice, `survival^(1 - recovery)` under
    /// Tsiveriotis-Fernandes, and the constant spread under a flat one.
    ///
    /// A periodic spread is added to the risk-free rate between the two dates,
    /// so `risk_free` sets its continuous equivalent.
    pub(super) fn credit_discount(
        self,
        risk_free: &dyn Discounting,
        hazard: Option<&HazardCurve>,
        recovery_rate: f64,
        start: Date,
        end: Date,
    ) -> Result<f64> {
        Ok(match self {
            Self::DefaultableEquity => (-interval_hazard(hazard, start, end)?).exp(),
            Self::TsiveriotisFernandes => {
                (-(1.0 - recovery_rate) * interval_hazard(hazard, start, end)?).exp()
            }
            Self::FlatSpread {
                spread,
                compounding,
                from,
            } => {
                let (start, end) = (start.max(from), end.max(from));
                let years = (end - start).whole_days() as f64 / 365.0;
                if years == 0.0 {
                    return Ok(1.0);
                }
                let rate = -risk_free.df_between_dates(start, end)?.ln() / years;
                (-compounding.continuous_spread_shift(rate, spread)? * years).exp()
            }
        })
    }
}

/// Compute the conversion value for any conversion policy given the spot price.
///
/// This standalone function handles all `ConversionPolicy` variants, including
/// `MandatoryVariable` with its three-regime variable delivery ratio. Used by both
/// the tree terminal/interior nodes and the at-maturity early-exit path.
///
/// For standard policies: `conversion_ratio * spot` using dilution events
/// effective on or before `as_of`.
/// For `MandatoryVariable`:
///   - `spot <= lower_price`: `(face / lower_price) * spot` (max shares, loss)
///   - `lower < spot <= upper`: `face` (variable ratio delivers par)
///   - `spot > upper_price`: `(face / upper_price) * spot` (min shares, capped)
///
/// This is the **instantaneous** conversion value at `as_of`:
/// realized anti-dilution events dated after `as_of` are excluded.
pub(crate) fn compute_conversion_value_as_of(
    bond: &ConvertibleBond,
    spot: f64,
    as_of: Date,
) -> Result<f64> {
    compute_conversion_value_inner(bond, spot, Some(as_of))
}

#[cfg(test)]
pub(crate) fn compute_conversion_value(bond: &ConvertibleBond, spot: f64) -> Result<f64> {
    compute_conversion_value_inner(bond, spot, None)
}

fn compute_conversion_value_inner(
    bond: &ConvertibleBond,
    spot: f64,
    as_of: Option<Date>,
) -> Result<f64> {
    match &bond.conversion.policy {
        ConversionPolicy::MandatoryVariable {
            upper_conversion_price,
            lower_conversion_price,
            ..
        } => {
            validate_mandatory_variable_bounds(*lower_conversion_price, *upper_conversion_price)?;
            Ok(mandatory_variable_value(
                bond.notional.amount(),
                *lower_conversion_price,
                *upper_conversion_price,
                spot,
            ))
        }
        _ => {
            let conversion_ratio = match as_of {
                Some(cutoff) => bond.effective_conversion_ratio_as_of(cutoff),
                None => bond.effective_conversion_ratio(),
            }
            .ok_or(Error::Input(InputError::NotFound {
                id: "conversion_ratio_or_price".to_string(),
            }))?;
            Ok(spot * conversion_ratio)
        }
    }
}

/// Reject non-positive or inverted mandatory-variable conversion prices.
///
/// Without the inversion guard the three-regime payoff of
/// [`mandatory_variable_value`] collapses degenerately (no
/// `lower < spot <= upper` regime can fire) and produces NaN-adjacent values
/// that propagate silently into PV. Data-entry inversion at trade capture is
/// the most likely source.
///
/// # Errors
///
/// Returns a validation error when either price is not positive or
/// `lower > upper`.
pub(super) fn validate_mandatory_variable_bounds(lower: f64, upper: f64) -> Result<()> {
    if lower <= 0.0 || upper <= 0.0 {
        return Err(Error::Validation(format!(
            "Conversion prices must be positive: lower={}, upper={}",
            lower, upper
        )));
    }
    if lower > upper {
        return Err(Error::Validation(format!(
            "MandatoryVariable conversion bounds inverted: lower={lower} \
             must be <= upper={upper}"
        )));
    }
    Ok(())
}

/// Mandatory-variable conversion value of `face` at `spot`: maximum shares
/// `face / lower` below `lower`, par between the bounds, minimum shares
/// `face / upper` above `upper`.
pub(super) fn mandatory_variable_value(face: f64, lower: f64, upper: f64, spot: f64) -> f64 {
    if spot <= lower {
        (face / lower) * spot
    } else if spot <= upper {
        face
    } else {
        (face / upper) * spot
    }
}

/// Integrated hazard from `start` to `end`, or zero without a hazard curve.
///
/// # Errors
///
/// Propagates errors when the curve cannot evaluate the interval.
pub(super) fn interval_hazard(hazard: Option<&HazardCurve>, start: Date, end: Date) -> Result<f64> {
    hazard.map_or(Ok(0.0), |curve| {
        curve.integrated_hazard_between_dates(start, end)
    })
}

/// Default minimum lattice step count when
/// `instrument_pricing_overrides.model_config.tree_steps` is unset.
pub const DEFAULT_CONVERTIBLE_TREE_STEPS: usize = 200;

/// Minimum lattice step count for `bond`: `model_config.tree_steps`, else
/// [`DEFAULT_CONVERTIBLE_TREE_STEPS`].
pub(crate) fn tree_steps(bond: &ConvertibleBond) -> Result<usize> {
    let steps = bond
        .instrument_pricing_overrides
        .model_config
        .tree_steps
        .unwrap_or(DEFAULT_CONVERTIBLE_TREE_STEPS);
    if steps == 0 {
        return Err(Error::Validation(
            "instrument_pricing_overrides.model_config.tree_steps must be at least 1 for a \
             convertible tree"
                .to_string(),
        ));
    }
    Ok(steps)
}

/// Active volatility source resolved during pricing so Vega shocks the exact
/// designated source (scalar override, market scalar, or native Black surface
/// grid with variance-clock bridge reapplied on each trial; Rec 02 §1, Rec 03 §7).
#[derive(Debug, Clone, Copy)]
pub(super) enum ActiveVolSource {
    /// Explicit scalar override on `instrument_pricing_overrides.market_quotes.implied_volatility`.
    Override(f64),
    /// Unitless flat market scalar stored under `bond.vol_surface_id`.
    Scalar(f64),
    /// Observed Black strike volatility surface under `bond.vol_surface_id`.
    Surface,
}

/// Prepare all necessary inputs for pricing and greeks calculation: the
/// cashflow schedule and the equity market state.
///
/// Uses **Act/365F** for all process/option time calculations (time_to_maturity,
/// drift estimation, lattice steps). When the volatility surface declares an
/// `expiry_clock`, the surface is sampled on its source clock and bridged to
/// the ACT/365F lattice clock via `σ_tree = σ_source * sqrt(T_source / T_tree)`
/// (Rec 02 §1).
pub(super) fn prepare_for_pricing(
    bond: &ConvertibleBond,
    ctx: &MarketContext,
    as_of: Date,
) -> Result<PricingInputs> {
    prepare_for_pricing_with_vol_override(bond, ctx, as_of, None)
}

/// Prepare pricing inputs, optionally supplying an explicit tree volatility
/// directly (used by implied-volatility inversion where no market volatility
/// quote is required; Rec 03 §4).
pub(super) fn prepare_for_pricing_with_vol_override(
    bond: &ConvertibleBond,
    ctx: &MarketContext,
    as_of: Date,
    explicit_vol: Option<f64>,
) -> Result<PricingInputs> {
    let cashflow_schedule = build_convertible_schedule(bond, ctx, as_of)?;

    // Get spot price, preserving the original scalar variant for type-safe bumping
    let spot_scalar = ctx.get_price(&bond.spot_id)?.clone();
    let spot = bond.spot_value(&spot_scalar)?;

    // Use Act/365F for process time (tree steps, curve DF queries).
    // This is standard for equity option models and ensures consistency with
    // discount curve time axis (which defaults to Act/365F).
    let process_day_count = DayCount::Act365F;
    let time_to_maturity = process_day_count.year_fraction(
        as_of,
        bond.maturity,
        finstack_quant_core::dates::DayCountContext::default(),
    )?;

    let (volatility, vol_source) = if let Some(vol) = explicit_vol {
        let vol = validate_convertible_sigma(vol)?;
        (vol, ActiveVolSource::Override(vol))
    } else if let Some(vol) = bond
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility
    {
        let vol = validate_convertible_sigma(vol)?;
        (vol, ActiveVolSource::Override(vol))
    } else {
        let ratio = bond
            .effective_conversion_ratio_as_of(as_of)
            .ok_or_else(|| {
                Error::Validation("convertible volatility requires a valid conversion ratio".into())
            })?;
        let strike = bond.notional.amount() / ratio;
        resolve_volatility(
            ctx,
            bond.vol_surface_id.as_str(),
            as_of,
            bond.maturity,
            time_to_maturity,
            strike,
        )?
    };

    let dividend_yield = resolve_dividend_yield(ctx, bond)?;

    Ok(PricingInputs {
        cashflow_schedule,
        spot,
        volatility,
        vol_source,
        dividend_yield,
        time_to_maturity,
        spot_id: bond.spot_id.clone(),
        spot_scalar,
    })
}

fn validate_convertible_sigma(sigma: f64) -> Result<f64> {
    if sigma.is_finite() && sigma >= 0.0 {
        Ok(sigma)
    } else {
        Err(Error::Validation(format!(
            "convertible volatility must be finite and non-negative, got {sigma}"
        )))
    }
}

/// Resolve the equity volatility at the contractual conversion strike and
/// bridge terminal total variance from the surface's source clock to the
/// ACT/365F lattice clock (Rec 02 §1, Decision #19A strict `get_surface_vol`).
///
/// `vol_surface_id` names either a unitless scalar holding a flat ACT/365F
/// volatility or a Black-lognormal strike volatility surface. When the surface
/// declares an `expiry_clock`, its reference date must equal `as_of`, the
/// surface is queried at `T_source = clock.expiry_time(maturity)`, and the
/// lattice volatility is bridged by `σ_tree = σ_source * sqrt(T_source / T_tree)`.
fn resolve_volatility(
    ctx: &MarketContext,
    vol_surface_id: &str,
    as_of: Date,
    maturity: Date,
    time_to_maturity: f64,
    strike: f64,
) -> Result<(f64, ActiveVolSource)> {
    match ctx.get_price(vol_surface_id) {
        Ok(scalar) => {
            let val = scalar.get_unitless().ok_or_else(|| {
                Error::Validation(format!(
                    "ConvertibleBond vol_surface_id '{vol_surface_id}' scalar must be unitless"
                ))
            })?;
            let val = validate_convertible_sigma(val)?;
            return Ok((val, ActiveVolSource::Scalar(val)));
        }
        Err(Error::Input(InputError::NotFound { .. })) => {}
        Err(err) => return Err(err),
    }
    let surface = ctx.get_surface(vol_surface_id)?;
    surface.require_quote_type(VolQuoteType::BlackLognormal)?;
    surface.require_secondary_axis(VolSurfaceAxis::Strike)?;
    let (query_t, clock_bridge) = if let Some(clock) = surface.expiry_clock() {
        if clock.get_reference_date() != as_of {
            return Err(Error::Validation(format!(
                "volatility surface '{vol_surface_id}' expiry_clock reference_date {} does not match valuation as_of {as_of}",
                clock.get_reference_date(),
            )));
        }
        if !time_to_maturity.is_finite() || time_to_maturity <= 0.0 {
            return Err(Error::Validation(format!(
                "convertible model time must be finite and positive for variance bridge, got {time_to_maturity}"
            )));
        }
        let t_source = clock.expiry_time(maturity)?;
        if !t_source.is_finite() || t_source <= 0.0 {
            return Err(Error::Validation(format!(
                "volatility surface '{vol_surface_id}' expiry_clock mapped {as_of} -> {maturity} to non-positive time {t_source}"
            )));
        }
        (t_source, Some(t_source))
    } else {
        (time_to_maturity, None)
    };
    let sigma_source = validate_convertible_sigma(
        finstack_quant_models::volatility::get_surface_vol(&surface, query_t, strike)?,
    )?;
    let sigma_tree = match clock_bridge {
        Some(t_source) if sigma_source != 0.0 && !t_source.total_cmp(&time_to_maturity).is_eq() => {
            validate_convertible_sigma(sigma_source * (t_source.sqrt() / time_to_maturity.sqrt()))?
        }
        _ => sigma_source,
    };
    Ok((sigma_tree, ActiveVolSource::Surface))
}

/// Aggregated data required for tree pricing
pub(super) struct PricingInputs {
    pub(super) cashflow_schedule: CashFlowSchedule,
    spot: f64,
    pub(super) volatility: f64,
    pub(super) vol_source: ActiveVolSource,
    pub(super) dividend_yield: f64,
    pub(super) time_to_maturity: f64,
    /// Market identifier of the equity spot, for Greek bumping.
    spot_id: PriceId,
    /// Original spot scalar from market context, preserved for type-safe bumping.
    spot_scalar: MarketScalar,
}

impl PricingInputs {
    /// `market` with the bond's share price at `spot`, keeping its scalar variant.
    pub(super) fn market_at_spot(
        &self,
        market: &MarketContext,
        spot: f64,
    ) -> Result<MarketContext> {
        let scalar = if let Some(money) = self.spot_scalar.get_price() {
            MarketScalar::price(Money::from_model_value(spot, money.currency())?)
        } else {
            MarketScalar::unitless(spot)?
        };
        Ok(market.clone().insert_price(self.spot_id.as_str(), scalar))
    }
}

/// Prices at either side of a central-difference bump of the share price.
pub(super) struct SpotBumpPrices {
    /// Bump width in share price, half the distance between the two prices.
    spot_bump: f64,
    /// Center value aligned on the same lattice grid as `price_up` and `price_down`.
    price_center: f64,
    /// Value with the share price up by the bump.
    price_up: f64,
    /// Value with the share price down by the bump.
    price_down: f64,
}

impl SpotBumpPrices {
    /// Central-difference delta: `(P(S+h) - P(S-h)) / (2h)`.
    pub(super) fn delta(&self) -> f64 {
        (self.price_up - self.price_down) / (2.0 * self.spot_bump)
    }

    /// Central-difference gamma: `(P(S+h) - 2*P(S) + P(S-h)) / h^2`.
    pub(super) fn gamma(&self) -> f64 {
        (self.price_up - 2.0 * self.price_center + self.price_down)
            / (self.spot_bump * self.spot_bump)
    }
}

/// Evaluate a Lagrange interpolating polynomial over `(xs, ys)` at `x`.
fn lagrange_eval(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    let mut result = 0.0;
    for i in 0..xs.len() {
        let mut term = ys[i];
        let xi = xs[i];
        for (j, &xj) in xs.iter().enumerate() {
            if i != j {
                term *= (x - xj) / (xi - xj);
            }
        }
        result += term;
    }
    result
}

/// Evaluate `target` on a strictly ascending step-0 spot profile `(spots, values)`
/// centered at index `center` using a local 5-point Lagrange polynomial in spot `S`.
///
/// Interpolating in `S` (rather than `ln S`) reproduces linear equity conversion
/// payoffs `ratio * S` and constant bond floors exactly to machine precision.
fn eval_spot_profile(spots: &[f64], values: &[f64], center: usize, target: f64) -> f64 {
    if spots.len() >= 5 && target >= spots[center - 1] && target <= spots[center + 1] {
        return lagrange_eval(
            &spots[center - 2..=center + 2],
            &values[center - 2..=center + 2],
            target,
        );
    }
    let k = spots.len().min(5);
    let idx = spots.partition_point(|&s| s < target).saturating_sub(1);
    let lo = idx.saturating_sub(k / 2).min(spots.len() - k);
    lagrange_eval(&spots[lo..lo + k], &values[lo..lo + k], target)
}

/// Maximum extra half-width for a widened common-grid TF spot profile.
const MAX_TF_PROFILE_HALF_WIDTH: usize = 64;

/// Reprice `bond` either side of a relative bump of share price `spot`, or
/// `None` when the share price is zero and has no relative bump.
///
/// Under `ModelKey::TsiveriotisFernandes` on a live stochastic lattice without
/// a spot-barrier jump (`PriceTrigger`), evaluates `(S - h, S, S + h)` on a
/// single widened common-grid CRR lattice at step 0 (`price_spot_profile`) so
/// all three points share the exact same interior lattice and free early-exercise
/// boundary, eliminating O(1) lattice-phase second-derivative noise in TF gamma
/// (Rec 03 / Rec 17).
pub(super) fn spot_bump_prices(
    bond: &ConvertibleBond,
    market: &MarketContext,
    inputs: &PricingInputs,
    spot: f64,
    bump_fraction: f64,
    as_of: Date,
    model: ConvertibleModel,
) -> Result<Option<SpotBumpPrices>> {
    let spot_bump = bump_fraction * spot;
    if spot_bump <= 0.0 || !spot_bump.is_finite() {
        return Ok(None);
    }
    if !(0.0..1.0).contains(&bump_fraction) {
        return Err(Error::Validation(format!(
            "convertible relative spot bump must lie strictly in (0, 1), got {bump_fraction}"
        )));
    }
    if matches!(model, ConvertibleModel::TsiveriotisFernandes)
        && inputs.time_to_maturity > 0.0
        && inputs.volatility > 0.0
        && resolved_value(bond, market, as_of, model)?.is_none()
        && !matches!(
            bond.conversion.policy,
            ConversionPolicy::UponEvent(ConversionEvent::PriceTrigger(_))
        )
    {
        let steps = tree_steps(bond)?;
        let valuator = ConvertibleBondValuator::new(bond, inputs, steps, as_of, market, model)?;
        let aligned_steps = valuator.rf_step_dfs.len();
        let dt = inputs.time_to_maturity / aligned_steps as f64;
        let log_u = inputs.volatility * dt.sqrt();
        if log_u > 0.0 && log_u.is_finite() {
            let half_span = (1.0 + bump_fraction)
                .ln()
                .abs()
                .max((1.0 - bump_fraction).ln().abs());
            let extra_half_width = ((half_span / (2.0 * log_u)).ceil() as usize + 1).max(2);
            if extra_half_width <= MAX_TF_PROFILE_HALF_WIDTH {
                let (spots, values) = CreditTreeEngine {
                    valuator: &valuator,
                    steps: aligned_steps,
                    time_to_maturity: inputs.time_to_maturity,
                    model,
                }
                .price_spot_profile(
                    CreditTreeMarketInputs {
                        spot,
                        volatility: inputs.volatility,
                        dividend_yield: inputs.dividend_yield,
                    },
                    extra_half_width,
                )?;
                let center = extra_half_width;
                let price_center = values[center];
                let price_up = eval_spot_profile(&spots, &values, center, spot + spot_bump);
                let price_down = eval_spot_profile(&spots, &values, center, spot - spot_bump);
                return Ok(Some(SpotBumpPrices {
                    spot_bump,
                    price_center,
                    price_up,
                    price_down,
                }));
            }
        }
    }
    let price_center = price_convertible_bond_with_model(bond, market, as_of, model)?.amount();
    let market_up = inputs.market_at_spot(market, spot + spot_bump)?;
    let market_down = inputs.market_at_spot(market, spot - spot_bump)?;
    Ok(Some(SpotBumpPrices {
        spot_bump,
        price_center,
        price_up: price_convertible_bond_with_model(bond, &market_up, as_of, model)?.amount(),
        price_down: price_convertible_bond_with_model(bond, &market_down, as_of, model)?.amount(),
    }))
}

/// Present-value factors of one unit of cash and of one unit of recoverable
/// principal paid at a future date, under the selected credit model.
struct CashFactors {
    /// Risk-free discount factor to the payment date.
    df: f64,
    /// Credit weight of promised cash: survival on the defaultable-equity
    /// lattice, the spread factor on the others. The value today of one unit of
    /// promised cash is `df * credit`.
    credit: f64,
    /// Extra value today per unit of principal from recovery on default; zero
    /// where recovery is inside the spread.
    recovery: f64,
}

/// Discount one unit of cash from `date` to `as_of` under `model`.
///
/// The defaultable-equity model weights the payment by survival and pays
/// recovery on default. The others discount it at the credit spread, with no
/// separate recovery leg; see [`ConvertibleModel::credit_discount`].
fn cash_factors(
    model: ConvertibleModel,
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    date: Date,
) -> Result<CashFactors> {
    let risk_free = market.get_discount(bond.discount_curve_id.as_str())?;
    let df = risk_free.df_between_dates(as_of, date)?;
    let hazard = model.hazard(bond, market)?;
    let recovery_rate = bond.recovery_rate.unwrap_or(0.0);
    let credit = model.credit_discount(
        risk_free.as_ref(),
        hazard.as_deref(),
        recovery_rate,
        as_of,
        date,
    )?;
    let recovery = if model == ConvertibleModel::DefaultableEquity {
        crate::rates_credit::recovery_pv(
            df.ln(),
            interval_hazard(hazard.as_deref(), as_of, date)?,
            1.0,
            recovery_rate,
        )?
    } else {
        0.0
    };
    Ok(CashFactors {
        df,
        credit,
        recovery,
    })
}

/// Resolve an already-exercised contract without recreating its debt or options.
fn resolved_value(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
) -> Result<Option<Money>> {
    if let Some(claim) = bond.settlement_claim(as_of)? {
        if as_of >= claim.delivery_date {
            return Ok(Some(Money::new(0.0, bond.notional.currency())?));
        }
        // Pending fixed cash has its own contractual principal; the extinguished
        // bond notional must never be recovered again.
        let factors = cash_factors(model, bond, market, as_of, claim.delivery_date)?;
        let shares_value = if claim.shares > 0.0 {
            let spot = bond.spot_value(market.get_price(&bond.spot_id)?)?;
            let tau =
                DayCount::Act365F.year_fraction(as_of, claim.delivery_date, Default::default())?;
            claim.shares * spot * (-resolve_dividend_yield(market, bond)? * tau).exp()
        } else {
            0.0
        };
        return Ok(Some(Money::from_model_value(
            shares_value
                + claim.cash.amount() * factors.df * factors.credit
                + claim.recovery_basis.amount() * factors.recovery,
            bond.notional.currency(),
        )?));
    }
    let end = mandatory_conversion_date(&bond.conversion.policy).unwrap_or(bond.maturity);
    if as_of <= end {
        return Ok(None);
    }
    Ok(Some(Money::from_model_value(
        pending_cash_value(bond, market, as_of, as_of, model)?,
        bond.notional.currency(),
    )?))
}

/// Entitlement belongs to the holder at the earlier of cash payment and the
/// economic event. A composite coupon has one owner, even when the physical
/// settlement cannot carry a single accrual interval.
pub(crate) fn entitlement_dates(schedule: &CashFlowSchedule) -> Result<Vec<Date>> {
    let parents = &schedule.get_meta().coupon_calculations;
    let indices = schedule.get_coupon_parent_indices()?;
    schedule
        .get_flows()
        .iter()
        .zip(indices)
        .map(|(flow, index)| {
            let earned = if flow.get_kind().is_principal_like() {
                flow.get_balance_date()
            } else if flow.get_kind().is_coupon() {
                let accrual = index
                    .map(|i| &parents[i].accrual)
                    .or_else(|| flow.get_accrual().as_ref())
                    .ok_or_else(|| {
                        Error::Validation(
                            "convertible coupon is missing its original accrual".into(),
                        )
                    })?;
                Some(accrual.get_coupon_period().unwrap_or(accrual).get_end())
            } else {
                None
            };
            Ok(earned.map_or(flow.get_date(), |date| date.min(flow.get_date())))
        })
        .collect()
}

/// Whether `flow` is the redemption that a conversion at maturity replaces.
pub(crate) fn is_final_redemption(flow: &CashFlow, maturity: Date) -> bool {
    flow.get_kind().is_principal_like()
        && flow.get_kind().is_cash_settlement()
        && flow.get_amount().amount() > 0.0
        && flow
            .get_balance_date()
            .is_some_and(|balance| balance >= maturity)
}

/// Whether `flow` is cash the holder keeps after converting on `exercise`.
pub(crate) fn survives_conversion(
    flow: &CashFlow,
    entitlement: Date,
    exercise: Date,
    maturity: Date,
) -> bool {
    flow.get_kind().is_cash_settlement()
        && !is_final_redemption(flow, maturity)
        && entitlement <= exercise
}

/// Value at the original cut of cash still unpaid after mandatory delivery
/// or maturity. A conversion leaves only principal already due before it.
fn pending_cash_value(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    paid_through: Date,
    model: ConvertibleModel,
) -> Result<f64> {
    let mandatory_date = mandatory_conversion_date(&bond.conversion.policy);
    let ended = mandatory_date.unwrap_or(bond.maturity);
    let schedule = build_convertible_schedule(bond, market, as_of)?;
    let mut value = 0.0;
    for (cf, entitlement) in schedule
        .get_flows()
        .iter()
        .zip(entitlement_dates(&schedule)?)
        .filter(|(cf, _)| cf.get_date() > paid_through && cf.get_kind().is_cash_settlement())
    {
        let pending_redemption = mandatory_date.is_none() && cf.get_kind().is_principal_like();
        if survives_conversion(cf, entitlement, ended, bond.maturity) || pending_redemption {
            let factors = cash_factors(model, bond, market, as_of, cf.get_date())?;
            let recovery = if pending_redemption {
                factors.recovery
            } else {
                0.0
            };
            value += cf.get_amount().amount() * (factors.df * factors.credit + recovery);
        }
    }
    Ok(value)
}

/// Principal the holder recovers on, in bond currency, if the issuer
/// defaulted immediately at `as_of`, before recovery is applied.
///
/// It is the claim the defaultable-equity lattice pays `recovery_rate` of on
/// default, after the events dated `as_of`:
/// - a recorded exercise awaiting delivery: its `recovery_basis`; zero once
///   delivered;
/// - a contract past maturity: its pending principal redemptions; zero from
///   a mandatory conversion date, whose remaining cash carries no recovery;
/// - otherwise the outstanding principal, including capitalized PIK and net of
///   prior amortization.
pub(crate) fn recoverable_principal(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    if let Some(claim) = bond.settlement_claim(as_of)? {
        return Ok(if as_of >= claim.delivery_date {
            0.0
        } else {
            claim.recovery_basis.amount()
        });
    }
    if as_of < bond.issue_date {
        return Ok(0.0);
    }
    if mandatory_conversion_date(&bond.conversion.policy).is_some_and(|date| date <= as_of) {
        return Ok(0.0);
    }
    let schedule = build_convertible_schedule(bond, market, as_of)?;
    if as_of > bond.maturity {
        return Ok(schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_date() > as_of && cf.get_kind().is_principal_like())
            .map(|cf| cf.get_amount().amount())
            .sum());
    }
    Ok(schedule.outstanding_at_dates(&[as_of])?[0]
        .amount()
        .max(0.0))
}

pub(crate) fn mandatory_conversion_date(policy: &ConversionPolicy) -> Option<Date> {
    match policy {
        ConversionPolicy::MandatoryOn(date) => Some(*date),
        ConversionPolicy::MandatoryVariable {
            conversion_date, ..
        } => Some(*conversion_date),
        _ => None,
    }
}

pub(super) fn is_mandatory_policy(policy: &ConversionPolicy) -> bool {
    mandatory_conversion_date(policy).is_some()
}

/// Internal pricing function that reuses pre-computed `PricingInputs`.
///
/// Avoids redundant `prepare_for_pricing` when the caller already has the inputs
/// (e.g., `calculate_convertible_greeks` for the base price).
fn price_convertible_bond_with_inputs_raw(
    bond: &ConvertibleBond,
    market_context: &MarketContext,
    inputs: &PricingInputs,
    as_of: Date,
    model: ConvertibleModel,
    exercise_today: bool,
) -> Result<f64> {
    if let Some(value) = resolved_value(bond, market_context, as_of, model)? {
        return Ok(value.amount());
    }

    if inputs.time_to_maturity <= 0.0 {
        // Holder view: a flow paid on `as_of` has settled (period cash counts
        // it), so only flows paid after it, such as a redemption rolled to the
        // next business day, keep their maturity payoff.
        let mut maturity_coupon = 0.0;
        let mut redemption_pv = 0.0;
        let mut principal = 0.0;
        for cf in inputs
            .cashflow_schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_date() > as_of && cf.get_kind().is_cash_settlement())
        {
            let factors = cash_factors(model, bond, market_context, as_of, cf.get_date())?;
            if cf.get_kind().is_principal_like() {
                principal += cf.get_amount().amount();
                redemption_pv +=
                    cf.get_amount().amount() * (factors.df * factors.credit + factors.recovery);
            } else {
                maturity_coupon += cf.get_amount().amount() * factors.df * factors.credit;
            }
        }
        let redemption_value = bond
            .call_put
            .iter()
            .flat_map(|schedule| &schedule.puts)
            .filter(|put| put.start <= as_of && as_of <= put.end)
            .map(|put| principal * put.price_pct_of_par / 100.0)
            .fold(redemption_pv, f64::max);
        let conversion_value = compute_conversion_value_as_of(bond, inputs.spot, as_of)?
            * principal
            / bond.notional.amount();

        let is_mandatory = is_mandatory_policy(&bond.conversion.policy);
        let can_convert = match &bond.conversion.policy {
            ConversionPolicy::Voluntary => true,
            ConversionPolicy::MandatoryOn(date) => *date == bond.maturity,
            ConversionPolicy::MandatoryVariable {
                conversion_date, ..
            } => *conversion_date == bond.maturity,
            ConversionPolicy::Window { start, end } => {
                *start <= bond.maturity && bond.maturity <= *end
            }
            ConversionPolicy::UponEvent(ConversionEvent::PriceTrigger(trigger)) => {
                let conversion_price = bond
                    .effective_conversion_ratio_as_of(as_of)
                    .filter(|ratio| *ratio > 0.0)
                    .map_or(0.0, |ratio| bond.notional.amount() / ratio);
                inputs.spot >= trigger.level(conversion_price)
            }
            ConversionPolicy::UponEvent(
                ConversionEvent::QualifiedIpo | ConversionEvent::ChangeOfControl,
            ) => false,
        };
        let (payoff, _) = terminal_payoff(
            conversion_value,
            redemption_value,
            maturity_coupon,
            can_convert,
            is_mandatory,
            0.0,
        );

        return Ok(payoff);
    }

    let steps = tree_steps(bond)?;

    let mut valuator =
        ConvertibleBondValuator::new(bond, inputs, steps, as_of, market_context, model)?;
    valuator.exercise_today = exercise_today;

    let lattice_inputs = CreditTreeMarketInputs {
        spot: inputs.spot,
        volatility: inputs.volatility,
        dividend_yield: inputs.dividend_yield,
    };
    let (pv_amount, _) = CreditTreeEngine {
        valuator: &valuator,
        steps: valuator.rf_step_dfs.len(),
        time_to_maturity: inputs.time_to_maturity,
        model,
    }
    .price(lattice_inputs)?;

    finstack_quant_models::capture::update_tree(|tree| {
        tree.currency = Some(bond.notional.currency().to_string());
        tree.quantity = Some(1.0);
        tree.basis = Some("total convertible value including coupons".into());
    });
    Ok(pv_amount)
}

fn price_convertible_bond_with_inputs(
    bond: &ConvertibleBond,
    market_context: &MarketContext,
    inputs: &PricingInputs,
    as_of: Date,
    model: ConvertibleModel,
    exercise_today: bool,
) -> Result<Money> {
    let pv_amount = price_convertible_bond_with_inputs_raw(
        bond,
        market_context,
        inputs,
        as_of,
        model,
        exercise_today,
    )?;
    Money::from_model_value(pv_amount, bond.notional.currency())
}

/// Compute the exact CRR domain lower volatility bound `max_i |b_i| / sqrt(h_i)`
/// on the aligned convertible lattice without requiring a market volatility quote
/// (Rec 03 §4).
///
/// Under `DefaultableEquity`, `b_i = -log D_i + H_i - q h_i`.
/// Under `TsiveriotisFernandes` and `FlatSpread`, `b_i = -log D_i - q h_i`.
pub(crate) fn crr_domain_lower_bound(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
) -> Result<f64> {
    bond.validate_for_pricing()?;
    let steps = tree_steps(bond)?;
    if as_of >= bond.maturity {
        return Err(Error::Validation(format!(
            "Convertible '{}': CRR domain lower bound is undefined on or after maturity ({})",
            bond.id, bond.maturity
        )));
    }
    let inputs = prepare_for_pricing_with_vol_override(bond, market, as_of, Some(0.0))?;
    let valuator = ConvertibleBondValuator::new(bond, &inputs, steps, as_of, market, model)?;
    let aligned_steps = valuator.rf_step_dfs.len();
    let dt = inputs.time_to_maturity / aligned_steps as f64;
    let sqrt_dt = dt.sqrt();
    if !sqrt_dt.is_finite() || sqrt_dt <= 0.0 {
        return Err(Error::Validation(format!(
            "Convertible '{}': invalid lattice step length {dt}",
            bond.id
        )));
    }
    let mut min_vol = 0.0_f64;
    for (&df, &survival) in valuator.rf_step_dfs.iter().zip(&valuator.survival_factors) {
        if df <= 0.0 || !df.is_finite() {
            return Err(Error::Validation(format!(
                "convertible tree requires positive per-step risk-free discount factors, got {df}"
            )));
        }
        let mut b = -df.ln() - inputs.dividend_yield * dt;
        if matches!(model, ConvertibleModel::DefaultableEquity) {
            b -= survival.ln();
        }
        let bound = b.abs() / sqrt_dt;
        if !bound.is_finite() {
            return Err(Error::Validation(format!(
                "Convertible '{}': non-finite CRR domain bound on lattice step",
                bond.id
            )));
        }
        min_vol = min_vol.max(bound);
    }
    Ok(min_vol)
}

/// Compute the maximum additive annual hazard intensity shift that keeps every
/// step of the aligned convertible lattice inside the CRR support domain
/// `|b_i| < sigma * sqrt(h_i)` (Rec 03 §5).
///
/// Under `TsiveriotisFernandes`, hazard intensity does not enter the stock
/// drift `b_i`, so this returns `Ok(f64::INFINITY)`.
pub(crate) fn crr_max_hazard_shift(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
) -> Result<f64> {
    if !matches!(model, ConvertibleModel::DefaultableEquity) {
        return Ok(f64::INFINITY);
    }
    bond.validate_for_pricing()?;
    let steps = tree_steps(bond)?;
    if as_of >= bond.maturity {
        return Err(Error::Validation(format!(
            "Convertible '{}': CRR hazard domain bound is undefined on or after maturity ({})",
            bond.id, bond.maturity
        )));
    }
    let inputs = prepare_for_pricing(bond, market, as_of)?;
    if inputs.volatility == 0.0 {
        return Ok(f64::INFINITY);
    }
    let valuator = ConvertibleBondValuator::new(bond, &inputs, steps, as_of, market, model)?;
    let aligned_steps = valuator.rf_step_dfs.len();
    let dt = inputs.time_to_maturity / aligned_steps as f64;
    let sqrt_dt = dt.sqrt();
    if !sqrt_dt.is_finite() || sqrt_dt <= 0.0 {
        return Err(Error::Validation(format!(
            "Convertible '{}': invalid lattice step length {dt}",
            bond.id
        )));
    }
    let limit = inputs.volatility * sqrt_dt;
    let mut max_shift = f64::INFINITY;
    for (&df, &survival) in valuator.rf_step_dfs.iter().zip(&valuator.survival_factors) {
        if df <= 0.0 || !df.is_finite() || survival <= 0.0 || !survival.is_finite() {
            return Err(Error::Validation(
                "convertible tree requires positive per-step discount and survival factors".into(),
            ));
        }
        let b = -df.ln() - survival.ln() - inputs.dividend_yield * dt;
        let step_max = (limit - b) / dt;
        max_shift = max_shift.min(step_max);
    }
    Ok(max_shift)
}

/// Price a convertible on the default jump-to-default equity tree.
/// Select [`ModelKey::TsiveriotisFernandes`] through the pricer registry
/// for separate cash and equity discounting.
///
/// # Arguments
///
/// * `bond` - Convertible bond contract with cashflows, conversion terms, and
///   required market-data identifiers.
/// * `market` - Market context supplying discount curve, equity spot,
///   volatility, credit, and other pricing inputs.
/// * `as_of` - Valuation date. Flows paid on it have settled and are excluded,
///   so on a maturity date whose redemption pays that day the value is zero.
///   After exercise only recorded delivery claims and earned unpaid coupons
///   remain; settled claims return zero.
///
/// The minimum Cox-Ross-Rubinstein binomial lattice step count is
/// `bond.instrument_pricing_overrides.model_config.tree_steps` (default
/// [`DEFAULT_CONVERTIBLE_TREE_STEPS`]). The grid places live contractual
/// dates exactly on an ACT/365F step. Pricing returns a validation error
/// if the least such grid would exceed `tree_node_budget` (default 10 million).
pub fn price_convertible_bond(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    price_convertible_bond_with_model(bond, market, as_of, ConvertibleModel::DefaultableEquity)
}

/// Price a convertible bond on the selected credit lattice.
///
/// See [`price_convertible_bond`] for the inputs; `model` chooses between the
/// defaultable-equity lattice and the Tsiveriotis-Fernandes one.
pub(crate) fn price_convertible_bond_with_model(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
) -> Result<Money> {
    price_convertible_bond_held(bond, market, as_of, model, true)
}

/// Raw full-precision convertible bond present value on the selected credit lattice.
pub(crate) fn price_convertible_bond_with_model_raw(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
) -> Result<f64> {
    bond.validate_for_pricing()?;
    tree_steps(bond)?;
    if let Some(value) = resolved_value(bond, market, as_of, model)? {
        return Ok(value.amount());
    }
    let inputs = prepare_for_pricing(bond, market, as_of)?;
    price_convertible_bond_with_inputs_raw(bond, market, &inputs, as_of, model, true)
}

/// [`price_convertible_bond_with_model`] with the rights exercisable today live
/// or withheld.
///
/// With `exercise_today` false the value is that of a holder who keeps the bond
/// through today: today's call, put and optional conversion are ignored, and a
/// mandatory conversion still happens. The OAS search solves on that value,
/// which has no flat region at the call, put or conversion value.
pub(crate) fn price_convertible_bond_held(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
    exercise_today: bool,
) -> Result<Money> {
    bond.validate_for_pricing()?;
    tree_steps(bond)?;
    if let Some(value) = resolved_value(bond, market, as_of, model)? {
        return Ok(value);
    }
    let inputs = prepare_for_pricing(bond, market, as_of)?;
    price_convertible_bond_with_inputs(bond, market, &inputs, as_of, model, exercise_today)
}

/// Value straight debt without exercise rights using the selected model's
/// cash discount and, on the defaultable-equity tree only, principal recovery.
pub(crate) fn price_bond_floor(
    bond: &ConvertibleBond,
    market_context: &MarketContext,
    as_of: Date,
    model: ConvertibleModel,
) -> Result<f64> {
    if let Some(value) = resolved_value(bond, market_context, as_of, model)? {
        return Ok(value.amount());
    }
    if as_of == bond.maturity {
        let schedule = build_convertible_schedule(bond, market_context, as_of)?;
        return schedule
            .get_flows()
            .iter()
            .filter(|cf| cf.get_date() > as_of && cf.get_kind().is_cash_settlement())
            .try_fold(0.0, |value, cf| {
                let factors = cash_factors(model, bond, market_context, as_of, cf.get_date())?;
                let recovery = if cf.get_kind().is_principal_like() {
                    factors.recovery
                } else {
                    0.0
                };
                Ok(value + cf.get_amount().amount() * (factors.df * factors.credit + recovery))
            });
    }
    let inputs = prepare_for_pricing(bond, market_context, as_of)?;
    let steps = tree_steps(bond)?;
    let valuator =
        ConvertibleBondValuator::new(bond, &inputs, steps, as_of, market_context, model)?;
    CreditTreeEngine {
        valuator: &valuator,
        steps: valuator.rf_step_dfs.len(),
        time_to_maturity: inputs.time_to_maturity,
        model,
    }
    .bond_floor()
}

/// Calculate Greeks on the default convertible tree using central finite differences.
///
/// All Greeks use full repricing with bumped market contexts to ensure consistency
/// with the full term structure discounting (M1). Each bump correctly propagates
/// through the entire pricing pipeline including per-step discount factor extraction.
///
/// # Greek Definitions
///
/// - **Delta**: `(P(S+h) - P(S-h)) / (2h)` where `h = spot_bump_decimal * S`
/// - **Gamma**: `(P(S+h) - 2*P(S) + P(S-h)) / h^2`
/// - **Vega**: `(P(σ+δσ) - P(σ-δσ)) / (vol_up - vol_down) * 0.01` with
///   `δσ = vol_bump_decimal` — per 1% absolute vol move
///   Uses a forward difference when the lower quote is outside the selected
///   lattice's admissible volatility range.
/// - **Rho**: `(P(r+δr) - P(r-δr)) / (2·rate_bump_bp)` — per 1bp parallel shift of the
///   **risk-free discount curve only**; a configured credit curve is held
///   fixed (spread implicitly narrows by the bump). Use the DV01 metric
///   (parallel, all curves) for the full parallel-rate sensitivity.
/// - **Theta**: `P(t+1d) - P(t)` — change per calendar day
///
/// # Volatility convention for delta/gamma
///
/// Surface volatility is sampled at the contractual conversion strike. Spot
/// bumps retain that strike, so delta and gamma use sticky-strike volatility.
///
/// # Arguments
///
/// * `bond` - Convertible bond contract with cashflows, conversion terms, and
///   required market-data identifiers.
/// * `market` - Market context supplying baseline curves, equity spot,
///   volatility, and credit data for full repricing. Every bumped valuation
///   uses the same exact-alignment policy and minimum step target
///   `model_config.tree_steps` (default [`DEFAULT_CONVERTIBLE_TREE_STEPS`]).
/// * `bumps` - Finite-difference bump sizes: relative equity-spot bump for
///   delta and gamma, absolute volatility bump for vega and parallel
///   risk-free rate bump in bp for rho. Each must be finite and positive;
///   [`GreekBumps::default`] gives 1%, 1 vol point and 1bp.
/// * `as_of` - Valuation date from which the one-day theta roll is measured.
pub fn calculate_convertible_greeks(
    bond: &ConvertibleBond,
    market: &MarketContext,
    bumps: GreekBumps,
    as_of: Date,
) -> Result<ConvertibleGreeks> {
    finstack_quant_models::capture::without_capture(|| {
        calculate_convertible_greeks_with_model(
            bond,
            market,
            bumps,
            as_of,
            ConvertibleModel::DefaultableEquity,
            true,
        )
    })
}

/// Greeks of a convertible bond on the selected credit lattice.
///
/// See [`calculate_convertible_greeks`] for the definitions and inputs; every
/// bumped valuation reprices with `model`. When `include_theta` is `false`,
/// skips the 1-day market roll so metric requests for Delta/Gamma/Vega/Rho do
/// not run an implicit theta calculation (Rec 03).
pub(crate) fn calculate_convertible_greeks_with_model(
    bond: &ConvertibleBond,
    market: &MarketContext,
    bumps: GreekBumps,
    as_of: Date,
    model: ConvertibleModel,
    include_theta: bool,
) -> Result<ConvertibleGreeks> {
    bond.validate_for_pricing()?;
    tree_steps(bond)?;
    for (name, value) in [
        ("spot_bump_decimal", bumps.spot_bump_decimal),
        ("vol_bump_decimal", bumps.vol_bump_decimal),
        ("rate_bump_bp", bumps.rate_bump_bp),
    ] {
        if !value.is_finite() || value <= 0.0 {
            return Err(Error::Validation(format!(
                "convertible Greek {name} must be finite and positive, got {value}"
            )));
        }
    }
    let bump_fraction = bumps.spot_bump_decimal;

    // Resolve market data and compute base price in one pass.
    // The base price is computed inline to avoid a second prepare_for_pricing call
    // (which would duplicate cashflow schedule build and market data resolution).
    let inputs = prepare_for_pricing(bond, market, as_of)?;
    let base_price = price_convertible_bond_with_inputs(bond, market, &inputs, as_of, model, true)?;

    let mut greeks = ConvertibleGreeks {
        price: base_price.amount(),
        delta: 0.0,
        gamma: 0.0,
        vega: 0.0,
        theta: 0.0,
        rho: 0.0,
    };

    // ---- Delta & Gamma: bump equity spot (central differences) ----
    if let Some(bump) = spot_bump_prices(
        bond,
        market,
        &inputs,
        inputs.spot,
        bump_fraction,
        as_of,
        model,
    )? {
        greeks.delta = bump.delta();
        greeks.gamma = bump.gamma();
    }

    // ---- Vega: shock active volatility source (Rec 03 §7) ----
    {
        let h_vol = bumps.vol_bump_decimal; // absolute vol in source clock
        let (price_vol_up, price_vol_down) = match inputs.vol_source {
            ActiveVolSource::Override(vol) => {
                let vol_down = vol - h_vol;
                if vol_down <= 0.0 {
                    return Err(Error::Validation(format!(
                        "Convertible '{}': central-difference vega bump {h_vol} yields non-positive lower volatility {vol_down} from {}",
                        bond.id, vol
                    )));
                }
                let vol_up = vol + h_vol;
                let mut bond_up = bond.clone();
                bond_up
                    .instrument_pricing_overrides
                    .market_quotes
                    .implied_volatility = Some(vol_up);
                let mut bond_down = bond.clone();
                bond_down
                    .instrument_pricing_overrides
                    .market_quotes
                    .implied_volatility = Some(vol_down);
                (
                    price_convertible_bond_with_model(&bond_up, market, as_of, model)?.amount(),
                    price_convertible_bond_with_model(&bond_down, market, as_of, model)?.amount(),
                )
            }
            ActiveVolSource::Scalar(vol) => {
                let vol_down = vol - h_vol;
                if vol_down <= 0.0 {
                    return Err(Error::Validation(format!(
                        "Convertible '{}': central-difference vega bump {h_vol} yields non-positive lower volatility {vol_down} from {}",
                        bond.id, vol
                    )));
                }
                let current_scalar = market.get_price(bond.vol_surface_id.as_str())?;
                let market_up = replace_scalar_value(
                    market,
                    bond.vol_surface_id.as_str(),
                    current_scalar,
                    vol + h_vol,
                )?;
                let market_down = replace_scalar_value(
                    market,
                    bond.vol_surface_id.as_str(),
                    current_scalar,
                    vol_down,
                )?;
                (
                    price_convertible_bond_with_model(bond, &market_up, as_of, model)?.amount(),
                    price_convertible_bond_with_model(bond, &market_down, as_of, model)?.amount(),
                )
            }
            ActiveVolSource::Surface => {
                let surface = market.get_surface(bond.vol_surface_id.as_str())?;
                let min_vol = min_grid_vol(&surface)?.ok_or_else(|| {
                    Error::Validation(format!(
                        "Convertible '{}': volatility surface '{}' has no grid values",
                        bond.id, bond.vol_surface_id
                    ))
                })?;
                if min_vol - h_vol <= 0.0 {
                    return Err(Error::Validation(format!(
                        "Convertible '{}': central-difference vega bump {h_vol} crosses non-positive lower surface volatility (min grid vol {min_vol})",
                        bond.id
                    )));
                }
                let market_up =
                    bump_surface_vol_absolute(market, bond.vol_surface_id.as_str(), h_vol)?;
                let market_down =
                    bump_surface_vol_absolute(market, bond.vol_surface_id.as_str(), -h_vol)?;
                (
                    price_convertible_bond_with_model(bond, &market_up, as_of, model)?.amount(),
                    price_convertible_bond_with_model(bond, &market_down, as_of, model)?.amount(),
                )
            }
        };
        let actual_width = 2.0 * h_vol;

        // Vega per 1% vol move (0.01 in the active source's clock):
        // central difference over 2 * h_vol, scaled by 0.01.
        greeks.vega = (price_vol_up - price_vol_down) / actual_width * 0.01;
    }

    // ---- Rho: bump discount curve (B2: central differences) ----
    {
        let h_rate = bumps.rate_bump_bp; // bp-count units (BumpSpec::parallel_bp convention)
        let market_rate_up = bump_discount_curve_parallel(market, &bond.discount_curve_id, h_rate)?;
        let market_rate_down =
            bump_discount_curve_parallel(market, &bond.discount_curve_id, -h_rate)?;

        let price_rate_up =
            price_convertible_bond_with_model(bond, &market_rate_up, as_of, model)?.amount();
        let price_rate_down =
            price_convertible_bond_with_model(bond, &market_rate_down, as_of, model)?.amount();

        // Rho per 1bp: central difference over the 2·h_rate bp width
        greeks.rho = (price_rate_up - price_rate_down) / (2.0 * h_rate);
    }

    // ---- Theta: explicit dated horizon roll only (Rec 03 §7) ----
    // Never run an implicit 1-day roll when `theta_period` is unset; only roll
    // when the caller explicitly requests a horizon via
    // `metric_pricing_overrides.theta_period`, counting entitled cash once.
    if include_theta && let Some(period) = bond.metric_pricing_overrides.theta_period {
        let close_date =
            finstack_quant_valuations_core::metrics::sensitivities::theta::calculate_theta_date(
                as_of,
                period,
                Some(bond.maturity),
            )?;
        let rolled_market = market.condition(close_date)?;
        let fwd_price = price_convertible_bond_with_model(bond, &rolled_market, close_date, model)?;
        let entitled_cash: f64 = inputs
            .cashflow_schedule
            .get_flows()
            .iter()
            .filter(|cf| {
                cf.get_date() > as_of
                    && cf.get_date() <= close_date
                    && cf.get_kind().is_cash_settlement()
            })
            .map(|cf| cf.get_amount().amount())
            .sum();
        greeks.theta = entitled_cash + fwd_price.amount() - greeks.price;
    }

    Ok(greeks)
}

/// Build the convertible bond cashflow schedule using common builder flow.
pub(crate) fn build_convertible_schedule(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
) -> Result<CashFlowSchedule> {
    bond.cashflow_spec
        .compile_plan(bond.notional, bond.issue_date, bond.maturity)?
        .project_as_of(market, as_of)
}

/// Calculate convertible bond parity as of `as_of`.
///
/// Returns the instantaneous policy-specific conversion value (filtering
/// recorded anti-dilution events to `event.date <= as_of`) divided by face
/// amount. Mandatory-variable contracts use their price-dependent delivery
/// ratio. Invalid conversion terms or negative/non-finite spot prices fail.
///
/// # Arguments
///
/// * `bond` - Convertible bond whose effective conversion ratio and notional
///   normalize the equity conversion value.
/// * `current_spot` - Current conversion-share price in the bond's quote
///   currency; finite and nonnegative.
/// * `as_of` - Cutoff date for anti-dilution adjustments (`event.date <= as_of`).
pub fn calculate_parity(bond: &ConvertibleBond, current_spot: f64, as_of: Date) -> Result<f64> {
    bond.validate_for_pricing()?;
    if !current_spot.is_finite() || current_spot < 0.0 {
        return Err(Error::Validation(
            "conversion-share price must be finite and nonnegative".into(),
        ));
    }
    Ok(compute_conversion_value_as_of(bond, current_spot, as_of)? / bond.notional.amount())
}

/// Compute the settlement date for a convertible bond.
///
/// If `settlement_days` is set, advances on the coupon schedule's holiday
/// calendar, applies its business-day convention, and clamps the result to
/// `bond.issue_date`. Otherwise returns `as_of.max(bond.issue_date)`.
///
/// # Arguments
///
/// * `bond` - Convertible bond whose optional business-day settlement lag is
///   applied.
/// * `as_of` - Trade or valuation date from which settlement is rolled.
///
/// # Errors
///
/// Returns an error if `settlement_days` exceeds the supported signed range,
/// the configured calendar is unknown, or business-day adjustment fails.
pub fn settlement_date(bond: &ConvertibleBond, as_of: Date) -> Result<Date> {
    let calendar_id = bond.cashflow_spec.calendar_id().ok_or_else(|| {
        finstack_quant_core::Error::Validation("convertible settlement requires a calendar".into())
    })?;
    let business_day_convention = bond
        .cashflow_spec
        .business_day_convention()
        .unwrap_or(finstack_quant_core::dates::BusinessDayConvention::Unadjusted);
    crate::bond::pricing::settlement::resolve_settlement_date(
        bond.settlement_days,
        calendar_id,
        business_day_convention,
        bond.issue_date,
        as_of,
    )
}

/// Build default first-ex dates under the completed-period entitlement profile:
/// a coupon whose accrual period ends before its rolled payment date detaches
/// on its entitlement date (`accrual_end`), while unlagged coupons remain cum
/// through payment (`None`).
fn completed_period_ex_dates(schedule: &CashFlowSchedule) -> Result<Vec<Option<Date>>> {
    let entitlements = entitlement_dates(schedule)?;
    Ok(schedule
        .get_flows()
        .iter()
        .zip(entitlements)
        .filter(|(flow, _)| flow.get_kind().is_coupon())
        .map(|(flow, entitled)| (entitled < flow.get_date()).then_some(entitled))
        .collect())
}

/// Forward a valuation-date PV to the buyer's settlement-date dirty price
/// using the completed-period entitlement profile (Rec 03 §2).
///
/// Excludes delivered claims, rejects unmodeled intervening call/put windows
/// overlapping `(as_of, settle]`, and deducts seller-retained cashflows
/// (including detached coupons payable after settlement and recoverable
/// interim principal under `DefaultableEquity`) before dividing by the
/// risk-free financing factor `D_fin(as_of, settle)`.
pub(crate) fn settlement_dirty_price(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    present_value: f64,
    model: ConvertibleModel,
) -> Result<f64> {
    settlement_dirty_price_with_ex_dates(bond, market, as_of, present_value, model, &[])
}

/// Forward a valuation-date PV to the buyer's settlement-date dirty price with
/// explicit per-coupon first-ex dates (Rec 03 §§1–2).
pub(crate) fn settlement_dirty_price_with_ex_dates(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    present_value: f64,
    model: ConvertibleModel,
    first_ex_dates: &[Option<Date>],
) -> Result<f64> {
    let settle = settlement_date(bond, as_of)?;
    let claim = bond.settlement_claim(as_of)?;
    if settle > as_of && claim.is_some_and(|claim| claim.delivery_date <= settle) {
        return Ok(0.0);
    }
    let financing = if settle <= as_of {
        1.0
    } else {
        let discount = market.get_discount(bond.discount_curve_id.as_str())?;
        let df = discount.df_between_dates(as_of, settle)?;
        if !df.is_finite() || df <= 0.0 {
            return Err(Error::Validation(format!(
                "Convertible '{}': settlement financing factor D({as_of}, {settle}) must be finite and positive, got {df}",
                bond.id
            )));
        }
        df
    };
    if claim.is_some() {
        return Ok(present_value / financing);
    }
    if settle > as_of {
        // Every exercise is delivered to the seller once the contract has ended.
        if mandatory_conversion_date(&bond.conversion.policy).unwrap_or(bond.maturity) <= settle {
            return Ok(pending_cash_value(bond, market, as_of, settle, model)? / financing);
        }
        // Rec 03 §2: intervening call/put exercise windows over (as_of, settle]
        // create state-contingent transfers not captured by additive flow subtraction.
        if let Some(call_put) = &bond.call_put
            && call_put
                .calls
                .iter()
                .chain(&call_put.puts)
                .any(|right| right.start <= settle && right.end > as_of)
        {
            return Err(Error::Validation(format!(
                "Convertible '{}': model-derived settlement quote is unavailable across \
                 ({as_of}, {settle}] while a call or put window is live (Rec 03 §2); \
                 use raw holder PV instead",
                bond.id
            )));
        }
    }
    let schedule = build_convertible_schedule(bond, market, as_of)?;
    let entitlements = entitlement_dates(&schedule)?;
    let effective_ex = if first_ex_dates.is_empty() {
        completed_period_ex_dates(&schedule)?
    } else {
        let coupon_count = schedule.coupons().count();
        if first_ex_dates.len() != coupon_count {
            return Err(Error::Validation(format!(
                "Convertible '{}': expected {coupon_count} first-ex dates (one per cash coupon), got {}",
                bond.id,
                first_ex_dates.len()
            )));
        }
        first_ex_dates.to_vec()
    };
    let mut coupon_idx = 0usize;
    let mut retained = 0.0;
    for (cf, entitlement) in schedule.get_flows().iter().zip(entitlements) {
        let coupon_first_ex = if cf.get_kind().is_coupon() {
            let ex = effective_ex[coupon_idx];
            coupon_idx += 1;
            ex
        } else {
            None
        };
        if cf.get_date() <= as_of || !cf.get_kind().is_cash_settlement() {
            continue;
        }
        let paid_by_settle = cf.get_date() <= settle;
        let detached_by_ex = coupon_first_ex.is_some_and(|ex| ex <= settle);
        let detached_by_entitlement = settle > as_of && entitlement <= settle;
        if paid_by_settle || detached_by_ex || detached_by_entitlement {
            let factors = cash_factors(model, bond, market, as_of, cf.get_date())?;
            let recovery = if cf.get_kind().is_principal_like() {
                factors.recovery
            } else {
                0.0
            };
            retained += cf.get_amount().amount() * (factors.df * factors.credit + recovery);
        }
    }
    Ok((present_value - retained) / financing)
}

/// Calculate accrued interest for a convertible bond.
///
/// Accrued interest is computed as of the **settlement date** (trade date +
/// `settlement_days` business days). If `settlement_days` is not set, `as_of`
/// is used directly.
///
/// Applies the completed-period entitlement rule so delayed/weekend-rolled
/// coupons whose accrual period ended on or before settlement detach cleanly,
/// and delegates to [`calculate_accrued_interest_with_ex_dates`].
///
/// Returns zero outside all accrual periods, for zero-coupon convertibles,
/// and after the debt is replaced by a delivery claim.
///
/// # Arguments
///
/// * `bond` - Convertible bond whose coupon schedule and settlement lag define
///   the accrued-interest period.
/// * `market` - Forward curves and realized index fixings used to
///   determine floating coupon amounts; unused for fixed coupons.
/// * `as_of` - Trade or valuation date from which the bond settlement date is
///   calculated. A recorded exercise after this date is a validation error.
pub fn calculate_accrued_interest(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    calculate_accrued_interest_with_ex_dates(bond, market, as_of, &[])
}

/// Calculate accrued interest for a convertible bond with explicit per-coupon
/// first-ex dates (Rec 03 §1).
///
/// Computes `C × [f(S) − 1_{X ≤ S}]` on each original cash coupon parent before
/// its payment date, producing negative accrued when settlement falls on or
/// after an explicit first-ex date `X` and resetting on payment date. Passing
/// an empty `first_ex_dates` slice applies the completed-period rule (detached
/// on accrual end when payment lags, all-cum otherwise).
///
/// # Arguments
///
/// * `bond` - Convertible bond whose coupon schedule and settlement lag define
///   the accrued-interest period.
/// * `market` - Forward curves and realized index fixings used to determine
///   floating coupon amounts; unused for fixed coupons.
/// * `as_of` - Trade or valuation date from which settlement date is resolved.
/// * `first_ex_dates` - Optional inclusive first-ex date per cash coupon in
///   schedule order, or empty slice for completed-period default entitlement.
pub fn calculate_accrued_interest_with_ex_dates(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    first_ex_dates: &[Option<Date>],
) -> Result<f64> {
    bond.validate_for_pricing()?;
    let settle = settlement_date(bond, as_of)?;
    if bond.settlement_claim(as_of)?.is_some()
        || mandatory_conversion_date(&bond.conversion.policy).is_some_and(|date| date <= settle)
    {
        return Ok(0.0);
    }

    let schedule = build_convertible_schedule(bond, market, as_of)?;
    let derived;
    let ex_dates = if first_ex_dates.is_empty() {
        derived = completed_period_ex_dates(&schedule)?;
        derived.as_slice()
    } else {
        first_ex_dates
    };
    Ok(crate::bond::pricing::settlement::settlement_accrual(
        &schedule,
        settle,
        bond.notional.currency(),
        ex_dates,
    )?
    .amount())
}

/// Reusable coupon-accrual state for a convertible's schedule.
///
/// Accrual is linear, excludes PIK, and has no ex-coupon window; queries do
/// not apply settlement lag.
pub(super) fn accrual_index(
    schedule: &CashFlowSchedule,
    currency: finstack_quant_core::currency::Currency,
) -> Result<finstack_quant_cashflows::accrual::AccrualIndex> {
    finstack_quant_cashflows::accrual::AccrualIndex::build(schedule, currency, &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolSurface,
    };

    #[test]
    fn volatility_resolution_rejects_incompatible_surface_contracts() {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let maturity = time::macros::date!(2026 - 01 - 01);
        let base = VolSurface::builder("EQUITY-VOL")
            .expiries(&[1.0])
            .secondary_values(&[100.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.2])
            .build()
            .expect("Black surface");
        let market = MarketContext::new().insert_surface(base.clone());
        assert_eq!(
            resolve_volatility(&market, "EQUITY-VOL", as_of, maturity, 1.0, 100.0)
                .expect("volatility")
                .0,
            0.2
        );

        let incompatible = [
            (
                finstack_quant_valuations_test_support::volatility::relabel_quote_type(
                    &base,
                    VolQuoteType::Normal,
                )
                .expect("normal surface"),
                "black_lognormal",
            ),
            (
                VolSurface::from_grid(
                    base.id(),
                    base.expiries(),
                    base.secondary_values(),
                    base.vols(),
                    VolGridOpts {
                        secondary_axis: base.secondary_axis(),
                        quote_type: VolQuoteType::ShiftedBlackLognormal,
                        interpolation_mode: base.interpolation_mode(),
                    },
                    Some(&[10.0]),
                )
                .expect("shifted surface"),
                "black_lognormal",
            ),
            (
                VolSurface::from_grid(
                    base.id(),
                    base.expiries(),
                    base.secondary_values(),
                    base.vols(),
                    VolGridOpts {
                        secondary_axis: VolSurfaceAxis::Tenor,
                        quote_type: base.quote_type(),
                        interpolation_mode: base.interpolation_mode(),
                    },
                    None,
                )
                .expect("tenor surface"),
                "strike",
            ),
        ];
        for (surface, expected) in incompatible {
            let invalid_market = market.clone().insert_surface(surface);
            let error =
                resolve_volatility(&invalid_market, "EQUITY-VOL", as_of, maturity, 1.0, 100.0)
                    .expect_err("convertible tree requires unshifted Black strike surfaces");
            let message = error.to_string();
            assert!(message.contains("EQUITY-VOL"), "{message}");
            assert!(message.contains(expected), "{message}");
        }
    }

    #[test]
    fn volatility_resolution_rejects_expiry_outside_surface_domain() {
        let as_of = time::macros::date!(2025 - 01 - 01);
        let maturity = time::macros::date!(2028 - 01 - 01);
        let base = VolSurface::builder("EQUITY-VOL")
            .expiries(&[0.25, 1.0, 2.0])
            .secondary_values(&[50.0, 100.0, 150.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.3, 0.3, 0.3])
            .row(&[0.3, 0.3, 0.3])
            .row(&[0.3, 0.3, 0.3])
            .build()
            .expect("Black surface");
        let market = MarketContext::new().insert_surface(base);
        let error = resolve_volatility(&market, "EQUITY-VOL", as_of, maturity, 3.0, 100.0)
            .expect_err("out-of-range expiry must error without clamping");
        let message = error.to_string();
        assert!(message.contains("out of bounds"), "{message}");
    }

    #[test]
    fn volatility_resolution_bridges_source_clock_variance_to_act365f() {
        use finstack_quant_core::dates::{DayCountContextState, VolatilityClock};
        let as_of = time::macros::date!(2025 - 01 - 01);
        let maturity = time::macros::date!(2026 - 01 - 01); // 365 days -> ACT/365F = 1.0, ACT/360 = 365/360
        let clock = VolatilityClock::new(as_of, DayCount::Act360, DayCountContextState::default())
            .expect("ACT/360 clock");
        let surface = VolSurface::builder("EQUITY-VOL")
            .expiries(&[0.5, 1.5])
            .secondary_values(&[80.0, 120.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiry_clock(clock)
            .row(&[0.20, 0.20])
            .row(&[0.20, 0.20])
            .build()
            .expect("clocked surface");
        let market = MarketContext::new().insert_surface(surface);
        let (bridged, _) = resolve_volatility(&market, "EQUITY-VOL", as_of, maturity, 1.0, 100.0)
            .expect("variance-bridged sigma");
        // 0.20 * sqrt(365 / 360) = 0.2013840995599095
        assert!(
            (bridged - 0.201_384_099_559_909_5).abs() < 1e-12,
            "bridged={bridged}"
        );

        // Mismatched reference_date must fail loudly.
        let stale_clock = VolatilityClock::new(
            time::macros::date!(2024 - 12 - 31),
            DayCount::Act360,
            DayCountContextState::default(),
        )
        .expect("stale clock");
        let stale_surface = VolSurface::builder("EQUITY-VOL")
            .expiries(&[0.5, 1.5])
            .secondary_values(&[80.0, 120.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiry_clock(stale_clock)
            .row(&[0.20, 0.20])
            .row(&[0.20, 0.20])
            .build()
            .expect("stale surface");
        let err = resolve_volatility(
            &MarketContext::new().insert_surface(stale_surface),
            "EQUITY-VOL",
            as_of,
            maturity,
            1.0,
            100.0,
        )
        .expect_err("mismatched reference_date must fail");
        assert!(err.to_string().contains("reference_date"), "{err}");
    }
}
