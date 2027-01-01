//! Yield discount-factor formulas and yield-to-maturity cashflow discounting.

use super::super::types::YieldCompounding;
use super::conventions::street_flow_times;
use crate::bond::Bond;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;

/// Discount factor from yield.
///
/// Computes the discount factor for a given yield, time, and compounding convention.
///
/// # Arguments
///
/// * `ytm` - Yield to maturity as decimal (e.g., 0.05 for 5%)
/// * `t` - Time in years from valuation date to cashflow date
/// * `comp` - Compounding convention (see [`YieldCompounding`])
/// * `bond_frequency` - Bond's coupon frequency (used for `Street` and `Moosmuller`)
///
/// # Compounding Formulas
///
/// | Convention | Formula |
/// |------------|---------|
/// | Simple | `1 / (1 + y * t)` |
/// | Annual | `(1 + y)^(-t)` |
/// | Periodic(m) | `(1 + y/m)^(-m*t)` |
/// | Continuous | `exp(-y*t)` |
/// | Street | `(1 + y/f)^(-f*t)` where f = frequency |
/// | Moosmuller | `1/(1 + y*w) * (1 + y/f)^(-(k-1))` (schedule-aware in pricing) |
///
/// # Errors
///
/// Returns `Err` if the bond frequency is invalid (zero periods).
///
/// # Negative Yields
///
/// Negative yields are supported for all compounding conventions. However:
/// - **Extreme negative yields** (< -50%) will log a warning as they often indicate
///   data or input errors.
/// - For periodic/annual compounding, yields more negative than `-m` (where `m` is
///   compounding frequency) would make `(1 + y/m)` negative, leading to `NaN` from
///   `powf`. Such cases return `Err`.
/// - Discount factors > 1.0 are mathematically valid for negative rates but unusual
///   in practice.
#[inline]
pub fn df_from_yield(
    ytm: f64,
    t: f64,
    comp: YieldCompounding,
    bond_frequency: finstack_quant_core::dates::Tenor,
) -> finstack_quant_core::Result<f64> {
    if t <= 0.0 {
        return Ok(1.0);
    }

    Ok(match comp {
        YieldCompounding::Rate(rate_comp) => {
            let df = rate_comp.df_from_rate(ytm, t)?;
            if !df.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{rate_comp} compounding base is non-positive for ytm={ytm}, t={t}"
                )));
            }
            df
        }
        YieldCompounding::Street => {
            let m = bond_frequency.payments_per_year()?.max(1.0);
            let base = 1.0 + ytm / m;
            if base <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Street compounding base (1 + y/m) = {} is non-positive for ytm={}, m={}",
                    base, ytm, m
                )));
            }
            base.powf(-m * t)
        }
        YieldCompounding::Moosmuller => {
            return Err(finstack_quant_core::Error::Validation(
                "Moosmüller discounting requires a dated coupon schedule anchor w; \
                 use price_from_moosmuller_ytm instead of context-free df_from_yield"
                    .to_string(),
            ));
        }
    })
}

/// Resolve the Moosmüller first-period length `w` in `(0, 1/m]` and whole-period
/// count `k = round((t - w) * m)` from the earliest strictly future cashflow
/// time `t_first` on a regular nominal grid of frequency `m`.
///
/// When a first coupon is zero or detached (including inside a short ex-coupon
/// window such as UK gilt 7 business days), `t_first` exceeds `1/m` by a full
/// skipped period; reducing strictly modulo `1/m` recovers the next contractual
/// coupon slot rather than folding it back to `k = 0` (VALUATIONS-BONDS-10 §5).
/// Callers with a [`Bond`] schedule should anchor `w` directly via
/// [`super::conventions::moosmuller_flow_times`].
#[inline]
pub(crate) fn moosmuller_anchor_and_k(t: f64, t_first: f64, m: f64) -> (f64, f64) {
    let n_full = (t_first * m).floor();
    let mut w = (t_first * m - n_full) / m;
    if w <= 1e-12 {
        w = 1.0 / m;
    }
    let k_minus_1 = if t <= w + 1e-12 {
        0.0
    } else {
        ((t - w) * m).round().max(0.0)
    };
    (w, k_minus_1)
}

/// Discount already measured bond cashflows under the selected yield convention.
///
/// # Arguments
///
/// * `flows` - Payment dates, elapsed year fractions, and signed currency amounts.
/// * `frequency` - Contractual coupon tenor used by Street and Moosmüller yields.
/// * `ytm` - Annual yield expressed as a decimal under `comp`.
/// * `comp` - Convention converting elapsed time and yield into discount factors.
pub(crate) fn price_from_ytm_timed(
    flows: &[(Date, f64, Money)],
    frequency: finstack_quant_core::dates::Tenor,
    ytm: f64,
    comp: YieldCompounding,
) -> finstack_quant_core::Result<f64> {
    price_from_ytm_timed_with_anchor(flows, frequency, ytm, comp, None)
}

/// Discount already measured bond cashflows under the selected yield convention,
/// honoring an explicit contractual Moosmüller first-period anchor `w` when
/// supplied by [`super::conventions::moosmuller_flow_times`].
pub(crate) fn price_from_ytm_timed_with_anchor(
    flows: &[(Date, f64, Money)],
    frequency: finstack_quant_core::dates::Tenor,
    ytm: f64,
    comp: YieldCompounding,
    moosmuller_w_override: Option<f64>,
) -> finstack_quant_core::Result<f64> {
    let m = frequency.payments_per_year()?.max(1.0);
    // Anchor Moosmüller `w` to the bond's contractual next-coupon slot when
    // supplied, otherwise reduce strictly modulo `1/m` (VALUATIONS-BONDS-10 §5).
    let moosmuller_w = if matches!(comp, YieldCompounding::Moosmuller) {
        moosmuller_w_override.or_else(|| {
            flows
                .iter()
                .map(|&(_, yf, _)| yf)
                .filter(|&yf| yf > 0.0)
                .reduce(f64::min)
                .map(|t_min| moosmuller_anchor_and_k(t_min, t_min, m).0)
        })
    } else {
        None
    };

    let mut pv = NeumaierAccumulator::new();
    for &(_date, t, amount) in flows {
        if t > 0.0 {
            let df = match (comp, moosmuller_w) {
                (YieldCompounding::Moosmuller, Some(w)) => {
                    let k_minus_1 = if t <= w + 1e-12 {
                        0.0
                    } else {
                        ((t - w) * m).round().max(0.0)
                    };
                    moosmuller_df(ytm, m, w, k_minus_1)?
                }
                _ => df_from_yield(ytm, t, comp, frequency)?,
            };
            pv.add(amount.amount() * df)?;
        }
    }
    pv.get_total()
}

/// Moosmüller discount factor of the coupon `k_minus_1` whole periods after
/// the first (simple-interest) period of length `w`.
///
/// ```text
/// DF_1 = 1 / (1 + y * w)
/// DF_k = 1 / (1 + y * w) * (1 + y / f)^{1-k}   for k ≥ 2
/// ```
///
/// `w` is the year fraction from settlement to the next coupon and `f` is `m`.
pub(crate) fn moosmuller_df(
    ytm: f64,
    m: f64,
    w: f64,
    k_minus_1: f64,
) -> finstack_quant_core::Result<f64> {
    let simple_denom = 1.0 + ytm * w;
    if simple_denom <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Moosmüller simple-interest denom (1 + y*w) = {simple_denom} is non-positive for ytm={ytm}, w={w}"
        )));
    }
    let df_simple = 1.0 / simple_denom;
    if k_minus_1 <= 0.0 {
        return Ok(df_simple);
    }
    let periodic_base = 1.0 + ytm / m;
    if periodic_base <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Moosmüller periodic base (1 + y/m) = {periodic_base} is non-positive for ytm={ytm}, m={m}"
        )));
    }
    Ok(df_simple * periodic_base.powf(-k_minus_1))
}

/// Price from Moosmüller yield anchored to the bond's contractual next-coupon
/// slot (VALUATIONS-BONDS-10 §5).
///
/// # Arguments
///
/// * `bond` - Bond supplying the regular contractual coupon grid and day count.
/// * `flows` - Dated signed bond cashflows to discount; flows on or before
///   `as_of` are excluded.
/// * `as_of` - Yield settlement date from which cashflows discount.
/// * `ytm` - Annual Moosmüller yield as a decimal.
pub fn price_from_moosmuller_ytm(
    bond: &Bond,
    flows: &[(Date, Money)],
    as_of: Date,
    ytm: f64,
) -> finstack_quant_core::Result<f64> {
    let (timed, w) = super::conventions::moosmuller_flow_times(bond, flows, as_of)?;
    price_from_ytm_timed_with_anchor(
        &timed,
        bond.cashflow_spec.frequency(),
        ytm,
        YieldCompounding::Moosmuller,
        Some(w),
    )
}

/// Price from ytm (using Street convention).
///
/// # Arguments
///
/// * `bond` - Bond supplying coupon day count and frequency conventions.
/// * `flows` - Dated signed bond cashflows to discount; flows on or before
///   `as_of` are excluded.
/// * `as_of` - Yield settlement/valuation date from which cashflows discount.
/// * `ytm` - Annual Street-compounded yield to maturity as a decimal.
pub fn price_from_ytm(
    bond: &Bond,
    flows: &[(Date, Money)],
    as_of: Date,
    ytm: f64,
) -> finstack_quant_core::Result<f64> {
    let (timed, compounding) = street_flow_times(bond, flows, as_of)?;
    price_from_ytm_timed(&timed, bond.cashflow_spec.frequency(), ytm, compounding)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::CashflowSpec;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::math::Compounding;
    use time::macros::date;

    #[test]
    fn price_from_ytm_act_act_isma() {
        let issue = date!(2025 - 01 - 01);
        let bond = Bond::builder()
            .id("ICMA-PAR".into())
            .issue_date(issue)
            .maturity(date!(2026 - 01 - 01))
            .notional(Money::from((100_i64, Currency::USD)))
            .cashflow_spec(
                CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::ActActIsma).unwrap(),
            )
            .quote_compounding(Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .attributes(Default::default())
            .build()
            .unwrap();
        let flows = bond
            .pricing_dated_cashflows(&MarketContext::new(), issue)
            .unwrap();
        let price = price_from_ytm(&bond, &flows, issue, 0.05).expect("ACT/ACT ICMA price");
        // Two regular ICMA periods at the 5% coupon yield price at par.
        assert!((price - 100.0).abs() < 1e-10);
    }

    #[test]
    fn timed_cashflow_discounting() {
        let annual = YieldCompounding::Rate(Compounding::Periodic(std::num::NonZeroU32::MIN));
        let continuous = YieldCompounding::Rate(Compounding::Continuous);
        let frequency = Tenor::annual();
        let cash = Money::from((100_i64, Currency::USD));
        let future = date!(2026 - 01 - 01);
        let paid = (date!(2024 - 01 - 01), 0.0, cash);
        let act365 = (future, 1.0, cash);
        let act360 = (future, 1.0138888888888888, cash);
        // USD 100 one year ahead. Offline annual and continuous discount
        // factors, including a 365-day ACT/360 span. Allow f64 roundoff.
        for (flows, rate, comp, expected) in [
            (&[act365][..], 0.05, annual, 95.23809523809524),
            (&[paid, act365], 0.05, annual, 95.23809523809524),
            (&[], 0.05, annual, 0.0),
            (&[act365], 0.0, annual, 100.0),
            (&[act360], 0.05, annual, 95.17357984551467),
            (&[act365], 0.05, continuous, 95.1229424500714),
        ] {
            let price = price_from_ytm_timed(flows, frequency, rate, comp).unwrap();
            assert!((price - expected).abs() < 1e-10);
        }

        // Exercise date <= as_of filtering directly through price_from_ytm.
        let as_of = date!(2025 - 01 - 01);
        let bond = Bond::builder()
            .id("PAST-FLOW-YTM".into())
            .notional(cash)
            .issue_date(date!(2024 - 01 - 01))
            .maturity(future)
            .cashflow_spec(CashflowSpec::fixed(0.05, frequency, DayCount::Act365F).unwrap())
            .quote_compounding(Compounding::Periodic(std::num::NonZeroU32::MIN))
            .discount_curve_id("USD-OIS".into())
            .attributes(Default::default())
            .build()
            .unwrap();
        let dated_flows = vec![(date!(2024 - 01 - 01), cash), (future, cash)];
        let ytm_price = price_from_ytm(&bond, &dated_flows, as_of, 0.05).unwrap();
        assert!((ytm_price - 95.23809523809524).abs() < 1e-10);
    }
}
