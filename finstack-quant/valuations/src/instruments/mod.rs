//! Financial instruments for pricing, risk, and cashflow analysis.
//!
//! This module provides 50+ instrument types across fixed income, rates, credit,
//! equity, FX, commodities, and exotic options. All instruments implement the
//! `Instrument` trait for unified pricing and risk metric computation.
//!
//! # Documentation Rules For Instrument APIs
//!
//! Instrument docs should make these contracts explicit:
//!
//! - **Use typed rates when the example is about meaning, not convenience**.
//!   Raw literals such as `0.05` are only appropriate when the doc explicitly says
//!   the value is a decimal annual rate.
//! - **Document curve roles and conventions near the constructor**. If an
//!   instrument depends on discount, forward, credit, dividend, or volatility
//!   inputs, its public docs should say which identifiers are required and how
//!   they are interpreted.
//! - **Separate contractual terms from portfolio economics**. Instrument docs
//!   should describe cashflows and market conventions; funding, trade price, and
//!   book-level effects belong in higher-level APIs unless the instrument exposes
//!   them directly.
//!
//! # Organization
//!
//! Instruments are organized by asset class:
//!
//! - `fixed_income`: Bonds, loans, MBS, CMOs, structured credit
//! - `rates`: Swaps, caps/floors, swaptions, deposits, repos
//! - `credit_derivatives`: CDS, indices, tranches, options
//! - `equity`: Options, variance swaps, TRS, DCF, private markets
//! - `fx`: Spots, forwards, swaps, options, barriers, quantos
//! - `commodity`: Forwards, swaps, options
//! - `exotics`: Asian, barrier, lookback, basket options
//! - `composite`: Cross-asset baskets, spreads, and synthetics with frozen quantities
//!
//! # Core Trait
//!
//! All instruments implement `Instrument`, providing:
//! - `id()`: Unique instrument identifier
//! - `key()`: Type classification for pricer dispatch
//! - `value()`: Fast NPV calculation
//! - `price_with_metrics()`: NPV plus risk metrics (DV01, Greeks, etc.)
//! - `cashflow_schedule()`: Canonical future-dated waterfall schedule
//! - `dated_cashflows()`: Derived flattened `(Date, Money)` convenience view
//!
//! Cashflow policy is now universal across instruments. Deterministic products
//! emit contractual or projected schedules, while contingent or exhausted
//! products still return an explicit empty schedule tagged with metadata that
//! distinguishes `Placeholder` from `NoResidual`.
//!
//! # Quick Example
//!
//! ```rust
//! use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
//! use finstack_quant_valuations::instruments::Instrument;
//! use finstack_quant_core::currency::Currency;
//! use finstack_quant_core::money::Money;
//! use finstack_quant_core::dates::create_date;
//! use time::Month;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let issue = create_date(2025, Month::January, 15)?;
//! let maturity = create_date(2030, Month::January, 15)?;
//!
//! let bond = Bond::fixed(
//!     "US-TREASURY-5Y",
//!     Money::from((1_000_000_i64, Currency::USD)),
//!     finstack_quant_core::types::Rate::from_percent(4.5).expect("valid rate fixture"),
//!     issue,
//!     maturity,
//!     finstack_quant_core::dates::StubKind::None,
//!     "USD-OIS",
//! )?;
//!
//! // Access via Instrument trait
//! assert_eq!(bond.id(), "US-TREASURY-5Y");
//! # Ok(())
//! # }
//! ```
//!
//! # API Layers
//!
//! - **Public**: `finstack_quant_valuations::instruments::*` — instrument types, shared traits
//!   (`Instrument`, ...), parameter types, and the `pricing`
//!   submodule for shared pricing infrastructure (`overnight_conventions`, `hw1f_params`, `term_fixings`).
//! - **Framework**: the trait, options, parameters, `lifecycle`, and `pricing`
//!   helpers are defined in `finstack-quant-valuations-core` and re-exported here
//!   unchanged.
//!
//! # Supported Instrument Types
//!
//! ## Fixed Income
//! | Type | Description |
//! |------|-------------|
//! | `Bond` | Fixed/floating-rate bonds with embedded options |
//! | `InflationLinkedBond` | TIPS, index-linked gilts |
//! | `ConvertibleBond` | Bonds with equity conversion |
//! | `TermLoan` | Bilateral term loans |
//! | `RevolvingCredit` | Revolving credit facilities |
//! | `AssetBackedFacility` | Warehouse lines against collateral pools |
//! | `StructuredCredit` | ABS, CLO, RMBS, CMBS |
//! | `AgencyMbsPassthrough` | Agency MBS pass-throughs |
//! | `AgencyCmo` | Collateralized mortgage obligations |
//!
//! ## Interest Rates
//! | Type | Description |
//! |------|-------------|
//! | `InterestRateSwap` | Plain vanilla IRS |
//! | `BasisSwap` | Floating-for-floating swaps |
//! | `Swaption` | Options on swaps |
//! | `CapFloor` | Caps, floors, collars |
//! | `Deposit` | Money market deposits |
//! | `Repo` | Repurchase agreements |
//!
//! ## Credit Derivatives
//! | Type | Description |
//! |------|-------------|
//! | `CreditDefaultSwap` | Single-name CDS |
//! | `CdsIndex` | Credit indices (CDX, iTraxx) |
//! | `CdsTranche` | Synthetic CDO tranches |
//! | `CdsOption` | Options on CDS spreads |
//!
//! ## Equity & FX
//! | Type | Description |
//! |------|-------------|
//! | `EquityOption` | Vanilla equity options |
//! | `FxOption` | FX options (Garman-Kohlhagen) |
//! | `VarianceSwap` | Variance/volatility swaps |
//! | `FxSwap` | FX forwards and swaps |
//!
//! ## Composite
//! | Type | Description |
//! |------|-------------|
//! | `CompositeInstrument` | Cross-asset basket or synthetic with frozen quantities |
//!
//! # See Also
//!
//! - [`crate::instruments::Instrument`] for the core instrument trait
//! - [`finstack_quant_core::types::Attributes`] for tagging and scenario selection
//! - [`crate::pricer`] for pricing registry and dispatch
//! - [`crate::metrics`] for risk metric calculations
//!
//! # References
//!
//! - Day-count and schedule conventions: `docs/REFERENCES.md#isda-2006-definitions`
//! - Bond-market accrued-interest conventions: `docs/REFERENCES.md#icma-rule-book`
//! - Fixed-income risk and hedging intuition: `docs/REFERENCES.md#tuckman-serrat-fixed-income`

pub use finstack_quant_valuations_core::instruments::*;

// Cross-family instruments owned by the umbrella crate.
pub(crate) mod basket;
pub(crate) mod levered_real_estate;

/// Commodity derivatives.
pub mod commodity {
    pub use finstack_quant_valuations_exotics::commodity::*;
}
/// Generic cross-asset composite and synthetic instruments.
pub mod composite;
/// Credit derivatives: CDS and related instruments.
pub mod credit_derivatives {
    pub use finstack_quant_valuations_credit::{
        CdsDateRegime, CreditParams, PremiumLegSpec, ProtectionLegSpec, cds, cds_index, cds_option,
        cds_tranche, constants,
    };
}
/// Equity instruments and equity derivatives.
pub mod equity {
    pub use finstack_quant_valuations_equity::{
        EquityPathModel, EquityUnderlyingParams, autocallable, cliquet_option, dcf_equity,
        equity_future, equity_future_option, equity_option, equity_total_return_future, equity_trs,
        private_markets_fund, spot, variance_swap, vol_index_future, vol_index_future_option,
    };

    /// Real estate assets and levered real-estate equity.
    pub mod real_estate {
        pub use crate::instruments::levered_real_estate::*;
        pub use finstack_quant_valuations_equity::real_estate::*;
    }
}
/// Exotic and path-dependent options.
pub mod exotics {
    pub use finstack_quant_valuations_exotics::exotics::*;

    /// Multi-underlying basket instruments.
    pub mod basket {
        pub use crate::instruments::basket::*;
    }
}
/// Fixed income instruments: bonds, loans, MBS, and structured products.
pub mod fixed_income {
    pub use finstack_quant_valuations_fixed_income::{
        AntiDilutionPolicy, BarrierCrossing, BondConvention, BondQuoteInput, CalibrationParameter,
        ConversionEvent, ConversionPolicy, ConversionSpec, DilutionEvent, DividendAdjustment,
        IndexUnderlyingParams, MertonMcCalibrationSpec, MertonMcConfig, PikMode, PikSchedule,
        PriceTrigger, bond, bond_future, convertible, dollar_roll, fi_trs, inflation_linked_bond,
        loan_quotes, loan_terms, mbs_passthrough, revolving_credit, tba, term_loan,
    };
    pub use finstack_quant_valuations_structured_credit::{
        asset_backed_facility, cmo, structured_credit,
    };
}
/// FX instruments and FX derivatives.
pub mod fx {
    pub use finstack_quant_valuations_fx::{
        FxSpotBasis, NdfQuoteConvention, fx_barrier_option, fx_digital_option, fx_forward,
        fx_future, fx_future_option, fx_option, fx_spot, fx_swap, fx_touch_option,
        fx_variance_swap, ndf, quanto_option,
    };
}
/// Interest rate derivatives and money market instruments.
pub mod rates {
    pub use finstack_quant_valuations_rates::{
        FixedLegSpec, FloatLegSpec, VolatilityModel, add_payment_delay, basis_swap, cap_floor,
        cms_option, cms_spread_option, cms_swap, deposit, fra, inflation_cap_floor, inflation_swap,
        ir_future, ir_future_option, irs, repo, schedule_pv_raw, simple_average_unsupported,
        swaption, vol_resolution, xccy_swap,
    };
}

pub mod json_loader;
