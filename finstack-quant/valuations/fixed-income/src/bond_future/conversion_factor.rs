//! CME conversion factors for U.S. Treasury futures.

use crate::bond::Bond;
use finstack_quant_core::dates::{Date, DateExt, Tenor};
use finstack_quant_core::{Error, Result};

/// Notional coupon of every CME U.S. Treasury futures contract.
const NOTIONAL_COUPON: f64 = 0.06;

/// Coupon grid of the CME formula: one eighth of one percent.
const COUPONS_PER_UNIT: f64 = 800.0;

/// CME U.S. Treasury futures contract, named by its Globex product code.
///
/// The contract decides how the time to maturity is rounded in its conversion
/// factor. Parse the code with [`str::parse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UstContract {
    /// 2-Year Note futures.
    Zt,
    /// 3-Year Note futures.
    Z3n,
    /// 5-Year Note futures.
    Zf,
    /// 10-Year Note futures.
    Zn,
    /// Ultra 10-Year Note futures.
    Tn,
    /// 20-Year Bond futures.
    Twe,
    /// Treasury Bond futures.
    Zb,
    /// Ultra Treasury Bond futures.
    Ub,
}

impl UstContract {
    /// Whether the months to maturity are rounded down to a whole quarter.
    const fn rounds_to_quarter(self) -> bool {
        !matches!(self, Self::Zt | Self::Z3n | Self::Zf)
    }
}

impl std::str::FromStr for UstContract {
    type Err = Error;

    fn from_str(code: &str) -> Result<Self> {
        match code {
            "ZT" => Ok(Self::Zt),
            "Z3N" => Ok(Self::Z3n),
            "ZF" => Ok(Self::Zf),
            "ZN" => Ok(Self::Zn),
            "TN" => Ok(Self::Tn),
            "TWE" => Ok(Self::Twe),
            "ZB" => Ok(Self::Zb),
            "UB" => Ok(Self::Ub),
            other => Err(Error::Validation(format!(
                "unknown U.S. Treasury futures code '{other}'; expected ZT, Z3N, ZF, ZN, TN, TWE, ZB or UB"
            ))),
        }
    }
}

/// CME conversion factor of a U.S. Treasury security for one delivery month.
///
/// The factor is the price, per 1 of face, at which the security would yield
/// 6% on the first day of the delivery month. It is fixed for the security and
/// month. For a listed contract the factor CME publishes is authoritative; this
/// function reproduces its method and never fills or overrides a factor stored
/// on [`super::DeliverableBond`].
///
/// ```text
/// factor = a × [ (coupon/2) + c + d ] − b      (rounded half up to 4 decimals)
///
///   coupon  annual coupon rounded to the nearest 1/8 of 1%, ties upward
///   n       whole years from the first day of the delivery month to maturity
///   z       whole months beyond n; rounded down to a quarter for ZN, TN, TWE,
///           ZB and UB
///   v       z if z < 7, otherwise z − 6
///   a       1 / 1.03^(v/6)
///   b       (coupon/2) × (6 − v) / 6
///   c       1 / 1.03^(2n) if z < 7, otherwise 1 / 1.03^(2n + 1)
///   d       (coupon/0.06) × (1 − c)
/// ```
///
/// # Arguments
///
/// * `contract` - Futures contract the security is delivered into.
/// * `bond` - Security to deliver: a level fixed coupon paid twice a year, not
///   callable or puttable. Its eligibility for the contract is not checked.
/// * `delivery_month` - Any date in the delivery month.
///
/// # Returns
///
/// The conversion factor as a pure number with four decimals.
///
/// # Errors
///
/// Returns [`Error::Validation`] when the bond is not a level semiannual
/// fixed-coupon bond without exercise rights, or does not mature after the
/// first day of the delivery month.
///
/// # References
///
/// - CME Group, *Calculating U.S. Treasury Futures Conversion Factors*.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::dates::{DayCount, Tenor};
/// use finstack_quant_core::math::Compounding;
/// use finstack_quant_core::money::Money;
/// use finstack_quant_valuations_fixed_income::bond::{Bond, CashflowSpec};
/// use finstack_quant_valuations_fixed_income::bond_future::{UstContract, ust_conversion_factor};
/// use time::macros::date;
///
/// // CME's published example: the 3-3/4s of 15 November 2018, December 2008.
/// let note = Bond::builder()
///     .id("912828JR2".into())
///     .notional(Money::from((100_000_i64, Currency::USD)))
///     .issue_date(date!(2008 - 11 - 15))
///     .maturity(date!(2018 - 11 - 15))
///     .cashflow_spec(CashflowSpec::fixed(0.0375, Tenor::semi_annual(), DayCount::ActActIsma)?)
///     .quote_compounding(Compounding::SEMI_ANNUAL)
///     .discount_curve_id("USD-TREASURY".into())
///     .build()?;
/// let factor = ust_conversion_factor(UstContract::Zn, &note, date!(2008 - 12 - 01))?;
/// assert_eq!(factor, 0.8357);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn ust_conversion_factor(
    contract: UstContract,
    bond: &Bond,
    delivery_month: Date,
) -> Result<f64> {
    let coupon = bond.cashflow_spec.plain_fixed_rate()?.ok_or_else(|| {
        Error::Validation(format!(
            "bond '{}' has no level fixed coupon; the CME conversion factor is defined for fixed-coupon Treasuries",
            bond.id
        ))
    })?;
    if bond.cashflow_spec.frequency() != Tenor::semi_annual() {
        return Err(Error::Validation(format!(
            "bond '{}' does not pay semiannually; the CME conversion factor is defined for semiannual coupons",
            bond.id
        )));
    }
    if bond.has_exercise_rights() {
        return Err(Error::Validation(format!(
            "bond '{}' has exercise rights; the CME conversion factor is defined for noncallable Treasuries",
            bond.id
        )));
    }
    let month_start = delivery_month
        .replace_day(1)
        .map_err(|error| Error::Validation(format!("invalid delivery month date: {error}")))?;
    if bond.maturity <= month_start {
        return Err(Error::Validation(format!(
            "bond '{}' matures on {}, not after the delivery month start {month_start}",
            bond.id, bond.maturity
        )));
    }

    let coupon = finstack_quant_core::math::round_half_away(coupon * COUPONS_PER_UNIT, 0)?
        / COUPONS_PER_UNIT;
    let months_to_maturity = month_start.months_until(bond.maturity)?;
    let whole_years = f64::from(months_to_maturity / 12);
    let extra_months = months_to_maturity % 12;
    let z = if contract.rounds_to_quarter() {
        extra_months - extra_months % 3
    } else {
        extra_months
    };
    let (v, periods) = if z < 7 {
        (f64::from(z), 2.0 * whole_years)
    } else {
        (f64::from(z - 6), 2.0 * whole_years + 1.0)
    };

    let growth = 1.0 + NOTIONAL_COUPON / 2.0;
    let a = growth.powf(-v / 6.0);
    let b = coupon / 2.0 * (6.0 - v) / 6.0;
    let c = growth.powf(-periods);
    let d = coupon / NOTIONAL_COUPON * (1.0 - c);
    finstack_quant_core::math::round_half_away(a * (coupon / 2.0 + c + d) - b, 4)
}
