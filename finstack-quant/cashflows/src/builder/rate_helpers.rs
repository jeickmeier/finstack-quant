//! Floating rate projection for the cashflow builder and its consumers.
//!
//! Term and overnight projection, fixing cutoffs, and the gearing/spread/bound
//! arithmetic used by the schedule builder: bonds, term loans, structured
//! coupons and the bond LSMC pricer. Compounded overnight swap-style coupons
//! (IRS, basis, cross-currency, futures, cap/floor, TRS, revolver) project
//! through a separate engine, `finstack_quant_valuations_core::instruments::pricing::overnight`;
//! mirror overnight convention changes in both. See [`super::overnight`].
//!
//! ## Responsibilities
//!
//! - Project forward rates from market curves
//! - Apply floors and caps according to ISDA conventions
//! - Support gearing/leverage on rates
//! - Consistent floor/cap ordering
//!
//! ## API
//!
//! - [`project_index_rate`] / [`project_overnight_rate`]: the raw term or overnight index rate
//! - [`observed_index_fixing`]: the realized term or overnight fixing at a valuation cutoff
//! - [`calculate_floating_rate`]: gearing, spread, floors and caps applied to an index rate

use super::coupon_amount::{exact, restore};
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::market_data::fixings::require_fixing_value_exact;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_core::{Error, Result};
use num_rational::BigRational;
use rust_decimal::Decimal;

/// Contractual controls applied to one annual decimal benchmark quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateControls {
    /// Signed spread in basis points.
    pub spread_bp: Decimal,
    /// Positive dimensionless multiplier on the bounded index.
    pub gearing: Decimal,
    /// If true multiply the spread by gearing too.
    pub gearing_includes_spread: bool,
    /// Lower bound on the index in basis points, before gearing.
    pub index_floor_bp: Option<Decimal>,
    /// Upper bound on the index in basis points, before gearing.
    pub index_cap_bp: Option<Decimal>,
    /// Lower bound on the annual rate in basis points, after gearing.
    pub all_in_floor_bp: Option<Decimal>,
    /// Upper bound on the annual rate in basis points, after gearing.
    pub all_in_cap_bp: Option<Decimal>,
}

impl RateControls {
    /// Reprice a constant-balance, cash-only term coupon under a projected index shock.
    /// Applies the same quote admission, positive index growth check, exact
    /// contractual controls and monetary restoration as schedule emission.
    ///
    /// # Arguments
    ///
    /// * `notional` - Nonnegative principal held over the whole coupon.
    /// * `index_rate` - Shocked annual decimal index rate before contractual controls.
    /// * `index_accrual` - Positive year fraction of the underlying index deposit.
    /// * `coupon_accrual` - Nonnegative year fraction from the original coupon's
    ///   validated contractual schedule, independent of the index interval.
    pub fn term_interest(
        &self,
        notional: finstack_quant_core::money::Money,
        index_rate: f64,
        index_accrual: f64,
        coupon_accrual: f64,
    ) -> Result<finstack_quant_core::money::Money> {
        let rate = term_rate(index_rate, index_accrual, self)?;
        let amount =
            super::coupon_amount::interest(notional.amount_decimal(), rate, coupon_accrual)?;
        Ok(finstack_quant_core::money::Money::from_decimal(
            amount,
            notional.currency(),
        ))
    }

    /// Reject nonpositive gearing and crossed bounds before applying any control.
    pub fn validate(&self) -> Result<()> {
        if self.gearing <= Decimal::ZERO {
            return Err(Error::Validation(
                "floating rate gearing must be positive".into(),
            ));
        }
        for (name, floor, cap) in [
            ("index", self.index_floor_bp, self.index_cap_bp),
            ("all_in", self.all_in_floor_bp, self.all_in_cap_bp),
        ] {
            if let (Some(lo), Some(hi)) = (floor, cap)
                && lo > hi
            {
                return Err(Error::Validation(format!(
                    "{name}_floor_bp ({lo}) must not exceed {name}_cap_bp ({hi})"
                )));
            }
        }
        Ok(())
    }

    pub(crate) fn from_spec(spec: &super::FloatingRateSpec) -> Self {
        Self {
            spread_bp: spec.spread_bp,
            gearing: spec.gearing,
            gearing_includes_spread: spec.gearing_includes_spread,
            index_floor_bp: spec.index_floor_bp,
            index_cap_bp: spec.index_cap_bp,
            all_in_floor_bp: spec.all_in_floor_bp,
            all_in_cap_bp: spec.all_in_cap_bp,
        }
    }
}

impl TryFrom<&super::FloatingRateSpec> for RateControls {
    type Error = Error;
    fn try_from(spec: &super::FloatingRateSpec) -> Result<Self> {
        spec.validate()?;
        Ok(Self::from_spec(spec))
    }
}

fn bp(value: Decimal) -> BigRational {
    exact(value) / num_bigint::BigInt::from(10_000)
}

fn bounded(mut rate: BigRational, floor: Option<Decimal>, cap: Option<Decimal>) -> BigRational {
    if let Some(lo) = floor {
        rate = rate.max(bp(lo));
    }
    if let Some(hi) = cap {
        rate = rate.min(bp(hi));
    }
    rate
}

/// Apply exact contractual controls and round once, after both pairs of bounds.
///
/// # Arguments
///
/// * `index_rate` - Finite annual decimal quote admitted by its shortest round-trip text.
/// * `params` - Signed basis-point spread and bounds, positive gearing and spread placement.
///
/// # Errors
///
/// Invalid controls, unrepresentable index quotes, final overflow or a nonzero
/// contractual rate lost to zero are errors.
pub fn calculate_floating_rate(index_rate: f64, params: &RateControls) -> Result<Decimal> {
    params.validate()?;
    controlled_rate(f64_to_decimal(index_rate)?, params)
}

pub(crate) fn term_rate(index_rate: f64, alpha: f64, params: &RateControls) -> Result<Decimal> {
    params.validate()?;
    if !alpha.is_finite() || alpha <= 0.0 || !index_rate.is_finite() {
        return Err(Error::Validation(
            "term index requires a finite quote and positive finite accrual".into(),
        ));
    }
    let admitted = f64_to_decimal(index_rate)?;
    if index_rate < 0.0 {
        let weight = BigRational::from_float(alpha)
            .ok_or_else(|| Error::Validation("invalid index accrual".into()))?;
        let raw = BigRational::from_float(index_rate)
            .ok_or_else(|| Error::Validation("invalid index quote".into()))?;
        let lower = BigRational::from_integer((-1).into());
        if raw * &weight <= lower || exact(admitted) * weight <= lower {
            return Err(Error::Validation(
                "term index must have positive simple gross before and after Decimal admission"
                    .into(),
            ));
        }
    }
    controlled_rate(admitted, params)
}

fn controlled_rate(index: Decimal, p: &RateControls) -> Result<Decimal> {
    let index = bounded(exact(index), p.index_floor_bp, p.index_cap_bp);
    let spread = bp(p.spread_bp);
    let gearing = exact(p.gearing);
    let rate = if p.gearing_includes_spread {
        (index + spread) * gearing
    } else {
        index * gearing + spread
    };
    restore(&bounded(rate, p.all_in_floor_bp, p.all_in_cap_bp))
}

/// Recorded term or overnight index fixing at a valuation cutoff.
///
/// A fixing is required after its registered publication date. On that date, the
/// caller selects the benchmark release phase. Before release, the query projects.
/// Dates after `as_of` always return `None`, even if the series contains a
/// future observation. The forward curve's base date does not set this cutoff.
///
/// # Arguments
///
/// * `observation_date` - Contractual index value date (term reset or
///   overnight observation), without carrying earlier observations forward.
/// * `fixings` - Optional recorded `FIXING:{index_id}` series of decimal
///   annual rates. Missing exact historical observations are errors.
/// * `index_id` - Index identifier used for canonical-series guidance
///   and error diagnostics; this function does not look up a forward curve.
/// * `as_of` - Valuation date separating realized from projected observations.
/// * `published_today` - Whether this benchmark has released the observation scheduled for `as_of`.
///
/// # Errors
///
/// Returns a validation error when an observation before `as_of` has no
/// exact fixing, whether the series is absent or incomplete.
pub fn observed_index_fixing(
    observation_date: Date,
    fixings: Option<&ScalarTimeSeries>,
    index_id: &str,
    as_of: Date,
    published_today: bool,
) -> Result<Option<f64>> {
    observed_published_fixing(
        observation_date,
        super::rate_publication_date(index_id, observation_date)?,
        fixings,
        index_id,
        as_of,
        published_today,
    )
}

/// Resolve an eligible exact-date fixing from a point-in-time market snapshot.
///
/// # Arguments
///
/// * `value_date` - Benchmark value date used as the exact observation key.
/// * `publication_date` - Earliest date on which this value is published.
/// * `fixings` - Selected publication vintage, containing observations available at the cutoff.
/// * `index_id` - Contractual benchmark identifier without the FIXING prefix.
/// * `as_of` - Valuation date. Earlier releases must be present and later releases project.
/// * `published_today` - Whether the scheduled publication on `as_of` has occurred.
///
/// # Errors
///
/// Missing required releases and inconsistent series identities are errors.
pub fn observed_published_fixing(
    value_date: Date,
    publication_date: Date,
    fixings: Option<&ScalarTimeSeries>,
    index_id: &str,
    as_of: Date,
    published_today: bool,
) -> Result<Option<f64>> {
    if publication_date < as_of || (publication_date == as_of && published_today) {
        return require_fixing_value_exact(fixings, index_id, value_date)
            .map(Some)
            .map_err(|err| {
                finstack_quant_core::Error::Validation(format!("{err} (valuation date: {as_of})"))
            });
    }
    Ok(None)
}

/// Project the overnight index quote over its full business-day value interval.
///
/// # Arguments
///
/// * `fwd` - Index projection factor curve.
/// * `observation_date` - Inclusive effective date of the overnight deposit.
/// * `observation_end` - Next fixing business day, independent of coupon weights.
/// * `day_count_basis` - Overnight index annualization denominator (360 or 365).
///
/// # Errors
///
/// Returns an error for an invalid basis, interval or unavailable projection factors.
pub fn project_overnight_rate(
    fwd: &ForwardCurve,
    observation_date: Date,
    observation_end: Date,
    day_count_basis: f64,
) -> Result<f64> {
    if ![360.0, 365.0].contains(&day_count_basis) {
        return Err(finstack_quant_core::Error::Validation(
            "overnight index basis must be 360 or 365".into(),
        ));
    }
    let accrual = (observation_end - observation_date).whole_days() as f64 / day_count_basis;
    fwd.rate_between_dates(observation_date, observation_end, accrual)
}

/// Project a term-index fixing in the contractual accrual convention from projection factors.
///
/// Evaluates `(P(accrual_start) / P(accrual_end) - 1) / accrual_year_fraction`
/// via [`ForwardCurve::rate_between_dates`], independently of the fixing date and curve origin.
///
/// # Arguments
///
/// * `fwd` - Term-index forward projection factor curve.
/// * `accrual_start` - Full contractual index period start.
/// * `accrual_end` - Exclusive full index period end after `accrual_start`.
/// * `accrual_year_fraction` - Finite positive accrual year fraction in the
///   contractual index convention.
///
/// # Errors
///
/// Returns a validation error for an empty or reversed period, a non-finite or non-positive accrual, or factor
/// evaluation failure.
pub fn project_index_rate(
    fwd: &ForwardCurve,
    accrual_start: Date,
    accrual_end: Date,
    accrual_year_fraction: f64,
) -> Result<f64> {
    fwd.rate_between_dates(accrual_start, accrual_end, accrual_year_fraction)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn gross_is_rechecked_after_decimal_admission_and_before_bounds() {
        // Binary64 inputs admit positive gross, but the shortest decimal
        // -0.7 times the binary64 approximation of 10/7 is strictly below -1.
        let p = RateControls {
            spread_bp: dec!(0),
            gearing: dec!(1),
            gearing_includes_spread: false,
            index_floor_bp: Some(dec!(0)),
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
        };
        assert!(term_rate(-0.7, 1.4285714285714286, &p).is_err());
        assert!(term_rate(-4.0, 0.25, &p).is_err());
        assert_eq!(term_rate(-0.7, 0.25, &p).unwrap(), dec!(0));
    }
}
