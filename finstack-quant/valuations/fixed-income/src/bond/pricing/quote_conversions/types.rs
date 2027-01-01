use finstack_quant_core::Result;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use serde::{Deserialize, Serialize};

/// Full quote set produced by the quote engine; the return value of
/// [`compute_quotes`](super::compute_quotes).
///
/// - Prices are returned both in currency and as % of par.
/// - All yields and spreads are decimal (`0.01 = 100bp`).
/// - Every optional field is `None` when it does not apply to the bond or its
///   metric has no finite value, so an infinite or NaN value never crosses the
///   wire; JSON writes `None` as `null`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BondQuoteSet {
    /// Clean price in the bond's currency, for the whole position.
    pub clean_price_currency: f64,
    /// Clean price as percentage of the principal outstanding at the quote date
    /// (`99.5` = 99.5%): the unpaid balance of an amortizing bond, the accreted
    /// balance of a PIK bond.
    pub clean_price_pct: f64,
    /// Dirty price at the quote date in the bond's currency, for the whole
    /// position: clean price plus accrued interest to the quote date.
    pub dirty_price_currency: f64,
    /// Street yield to maturity (decimal), compounded at the coupon frequency.
    pub ytm: Option<f64>,
    /// Yield to worst across every call, put and maturity exit (decimal).
    pub ytw: Option<f64>,
    /// Z-spread over the discount curve (decimal). On a bond with exercise
    /// rights it discounts the worst exit's flows.
    pub z_spread: Option<f64>,
    /// Discount margin (decimal). `None` unless the bond has floating coupons.
    pub discount_margin: Option<f64>,
    /// Option-adjusted spread (decimal), from the bond's tree model.
    pub oas: Option<f64>,
    /// Asset swap spread at a price of par (decimal): the coupon less the par
    /// swap rate, independent of the quote. `None` unless the bond has a fixed
    /// coupon and no custom cashflows, or custom cashflows with a floating
    /// specification. Also `None` on an amortizing or PIK bond, which a swap
    /// with a constant notional does not hedge.
    pub asw_par: Option<f64>,
    /// Par-par asset swap spread at the quoted price (decimal), as on a
    /// Bloomberg ASW screen. `None` under the same rule as
    /// `asw_par`, including on a plain floating-rate note, which the `asw_market`
    /// metric alone would still value.
    pub asw_market: Option<f64>,
    /// I-spread (decimal): the yield less the swap par rate. On a bond with
    /// exercise rights the yield and horizon are the worst exit's.
    pub i_spread: Option<f64>,
    /// Japanese simple yield (単利, decimal). `None` unless the coupon is fixed.
    pub japanese_simple_yield: Option<f64>,
    /// Moosmüller yield to maturity (decimal): simple interest to the next
    /// coupon, then periodic compounding.
    pub moosmuller_ytm: Option<f64>,
}

impl BondQuoteSet {
    /// Export the quote set as a one-row [`TableEnvelope`], one column per field
    /// in declaration order.
    ///
    /// `clean_price_currency`, `clean_price_pct` and `dirty_price_currency` are
    /// float columns; every optional quote is a nullable float column holding
    /// null where the quote does not apply. Units are the fields'.
    ///
    /// # Errors
    ///
    /// Returns a validation error if column names or row counts are inconsistent.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let float =
            |name: &str, value: f64| TableColumn::new(name, TableColumnData::Float64(vec![value]));
        let nullable = |name: &str, value: Option<f64>| {
            TableColumn::new(name, TableColumnData::NullableFloat64(vec![value]))
        };
        TableEnvelope::new(
            vec![
                float("clean_price_currency", self.clean_price_currency),
                float("clean_price_pct", self.clean_price_pct),
                float("dirty_price_currency", self.dirty_price_currency),
                nullable("ytm", self.ytm),
                nullable("ytw", self.ytw),
                nullable("z_spread", self.z_spread),
                nullable("discount_margin", self.discount_margin),
                nullable("oas", self.oas),
                nullable("asw_par", self.asw_par),
                nullable("asw_market", self.asw_market),
                nullable("i_spread", self.i_spread),
                nullable("japanese_simple_yield", self.japanese_simple_yield),
                nullable("moosmuller_ytm", self.moosmuller_ytm),
            ],
            Default::default(),
        )
    }
}

/// Yield Compounding enumeration.
///
/// Defines how yield-to-maturity is compounded when calculating present values.
/// Plain rate bases reuse the canonical core [`Compounding`]; the remaining
/// variants are schedule-aware bond conventions core cannot express.
///
/// # Market Standard Conventions
///
/// | Convention | Use Case | Formula |
/// |------------|----------|---------|
/// | `Street` | Most secondary market trading | `(1 + y/f)^(-f*t)` |
/// | `Rate(Simple)` | Money market instruments | `1/(1 + y*t)` |
/// | `Rate(Annual)` | Annual bond yields | `(1 + y)^(-t)` |
/// | `Rate(Periodic(m))` | Explicit periods per year | `(1 + y/m)^(-m*t)` |
/// | `Rate(Continuous)` | Theoretical/academic | `exp(-y*t)` |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum YieldCompounding {
    /// A plain rate basis from the canonical core [`Compounding`].
    Rate(Compounding),

    /// Street convention: periodic compounding aligned with bond's coupon frequency.
    ///
    /// This is the standard convention for secondary market bond trading.
    /// Formula: `DF = (1 + y/f)^(-f*t)` where `f` is coupon frequency.
    Street,

    /// Moosmüller: simple interest to the next coupon, then periodic compounding.
    ///
    /// ```text
    /// PV = 1/(1 + y*w) * [CF_1 + Σ_{k≥2} CF_k / (1 + y/f)^{k-1}]
    /// ```
    ///
    /// `w` is the year fraction from settlement to the next coupon (bond day
    /// count) and `f` is coupon frequency. Used by the `moosmuller_ytm` metric.
    /// Street `ytm` is unchanged.
    ///
    /// On a coupon date `w = 1/f`, so the simple factor is absorbed into
    /// periodic compounding and the discount factors match [`Self::Street`].
    Moosmuller,
}

/// One candidate early-exit for yield-to-worst enumeration.
///
/// Represents a single admissible exercise date and the corresponding clean
/// redemption price expressed as a percentage of par (e.g. `103.0` for 103%).
#[derive(Debug, Clone)]
pub(crate) struct ExitCandidate {
    /// Whether the exit is an issuer call, a holder put or contractual maturity.
    pub(crate) kind: super::WorkoutExitKind,
    /// The exact admissible exercise date, clipped to
    /// `[as_of, bond.maturity]`.
    pub(crate) date: finstack_quant_core::dates::Date,
    /// Clean redemption price as percent of par (e.g. `103.0` for 103%).
    pub(crate) price_pct_of_par: f64,
    /// Deterministic make-whole term retained for issuer-call candidates.
    pub(crate) make_whole: Option<crate::bond::MakeWholeSpec>,
}
