use super::MetricId;
use std::borrow::Cow;

#[allow(non_upper_case_globals)] // PascalCase names for metric ID constants
impl MetricId {
    // Bond Metrics

    /// Settlement amount in native currency including accrued interest.
    pub const DirtyPrice: Self = Self(Cow::Borrowed("dirty_price"));

    /// Settlement amount in native currency excluding accrued interest.
    pub const CleanPrice: Self = Self(Cow::Borrowed("clean_price"));

    /// Clean quote excluding accrued interest, per 100 of bond issue face
    /// or current structured-credit face.
    pub const CleanPricePct: Self = Self(Cow::Borrowed("clean_price_pct"));

    /// Dirty quote including accrued interest, per 100 of bond issue face
    /// or current structured-credit face.
    pub const DirtyPricePct: Self = Self(Cow::Borrowed("dirty_price_pct"));

    /// Delivery conversion factor for futures with deliverable baskets.
    pub const ConversionFactor: Self = Self(Cow::Borrowed("conversion_factor"));

    /// Clean price of a bond future's cheapest deliverable less futures price
    /// times conversion factor, in points per 100 face.
    pub const GrossBasis: Self = Self(Cow::Borrowed("gross_basis"));

    /// Gross basis of a bond future's cheapest deliverable less its carry to
    /// delivery, in points per 100 face. Zero at the model futures price.
    pub const NetBasis: Self = Self(Cow::Borrowed("net_basis"));

    /// Implied repo rate of a bond future's cheapest deliverable: the simple
    /// annual rate at which buying the bond and delivering it breaks even.
    pub const ImpliedRepo: Self = Self(Cow::Borrowed("implied_repo"));

    /// Accrued interest since last coupon payment
    pub const Accrued: Self = Self(Cow::Borrowed("accrued"));

    /// Yield to maturity
    pub const Ytm: Self = Self(Cow::Borrowed("ytm"));

    /// Street yield to maturity on the straight bond at the original bond's OAS.
    pub const OptionFreeYtm: Self = Self(Cow::Borrowed("option_free_ytm"));

    /// Yield to worst
    pub const Ytw: Self = Self(Cow::Borrowed("ytw"));

    /// Japanese simple yield (単利) using ACT/365F remaining life.
    pub const JapaneseSimpleYield: Self = Self(Cow::Borrowed("japanese_simple_yield"));

    /// Moosmüller yield to maturity (simple first period, then periodic).
    pub const MoosmullerYtm: Self = Self(Cow::Borrowed("moosmuller_ytm"));

    /// Money multiple (MOIC) to maturity from the issue date: total
    /// distributions / invested capital.
    pub const Moic: Self = Self(Cow::Borrowed("moic"));

    /// Minimum `moic` over maturity and every call and put exit.
    pub const MoicToWorst: Self = Self(Cow::Borrowed("moic_to_worst"));

    /// Effective annual return (ACT/365F) of buying the bond at its invoice
    /// price on the settlement date and holding it to maturity.
    pub const Xirr: Self = Self(Cow::Borrowed("xirr"));

    /// Minimum `xirr` over maturity and every call and put exit.
    pub const XirrToWorst: Self = Self(Cow::Borrowed("xirr_to_worst"));

    // Loan Metrics

    /// Loan yield to first call, as a decimal.
    pub const Ytc: Self = Self(Cow::Borrowed("ytc"));

    /// Loan yield to a par repayment two years after settlement, as a decimal.
    /// Unavailable when that date is after maturity.
    pub const Yt2y: Self = Self(Cow::Borrowed("yt2y"));

    /// Loan yield to a par repayment three years after settlement, as a decimal.
    /// Unavailable when that date is after maturity.
    pub const Yt3y: Self = Self(Cow::Borrowed("yt3y"));

    /// Loan yield to a par repayment four years after settlement, as a decimal.
    /// Unavailable when that date is after maturity.
    pub const Yt4y: Self = Self(Cow::Borrowed("yt4y"));

    /// Loan cash-cost all-in rate (cash interest plus fees over time-weighted
    /// outstanding), as an annual decimal.
    pub const AllInRate: Self = Self(Cow::Borrowed("all_in_rate"));

    /// Effective interest rate that amortizes a loan's OID and fees, as a decimal.
    pub const OidEirRate: Self = Self(Cow::Borrowed("oid_eir_rate"));

    /// Effective interest rate adjustment (total OID and fee amortization) of
    /// a loan under its effective interest rate, in the facility currency.
    pub const EffectiveInterestAdjustment: Self =
        Self(Cow::Borrowed("effective_interest_adjustment"));

    // Convertible Metrics

    /// Convertible conversion value over notional (`1.0` is par).
    pub const Parity: Self = Self(Cow::Borrowed("parity"));

    /// Convertible price over conversion value, less one, as a decimal.
    pub const ConversionPremium: Self = Self(Cow::Borrowed("conversion_premium"));

    /// Immediate conversion value of a convertible position, in currency.
    pub const ConversionValue: Self = Self(Cow::Borrowed("conversion_value"));

    /// Value of a convertible's coupons and principal with no conversion or
    /// exercise rights, in currency.
    pub const BondFloor: Self = Self(Cow::Borrowed("bond_floor"));

    /// Macaulay duration
    pub const DurationMac: Self = Self(Cow::Borrowed("duration_mac"));

    /// Modified duration under the instrument's quoted yield convention.
    ///
    /// Measures first-order percentage price sensitivity to a small change in
    /// yield, approximately `-dP/P / dy`.
    ///
    /// Units: years.
    ///
    /// # Note
    ///
    /// Distinct from `Dv01` and `YieldDv01`, which convert sensitivity into
    /// currency change for a 1bp move.
    pub const DurationMod: Self = Self(Cow::Borrowed("duration_mod"));

    /// Effective duration computed by parallel curve bumps with cashflow
    /// re-projection (for rate-dependent instruments such as agency MBS).
    ///
    /// Units: years.
    pub const EffectiveDuration: Self = Self(Cow::Borrowed("effective_duration"));

    /// Effective convexity computed by parallel curve bumps with cashflow
    /// re-projection (for rate-dependent instruments such as agency MBS).
    ///
    /// Units: dimensionless (annualized second derivative divided by price).
    pub const EffectiveConvexity: Self = Self(Cow::Borrowed("effective_convexity"));

    /// Yield-basis DV01 for bonds and other yield-quoted fixed-income instruments.
    ///
    /// Measures the dollar price change for a 1bp change in the instrument's own
    /// quoted yield convention, rather than a parallel bump of the market curve.
    pub const YieldDv01: Self = Self(Cow::Borrowed("yield_dv01"));

    /// Bond-style convexity under the instrument's yield convention.
    ///
    /// Measures the second-order sensitivity of price to changes in quoted yield.
    ///
    /// Units: years squared under standard bond-convexity conventions unless a
    /// more specific instrument doc says otherwise.
    ///
    /// # Note
    ///
    /// Distinct from `IrConvexity`, which is used for swap/rates contexts.
    pub const Convexity: Self = Self(Cow::Borrowed("convexity"));

    // Spread Metrics

    /// Z-spread - Zero-vol spread
    pub const ZSpread: Self = Self(Cow::Borrowed("z_spread"));

    /// OAS - Option-adjusted spread (decimal; 0.01 = 100 bp): the whole spread over
    /// the risk-free curve after the instrument's options, credit risk included, on
    /// the instrument's quote compounding (semiannual on an agency MBS)
    pub const Oas: Self = Self(Cow::Borrowed("oas"));

    /// Implied hazard spread: constant additive annual intensity shift on the
    /// issuer's hazard curve (in the curve's native clock) that reproduces the
    /// quoted price while recomputing survival, recovery, and conditional drift.
    ///
    /// Distinct from [`Self::Oas`], which solves a cash-only spread over the
    /// risk-free curve without reading an issuer hazard curve or recovery.
    ///
    /// Units: decimal annual intensity shift (`0.01` = 100 bp).
    pub const ImpliedHazardSpread: Self = Self(Cow::Borrowed("implied_hazard_spread"));

    /// Embedded option value for callable/putable bonds (in currency units)
    ///
    /// For callable bonds: P_callable - P_straight (negative holder value)
    /// For putable bonds: P_putable - P_straight (positive holder value)
    /// Returns 0 for bonds without embedded options.
    pub const EmbeddedOptionValue: Self = Self(Cow::Borrowed("embedded_option_value"));

    /// I-spread - Yield over interpolated swap curve
    pub const ISpread: Self = Self(Cow::Borrowed("i_spread"));

    /// G-spread: yield over the par yield of a named government discount curve.
    ///
    /// A working convention, pending the desk's benchmark decision: the same
    /// yield and horizon as [`Self::ISpread`], with the par rate read from the
    /// curve the bond names in `model_config.government_curve_id`. The par rate
    /// interpolates that curve at the horizon; no on-the-run bond is selected.
    /// No named curve is an error, never a fallback to the discount curve.
    ///
    /// Units: decimal spread (0.01 = 100 bp).
    pub const GSpread: Self = Self(Cow::Borrowed("g_spread"));

    /// Discount margin for floating-rate bonds (decimal; 0.01 = 100 bp)
    pub const DiscountMargin: Self = Self(Cow::Borrowed("discount_margin"));

    /// Loan discount margin to a par repayment three years after settlement
    /// (decimal; 0.01 = 100 bp), the market quote for a loan expected to be
    /// refinanced. Unavailable when that date is after maturity.
    pub const Dm3y: Self = Self(Cow::Borrowed("dm3y"));

    /// Loan discount margin to a par repayment four years after settlement
    /// (decimal; 0.01 = 100 bp). Unavailable when that date is after maturity.
    pub const Dm4y: Self = Self(Cow::Borrowed("dm4y"));

    /// Chance that the issuer or borrower calls the instrument (decimal).
    ///
    /// This chance, [`Self::DefaultProbability`] and
    /// [`Self::MaturityProbability`] exclude each other and add to one. They
    /// follow the decisions that price the instrument at its quote, so they
    /// belong to the pricing measure and are not forecasts.
    pub const CallProbability: Self = Self(Cow::Borrowed("call_probability"));

    /// Chance that the instrument defaults before it is called or matures
    /// (decimal, pricing measure).
    pub const DefaultProbability: Self = Self(Cow::Borrowed("default_probability"));

    /// Chance that the instrument is repaid at maturity (decimal, pricing
    /// measure).
    pub const MaturityProbability: Self = Self(Cow::Borrowed("maturity_probability"));

    /// Expected time of the call given that the instrument is called, in years
    /// of 365 days from the valuation date. Unavailable when it is never called.
    pub const ExpectedCallTime: Self = Self(Cow::Borrowed("expected_call_time"));

    /// Expected time until the instrument is called, defaults or matures, in
    /// years of 365 days from the valuation date. It is not weighted by
    /// principal, so it differs from a weighted average life when principal
    /// amortizes.
    pub const ExpectedLife: Self = Self(Cow::Borrowed("expected_life"));

    /// Par asset swap spread at a price of par: the coupon less the par
    /// swap rate on the bond's fixed-leg schedule (or, with an ASW forward curve, the
    /// fixed leg against the projected floating leg). It does not read the
    /// market quote. For the par-par spread at the bond's market price, as on a
    /// Bloomberg ASW screen, use `ASWMarket`. An amortizing or PIK bond is an
    /// error: the swap notional is constant.
    pub const ASWPar: Self = Self(Cow::Borrowed("asw_par"));

    /// Par-par asset swap spread at the bond's market price (the quote when one
    /// is set, otherwise the model price): the running coupon-against-par term
    /// plus the upfront `1 - dirty/notional`, both over the floating annuity.
    /// An amortizing or PIK bond is an error: the swap notional is constant.
    pub const ASWMarket: Self = Self(Cow::Borrowed("asw_market"));

    // Basket/ETF Metrics

    /// Number of constituents in the basket
    pub const ConstituentCount: Self = Self(Cow::Borrowed("constituent_count"));

    // Inflation-Linked Bond Metrics

    /// Real yield (inflation-adjusted)
    pub const RealYield: Self = Self(Cow::Borrowed("real_yield"));

    /// Inflation index ratio
    pub const IndexRatio: Self = Self(Cow::Borrowed("index_ratio"));

    /// Real duration (inflation-adjusted duration)
    pub const RealDuration: Self = Self(Cow::Borrowed("real_duration"));

    /// Breakeven inflation rate
    pub const BreakevenInflation: Self = Self(Cow::Borrowed("breakeven_inflation"));

    // Private Equity / Private Markets Fund Metrics

    /// LP (Limited Partner) internal rate of return.
    ///
    /// Units: decimal annualized IRR.
    pub const LpIrr: Self = Self(Cow::Borrowed("lp_irr"));

    /// Total GP (General Partner) carry paid through the waterfall.
    ///
    /// Units: currency (formerly misregistered as
    /// `gp_irr` despite returning a dollar amount).
    pub const GpCarryTotal: Self = Self(Cow::Borrowed("gp_carry_total"));

    /// LP distributions to paid-in capital (DPI).
    ///
    /// Units: ratio multiple (`0.75 = 0.75x`).
    pub const DpiLp: Self = Self(Cow::Borrowed("dpi_lp"));

    /// LP total value to paid-in capital (TVPI), net of GP carry:
    /// `(realized LP distributions + residual value) / paid-in capital`.
    ///
    /// Units: ratio multiple (`1.40 = 1.4x`).
    pub const TvpiLp: Self = Self(Cow::Borrowed("tvpi_lp"));

    /// Accrued carry amount for the GP.
    ///
    /// Units: currency.
    pub const CarryAccrued: Self = Self(Cow::Borrowed("carry_accrued"));

    // DCF / Corporate Valuation Metrics

    /// Enterprise value (present value of all operating cashflows + terminal value)
    pub const EnterpriseValue: Self = Self(Cow::Borrowed("enterprise_value"));

    /// Equity value (enterprise value less net debt)
    pub const EquityValue: Self = Self(Cow::Borrowed("equity_value"));

    /// Present value of terminal value
    pub const TerminalValuePV: Self = Self(Cow::Borrowed("terminal_value_pv"));

    // VaR Metrics

    /// Historical Value-at-Risk (95% confidence by default)
    pub const HVar: Self = Self(Cow::Borrowed("hvar"));

    /// Expected Shortfall / Conditional VaR (CVaR)
    pub const ExpectedShortfall: Self = Self(Cow::Borrowed("expected_shortfall"));

    // Dollar Roll / TBA Carry Metrics

    /// Implied financing rate from dollar roll drop (annualized, ACT/360).
    pub const ImpliedFinancingRate: Self = Self(Cow::Borrowed("implied_financing_rate"));

    /// Roll specialness vs. repo rate (basis points).
    pub const RollSpecialness: Self = Self(Cow::Borrowed("roll_specialness"));
}
