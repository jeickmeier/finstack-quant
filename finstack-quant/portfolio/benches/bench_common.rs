//! Shared fixtures for portfolio benchmarks.
//!
//! Include this file in each benchmark via:
//! ```rust
//! #[path = "bench_common.rs"]
//! mod bench_common;
//! ```

#![allow(dead_code, unused_imports, clippy::expect_used, clippy::unwrap_used)]

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::ScheduleParams;
use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::VolatilityClock;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DateExt, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    InflationExpectedRelease, InflationIndex, InflationLag, InflationObservation, MarketScalar,
    ScalarTimeSeries, SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, CreditIndexData, DiscountCurve, ForwardCurve, HazardCurve, InflationCurve,
};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::math::stats::RealizedVarMethod;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, FxProvider};
use finstack_quant_core::types::Attributes;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::SettlementType;
use finstack_quant_valuations::instruments::credit_derivatives::CreditParams;
use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTrancheParams;
use finstack_quant_valuations::instruments::credit_derivatives::{
    PremiumLegSpec, ProtectionLegSpec,
};
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::instruments::equity::spot::Equity;
use finstack_quant_valuations::instruments::equity::variance_swap::VarianceSwap;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fixed_income::convertible::ConvertibleBond;
use finstack_quant_valuations::instruments::fixed_income::inflation_linked_bond::{
    DeflationProtection, IndexationMethod, InflationLinkedBond,
};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    AssetPool, DealType, PoolAsset, StructuredCredit, Tranche, TrancheStructure,
};
use finstack_quant_valuations::instruments::fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment,
};
use finstack_quant_valuations::instruments::fx::fx_option::{
    FxDeltaConvention, FxDeltaConventionKind, FxOption,
};
use finstack_quant_valuations::instruments::fx::fx_spot::FxSpot;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::instruments::rates::inflation_swap::InflationSwap;
use finstack_quant_valuations::instruments::rates::repo::{CollateralSpec, CollateralType, Repo};
use finstack_quant_valuations::instruments::rates::swaption::{CashSettlementMethod, Swaption};
use finstack_quant_valuations::market::conventions::{CdsConvention, CdsValuationConvention};
use finstack_quant_valuations::results::structured_credit::TrancheSeniority;
use rust_decimal_macros::dec;
use std::sync::Arc;
use time::Month;

#[allow(clippy::expect_used, clippy::unwrap_used, dead_code, unused_imports)]
mod rates_support {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/benches/support/rates.rs"
    ));
}

// Date helpers

/// Returns the shared valuation base date used by portfolio benchmarks.
pub fn base_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).unwrap()
}

/// Returns the first business-day fixture after the shared base date.
pub fn t1_date() -> Date {
    Date::from_calendar_date(2025, Month::January, 2).unwrap()
}

/// Returns the shared two-year maturity fixture for portfolio benchmarks.
pub fn maturity_2y() -> Date {
    Date::from_calendar_date(2027, Month::January, 1).unwrap()
}

/// Returns the shared five-year maturity fixture for portfolio benchmarks.
pub fn maturity_5y() -> Date {
    Date::from_calendar_date(2030, Month::January, 1).unwrap()
}

// FX provider

struct SimpleFxProvider {
    eur_usd: f64,
    gbp_usd: f64,
    jpy_usd: f64,
}

impl FxProvider for SimpleFxProvider {
    fn rate(
        &self,
        from: Currency,
        to: Currency,
        _on: Date,
        _policy: FxConversionPolicy,
    ) -> finstack_quant_core::Result<f64> {
        if from == to {
            return Ok(1.0);
        }
        let from_to_usd = match from {
            Currency::EUR => self.eur_usd,
            Currency::GBP => self.gbp_usd,
            Currency::JPY => self.jpy_usd,
            _ => 1.0,
        };
        let to_from_usd = match to {
            Currency::EUR => 1.0 / self.eur_usd,
            Currency::GBP => 1.0 / self.gbp_usd,
            Currency::JPY => 1.0 / self.jpy_usd,
            _ => 1.0,
        };
        Ok(from_to_usd * to_from_usd)
    }
}

// Market context builders

/// T0 market context (valuation date = 2025-01-01).
pub fn create_market_context() -> MarketContext {
    build_market_context(base_date(), 0.0)
}

/// T1 synthetic market: forward rates +10bp, discount factors -0.001 and selected FX moves.
///
/// Used by attribution benchmarks to simulate a realistic day-over-day move.
pub fn create_t1_market_context() -> MarketContext {
    // Keep curve base dates at T0 so floating coupons observed on the
    // attribution start date can be resolved when valuing at T1.
    build_market_context(base_date(), 0.001)
}

fn build_market_context(base: Date, rate_shift: f64) -> MarketContext {
    // Key-rate bumps check the full triangle through the last standard
    // breakpoint, even when the instrument matures before that tenor.
    let usd_disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.96 - rate_shift),
            (5.0, 0.78 - rate_shift),
            (10.0, 0.60 - rate_shift),
            (30.0, 0.22 - rate_shift),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let usd_fwd = ForwardCurve::from_zero_rates(
        "USD-SOFR-3M",
        base,
        &[
            (0.0, 0.04 + rate_shift),
            (1.0, 0.042 + rate_shift),
            (5.0, 0.045 + rate_shift),
            (10.0, 0.05 + rate_shift),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        finstack_quant_core::dates::DayCount::Act360,
        InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();

    let eur_disc = DiscountCurve::builder("EUR-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.97 - rate_shift),
            (5.0, 0.82 - rate_shift),
            (10.0, 0.65 - rate_shift),
            (30.0, 0.27 - rate_shift),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let gbp_disc = DiscountCurve::builder("GBP-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.95 - rate_shift),
            (5.0, 0.77 - rate_shift),
            (10.0, 0.59 - rate_shift),
            (30.0, 0.21 - rate_shift),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let jpy_disc = DiscountCurve::builder("JPY-OIS")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.99 - rate_shift),
            (5.0, 0.95 - rate_shift),
            (10.0, 0.90 - rate_shift),
            (30.0, 0.73 - rate_shift),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let hazard_knots = [(1.0, 0.01), (5.0, 0.02), (10.0, 0.025)];
    let hazard = HazardCurve::builder("CORP-HAZARD")
        .base_date(base)
        .knots(hazard_knots)
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();

    let corr_knots = [
        (0.03, 0.20),
        (0.07, 0.25),
        (0.10, 0.30),
        (0.15, 0.35),
        (0.30, 0.40),
    ];

    // Duplicate curves for CreditIndexData (CdsTranche pricing requires a credit index
    // wrapping the same hazard and base-correlation data).
    let hazard_for_index = HazardCurve::builder("CORP-HAZARD")
        .base_date(base)
        .knots(hazard_knots)
        .recovery_rate(0.40)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap();
    let base_corr_for_index = BaseCorrelationCurve::builder("CDX-CORR")
        .knots(corr_knots)
        .build()
        .unwrap();
    let credit_index = CreditIndexData::builder()
        .num_constituents(125)
        .recovery_rate(0.40)
        .index_credit_curve(Arc::new(hazard_for_index))
        .base_correlation_curve(Arc::new(base_corr_for_index))
        .build()
        .unwrap();

    let inflation = InflationCurve::builder("USD-CPI")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .knots([(0.0, 100.0), (1.0, 102.0), (5.0, 110.0), (10.0, 122.0)])
        .interp(InterpStyle::Linear)
        .build()
        .unwrap();
    // Synthetic published monthly CPI for lagged start/current references.
    // Historical observations are separate from the forward projection curve.
    let cpi_history = InflationIndex::new(
        "USD-CPI",
        (-3..=0)
            .map(|months| InflationObservation {
                reference_month: base
                    .replace_day(1)
                    .unwrap()
                    .add_months(months)
                    .expect("valid date shift"),
                value: 100.0,
                available_on: base,
            })
            .collect(),
        Currency::USD,
        base,
    )
    .unwrap()
    .with_expected_releases(
        (1..=360)
            .map(|months| {
                let reference_month = base.replace_day(1).unwrap().add_months(months).unwrap();
                InflationExpectedRelease {
                    reference_month,
                    expected_release: reference_month,
                    known_on: base,
                }
            })
            .collect(),
    )
    .unwrap();

    let base_corr = BaseCorrelationCurve::builder("CDX-CORR")
        .knots(corr_knots)
        .build()
        .unwrap();

    let vol_opts = VolGridOpts {
        secondary_axis: VolSurfaceAxis::Strike,
        quote_type: VolQuoteType::BlackLognormal,
        interpolation_mode: VolInterpolationMode::Vol,
    };

    let equity_vol = VolSurface::from_grid(
        "EQUITY-VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[100.0, 120.0, 140.0, 160.0, 180.0],
        &[0.25; 20],
        vol_opts.clone(),
        None,
    )
    .unwrap()
    .with_expiry_clock(
        VolatilityClock::new(base, DayCount::Act365F, Default::default())
            .expect("valid equity volatility clock"),
    );

    let swaption_vol = VolSurface::from_grid(
        "SWAPTION-VOL",
        &[0.25, 0.5, 1.0, 2.0, 5.0],
        &[0.02, 0.03, 0.04, 0.05, 0.06],
        &[0.20; 25],
        vol_opts.clone(),
        None,
    )
    .unwrap();

    let fx_vol = VolSurface::from_grid(
        "FX-VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[1.05, 1.10, 1.15, 1.20, 1.25],
        &[0.10; 20],
        vol_opts.clone(),
        None,
    )
    .unwrap();

    // Black volatility of the reference-CPI/base-CPI ratio, strike axis in
    // ratio units: the TIPS fixtures carry maturity-only deflation protection,
    // whose floor is priced off this surface while the CPI is unpublished.
    let cpi_floor_vol = VolSurface::from_grid(
        "USD-CPI-FLOOR-VOL",
        &[0.25, 1.0, 2.0, 5.0, 10.0],
        &[0.5, 1.0, 1.5],
        &[0.02; 15],
        vol_opts.clone(),
        None,
    )
    .unwrap();

    let cds_spread_vol = VolSurface::from_grid(
        "CDS-SPREAD-VOL",
        &[0.25, 0.5, 1.0, 2.0],
        &[0.005, 0.01, 0.015, 0.02, 0.03],
        &[0.30; 20],
        vol_opts,
        None,
    )
    .unwrap();

    // FX rates shift slightly between T0 and T1
    let fx_shift = rate_shift * 10.0; // small EUR/USD move
    let fx = FxMatrix::new(
        Arc::new(SimpleFxProvider {
            eur_usd: 1.10 + fx_shift,
            gbp_usd: 1.25 + fx_shift,
            jpy_usd: 0.0067,
        }),
        None,
    );
    let aapl_history = ScalarTimeSeries::new(
        "AAPL",
        (-2_i64..=260)
            .map(|offset| {
                (
                    base + time::Duration::days(offset),
                    150.0 + offset as f64 * 0.01,
                )
            })
            .collect(),
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();
    let sofr_fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(base, 0.04 + rate_shift)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .unwrap();

    let usd_alias = DiscountCurve::builder("USD")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.96 - rate_shift),
            (5.0, 0.78 - rate_shift),
            (10.0, 0.60 - rate_shift),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let eur_alias = DiscountCurve::builder("EUR")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.97 - rate_shift),
            (5.0, 0.82 - rate_shift),
            (10.0, 0.65 - rate_shift),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let gbp_alias = DiscountCurve::builder("GBP")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.95 - rate_shift),
            (5.0, 0.77 - rate_shift),
            (10.0, 0.59 - rate_shift),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let jpy_alias = DiscountCurve::builder("JPY")
        .base_date(base)
        .knots([
            (0.0, 1.0),
            (1.0, 0.99 - rate_shift),
            (5.0, 0.95 - rate_shift),
            (10.0, 0.90 - rate_shift),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    MarketContext::new()
        .insert(usd_disc)
        .expect("insert market curve")
        .insert(usd_alias)
        .expect("insert market curve")
        .insert(usd_fwd)
        .expect("insert market curve")
        .insert(eur_disc)
        .expect("insert market curve")
        .insert(eur_alias)
        .expect("insert market curve")
        .insert(gbp_disc)
        .expect("insert market curve")
        .insert(gbp_alias)
        .expect("insert market curve")
        .insert(jpy_disc)
        .expect("insert market curve")
        .insert(jpy_alias)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve")
        .insert(inflation)
        .expect("insert market curve")
        .insert_inflation_index(cpi_history)
        .insert(base_corr)
        .expect("insert market curve")
        .insert_surface(equity_vol)
        .insert_surface(swaption_vol)
        .insert_surface(fx_vol)
        .insert_surface(cds_spread_vol)
        .insert_surface(cpi_floor_vol)
        .insert_fx(fx)
        .insert_series(aapl_history)
        .insert_series(sofr_fixings)
        .insert_price(
            "EQUITY-SPOT",
            MarketScalar::unitless(150.0).expect("valid scalar"),
        )
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        )
        .insert_price(
            "AAPL",
            MarketScalar::price(Money::new(150.0, Currency::USD).expect("valid money fixture")),
        )
        .insert_price(
            "AAPL-VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL_IMPL_VOL",
            MarketScalar::unitless(0.25).expect("valid scalar"),
        )
        .insert_price(
            "AAPL-DIVYIELD",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        )
        .insert_price(
            "BOND_0_PRICE",
            MarketScalar::price(
                Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            ),
        )
        .insert_price(
            "BOND_1_PRICE",
            MarketScalar::price(
                Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            ),
        )
        .insert_price(
            "BOND_2_PRICE",
            MarketScalar::price(
                Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            ),
        )
        .insert_credit_index("CORP-HAZARD", credit_index)
        .expect("credit index dependencies")
}

// Portfolio fixture

/// Build a diverse institutional portfolio with the given number of positions.
///
/// Instrument mix (approximately):
/// - 30% common: deposits, bonds, IRS, equities, equity options, CDS
/// - 20% derivatives: FX spot, repos, swaptions, FX options, CDS options, variance swaps
/// - 50% complex: CDS tranches, ILBs, inflation swaps, CLOs, convertibles
///
/// Remaining slots are filled with deposits.
pub fn create_institutional_portfolio(num_positions: usize) -> Portfolio {
    let base = base_date();
    let mut builder = Portfolio::builder("INSTITUTIONAL_PORTFOLIO")
        .name("Large Investment Organization")
        .base_currency(Currency::USD)
        .as_of(base);

    for i in 0..5 {
        builder = builder.entity(Entity::new(format!("FUND_{}", i + 1)));
    }

    let common_positions = (num_positions as f64 * 0.30) as usize;
    let positions_per_common = common_positions / 6;

    let derivative_positions = (num_positions as f64 * 0.20) as usize;
    let positions_per_derivative = (derivative_positions / 6).max(2);

    let exotic_positions = num_positions - common_positions - derivative_positions;
    let positions_per_exotic = (exotic_positions / 6).max(2);

    let mut position_id = 0;

    // 1. Deposits
    for i in 0..positions_per_common {
        let ccy = match i % 3 {
            0 => Currency::USD,
            1 => Currency::EUR,
            _ => Currency::GBP,
        };
        let discount_curve_id = match ccy {
            Currency::EUR => "EUR-OIS",
            Currency::GBP => "GBP-OIS",
            _ => "USD-OIS",
        };
        let deposit_id = format!("DEPOSIT_{}", i);
        let deposit = Deposit::builder()
            .id(deposit_id.clone().into())
            .notional(Money::new(1_000_000.0 * (i + 1) as f64, ccy).expect("valid money fixture"))
            .start_date(base)
            .maturity(maturity_2y())
            .day_count(DayCount::Act360)
            .discount_curve_id(discount_curve_id.into())
            .fixed_rate_opt(Some(dec!(0.04)))
            .build()
            .unwrap();
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &deposit_id,
                Arc::new(deposit),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 2. Bonds
    for i in 0..positions_per_common {
        let ccy = if i % 2 == 0 {
            Currency::USD
        } else {
            Currency::EUR
        };
        let discount_curve_id = if ccy == Currency::EUR {
            "EUR-OIS"
        } else {
            "USD-OIS"
        };
        let bond_id = format!("BOND_{}", i);
        let bond = Bond::fixed(
            bond_id.clone(),
            Money::new(1_000_000.0, ccy).expect("valid money fixture"),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            base,
            maturity_5y(),
            finstack_quant_core::dates::StubKind::ShortFront,
            discount_curve_id,
        )
        .expect("Bond::fixed should succeed with valid parameters");
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &bond_id,
                Arc::new(bond),
                (i + 1) as f64,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 3. Interest Rate Swaps
    for i in 0..positions_per_common {
        let swap_id = format!("IRS_{}", i);
        let notional =
            Money::new(5_000_000.0 * (i + 1) as f64, Currency::USD).expect("valid money fixture");
        let swap = rates_support::usd_irs_swap(
            swap_id.clone(),
            notional,
            0.04,
            base,
            maturity_5y(),
            if i % 2 == 0 {
                PayReceive::Pay
            } else {
                PayReceive::Receive
            },
        )
        .expect("Failed to create swap for benchmark");
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &swap_id,
                Arc::new(swap),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 4. Equities
    for i in 0..positions_per_common {
        let equity_id = format!("EQUITY_{}", i);
        let equity = Equity::new(equity_id.clone(), "AAPL", Currency::USD)
            .with_spot_id("AAPL")
            .with_div_yield_id("AAPL-DIVYIELD");
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &equity_id,
                Arc::new(equity),
                100.0 * (i + 1) as f64,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 5. Equity Options
    for i in 0..positions_per_common {
        let option_id = format!("OPTION_{}", i);
        let contract_size = 100.0;
        let option = EquityOption::builder()
            .id(option_id.clone().into())
            .underlying_ticker("AAPL".to_string())
            .strike(150.0)
            .option_type(OptionType::Call)
            .exercise_style(ExerciseStyle::European)
            .expiry(maturity_2y())
            .quantity(contract_size)
            .currency(Currency::USD)
            .day_count(DayCount::Act365F)
            .settlement(SettlementType::Cash)
            .discount_curve_id("USD-OIS".into())
            .spot_id("EQUITY-SPOT".into())
            .vol_surface_id("EQUITY-VOL".into())
            .div_yield_id_opt(Some("EQUITY-DIVYIELD".into()))
            .attributes(Attributes::new())
            .build()
            .unwrap();
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &option_id,
                Arc::new(option),
                (i + 1) as f64,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 6. Credit Default Swaps
    for i in 0..positions_per_common {
        let cds_id = format!("CDS_{}", i);
        let convention = CdsConvention::IsdaNa;
        let premium = PremiumLegSpec {
            date_regime:
                finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime::Standard,
            start: base,
            end: maturity_5y(),
            frequency: convention.get_spec().expect("CDS registry").frequency,
            stub: convention.get_spec().expect("CDS registry").stub,
            business_day_convention: convention
                .get_spec()
                .expect("CDS registry")
                .business_day_convention,
            calendar_id: None,
            day_count: convention.get_spec().expect("CDS registry").day_count,
            coupon_bp: rust_decimal::Decimal::from(100),
            discount_curve_id: "USD-OIS".into(),
        };
        let protection = ProtectionLegSpec {
            credit_curve_id: "CORP-HAZARD".into(),
            recovery_rate: 0.40,
            settlement_delay: convention.get_spec().expect("CDS registry").settlement_days,
        };
        let cds = CreditDefaultSwap {
            include_valuation_date_cashflows: false,
            id: cds_id.clone().into(),
            notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            side: if i % 2 == 0 {
                PayReceive::Pay
            } else {
                PayReceive::Receive
            },
            convention,
            premium_leg: premium,
            protection_leg: protection,
            upfront: None,
            doc_clause: None,
            protection_effective_date: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            valuation_convention: CdsValuationConvention::default(),
            attributes: Default::default(),
            margin_spec: None,
        };
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &cds_id,
                Arc::new(cds),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 7. FX Spot
    for i in 0..positions_per_derivative.min(3) {
        let fx_id = format!("FXSPOT_{}", i);
        let (base_currency, quote_currency) = match i % 3 {
            0 => (Currency::EUR, Currency::USD),
            1 => (Currency::GBP, Currency::USD),
            _ => (Currency::USD, Currency::JPY),
        };
        let fx_spot = FxSpot::builder()
            .id(fx_id.as_str().into())
            .base_currency(base_currency)
            .quote_currency(quote_currency)
            .notional(Money::from((1_i64, base_currency)))
            .settlement_days(2)
            .base_calendar_id("weekends_only".into())
            .quote_calendar_id("weekends_only".into())
            .build()
            .expect("valid FX spot");
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &fx_id,
                Arc::new(fx_spot),
                1_000_000.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 8. Repos
    for i in 0..positions_per_derivative.min(3) {
        let repo_id = format!("REPO_{}", i);
        let collateral = CollateralSpec {
            collateral_type: CollateralType::General,
            instrument_id: format!("BOND_{}", i).into(),
            quantity: 1_000_000.0,
            market_value_id: format!("BOND_{}_PRICE", i).into(),
        };
        let repo = Repo::term(
            repo_id.clone(),
            Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"),
            collateral,
            0.03,
            base,
            maturity_2y(),
            "USD-OIS",
        )
        .unwrap();
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &repo_id,
                Arc::new(repo),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 9. Swaptions
    for i in 0..positions_per_derivative.min(3) {
        let swaption_id = format!("SWAPTION_{}", i);
        let expiry = Date::from_calendar_date(2026, Month::July, 1).unwrap();
        let swap_end = Date::from_calendar_date(2030, Month::July, 1).unwrap();
        let fixed = finstack_quant_valuations::instruments::rates::FixedLegSpec {
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            rate: rust_decimal::Decimal::try_from(0.04).expect("valid literal"),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            start: expiry,
            end: swap_end,

            payment_lag_days: 0,
            end_of_month: false,
        };
        let float = finstack_quant_valuations::instruments::rates::FloatLegSpec {
            discount_curve_id: finstack_quant_core::types::CurveId::new("USD-OIS"),
            index_id: "USD-SOFR-3M".into(),
            forward_curve_id: finstack_quant_core::types::CurveId::new("USD-SOFR-3M"),
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            start: expiry,
            end: swap_end,
            compounding: finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            payment_lag_days: 0,
            end_of_month: false,
        };
        let swaption = Swaption::builder()
            .id(swaption_id.clone().into())
            .option_type(OptionType::Call)
            .notional(Money::new(5_000_000.0, Currency::USD).expect("valid money fixture"))
            .expiry(expiry)
            .settlement(SettlementType::Physical)
            .cash_settlement_method(CashSettlementMethod::default())
            .vol_model(finstack_quant_valuations::instruments::rates::VolatilityModel::Black)
            .vol_surface_id(finstack_quant_core::types::CurveId::new("SWAPTION-VOL"))
            .underlying_fixed_leg(fixed)
            .underlying_float_leg(float)
            .build()
            .expect("valid benchmark swaption");
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &swaption_id,
                Arc::new(swaption),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 10. FX Options
    for i in 0..positions_per_derivative.min(2) {
        let fx_option_id = format!("FXOPTION_{}", i);
        let fx_option = FxOption::builder()
            .spot_basis(finstack_quant_valuations::instruments::fx::FxSpotBasis::Cash)
            .delivery(finstack_quant_valuations::instruments::fx::fx_option::FxOptionDelivery::CashAtExpiry)
            .id(fx_option_id.clone().into())
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .notional(Money::new(1_000_000.0, Currency::EUR).expect("valid money fixture"))
            .strike(1.15)
            .option_type(OptionType::Call)
            .delta_convention(
                FxDeltaConvention::new(FxDeltaConventionKind::Forward, Currency::USD, "benchmark")
                    .expect("valid benchmark FX delta convention"),
            )
            .expiry(maturity_2y())
            .day_count(DayCount::Act365F)
            .domestic_discount_curve_id("USD-OIS".into())
            .foreign_discount_curve_id("EUR-OIS".into())
            .vol_surface_id("FX-VOL".into())
            .instrument_pricing_overrides(Default::default())
            .attributes(Attributes::default())
            .build()
            .unwrap();
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &fx_option_id,
                Arc::new(fx_option),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 11. CDS Options
    for i in 0..positions_per_derivative.min(2) {
        let cds_option_id = format!("CDSOPTION_{}", i);
        let cds_option = CdsOption::builder()
            .id(cds_option_id.as_str().into())
            .strike(
                finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOptionStrike::Spread(
                    rust_decimal::Decimal::new(1, 2),
                ),
            )
            .option_type(OptionType::Call)
            .expiry(base + time::Duration::days(365))
            .underlying_maturity(maturity_5y())
            .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .settlement(SettlementType::Cash)
            .recovery_rate(0.40)
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("CORP-HAZARD".into())
            .vol_surface_id("CDS-SPREAD-VOL".into())
            .build()
            .expect("valid CDS option");
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &cds_option_id,
                Arc::new(cds_option),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 12. Variance Swaps
    for i in 0..positions_per_derivative.min(2) {
        let var_swap_id = format!("VARSWAP_{}", i);
        let var_swap = VarianceSwap::builder()
            .id(var_swap_id.clone().into())
            .underlying_ticker("AAPL".to_string())
            .spot_id("AAPL".into())
            .vol_surface_id("EQUITY-VOL".into())
            .div_yield_id_opt(Some("AAPL-DIVYIELD".into()))
            .notional(Money::new(100_000.0, Currency::USD).expect("valid money fixture"))
            .strike_variance(0.0625)
            .start_date(base)
            .maturity(maturity_2y())
            .observation_frequency(Tenor::daily())
            .observation_calendar_id("USNY".into())
            .realized_var_method(RealizedVarMethod::CloseToClose)
            .price_series_policy(
                finstack_quant_valuations::instruments::equity::variance_swap::EquityPriceSeriesPolicy::Adjusted,
            )
            .side(finstack_quant_valuations::instruments::PayReceive::Receive)
            .discount_curve_id("USD-OIS".into())
            .day_count(DayCount::Act365F)
            .instrument_pricing_overrides(
                finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_implied_volatility(0.25),
            )
            .attributes(Attributes::default())
            .build()
            .unwrap();
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &var_swap_id,
                Arc::new(var_swap),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 13. CDS Tranches
    for i in 0..positions_per_exotic.min(2) {
        let tranche_id = format!("CDSTRANCHE_{}", i);
        let tranche_params = CdsTrancheParams::gaussian_equity_tranche(
            "CDX.NA.IG",
            42,
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            maturity_5y(),
            500.0,
        )
        .expect("valid tranche parameters");
        let schedule_params = ScheduleParams {
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::Following,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
            end_of_month: false,
            payment_lag_days: 0,
            adjust_accrual_dates: false,
            roll_rule: finstack_quant_cashflows::builder::RollRule::None,
        };
        let mut tranche = CdsTranche::new(
            tranche_id.clone(),
            &tranche_params,
            &schedule_params,
            finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime::Bespoke,
            "USD-OIS",
            "CORP-HAZARD",
            PayReceive::Pay,
        )
        .expect("Valid tranche parameters");
        tranche.date_regime =
            finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime::Standard;
        tranche.stub = finstack_quant_core::dates::StubKind::ShortBack;
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &tranche_id,
                Arc::new(tranche),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 14. Inflation-Linked Bonds
    for i in 0..positions_per_exotic.min(2) {
        let ilb_id = format!("TIPS_{}", i);
        let mut ilb = InflationLinkedBond::builder()
            .id(ilb_id.clone().into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .real_coupon(rust_decimal::Decimal::new(1, 2))
            .frequency(Tenor::semi_annual())
            .day_count(DayCount::Act365F)
            .issue_date(base)
            .maturity(maturity_5y())
            .base_cpi(100.0)
            .base_date(base)
            .indexation_method(IndexationMethod::Tips)
            .lag(finstack_quant_core::market_data::scalars::InflationLag::months(3))
            .deflation_protection(DeflationProtection::MaturityOnly)
            .business_day_convention(BusinessDayConvention::Following)
            .stub(StubKind::None)
            .discount_curve_id("USD-OIS".into())
            .inflation_index_id("USD-CPI".into())
            .build()
            .expect("valid benchmark TIPS");
        ilb.floor_vol_surface_id = Some("USD-CPI-FLOOR-VOL".into());
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &ilb_id,
                Arc::new(ilb),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 15. Inflation Swaps
    for i in 0..positions_per_exotic.min(2) {
        let infl_swap_id = format!("INFLSWAP_{}", i);
        let infl_swap = InflationSwap::builder()
            .id(infl_swap_id.clone().into())
            .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .start_date(base)
            .maturity(maturity_5y())
            .fixed_rate(rust_decimal::Decimal::try_from(0.02).expect("valid literal"))
            .inflation_index_id("USD-CPI".into())
            .lag(InflationLag::months(3))
            .interpolation(SeriesInterpolation::Step)
            .discount_curve_id("USD-OIS".into())
            .day_count(DayCount::Act365F)
            .side(PayReceive::Pay)
            .attributes(Attributes::default())
            .build()
            .unwrap();
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &infl_swap_id,
                Arc::new(infl_swap),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 16. Structured Credit (CLO)
    for i in 0..positions_per_exotic.min(2) {
        let sc_id = format!("CLO_{}", i);
        let mut pool = AssetPool::new(sc_id.clone(), DealType::Clo, Currency::USD);
        for j in 0..10 {
            pool.assets.push(PoolAsset::fixed_rate_bond(
                format!("{}_ASSET_{}", sc_id, j),
                Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
                0.06,
                maturity_5y(),
                DayCount::Act360,
            ));
        }
        let senior = Tranche::new(
            format!("{}_SENIOR", sc_id),
            0.0,
            100.0,
            TrancheSeniority::Senior,
            Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            RateSpec::Fixed { rate: 0.04 },
            maturity_5y(),
        )
        .unwrap();
        let tranches = TrancheStructure::new(vec![senior]).unwrap();
        let mut sc = StructuredCredit::new_standard(finstack_quant_valuations::instruments::fixed_income::structured_credit::DealType::Clo, finstack_quant_valuations::instruments::fixed_income::structured_credit::StandardDealParams { id: sc_id.clone().into(), pool, tranches, closing_date: base, maturity: maturity_5y(), discount_curve_id: "USD-OIS".into(), calendar_id: None })
        .expect("valid structured-credit dates")
        .with_calendar_id("nyse");
        // Spread metrics require an external quote; using model dirty price
        // as its own Z-spread target would force a circular zero spread.
        sc.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(98.5);
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &sc_id,
                Arc::new(sc),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // 17. Convertible Bonds
    for i in 0..positions_per_exotic.min(3) {
        let conv_id = format!("CONV_{}", i);
        let conversion_spec = ConversionSpec {
            ratio: Some(10.0),
            price: None,
            policy: ConversionPolicy::Voluntary,
            anti_dilution: AntiDilutionPolicy::None,
            dividend_adjustment: DividendAdjustment::None,
            dilution_events: Vec::new(),
        };
        let fixed_coupon = FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.03),
            schedule: finstack_quant_cashflows::builder::ScheduleParams {
                frequency: Tenor::semi_annual(),

                day_count: DayCount::Act365F,

                business_day_convention: BusinessDayConvention::Following,

                calendar_id: "weekends_only".into(),

                stub: StubKind::None,

                end_of_month: false,

                payment_lag_days: 0,

                adjust_accrual_dates: false,
                roll_rule: finstack_quant_cashflows::builder::RollRule::None,
            },
        };
        let convertible = ConvertibleBond {
            id: conv_id.clone().into(),
            notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            issue_date: base,
            maturity: maturity_5y(),
            discount_curve_id: "USD-OIS".into(),
            credit_curve_id: None,
            conversion: conversion_spec,
            spot_id: "AAPL".into(),
            vol_surface_id: "AAPL-VOL".into(),
            div_yield_id: Some("AAPL-DIVYIELD".into()),
            call_put: None,
            soft_call_trigger: None,
            resolved_settlement: None,
            settlement_days: None,
            recovery_rate: None,
            cashflow_spec:
                finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                    fixed_coupon,
                ),
            instrument_pricing_overrides:
                finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
        };
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &conv_id,
                Arc::new(convertible),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    // Fill remaining slots with deposits
    while position_id < num_positions {
        let i = position_id;
        let deposit_id = format!("DEPOSIT_FILLER_{}", i);
        let deposit = Deposit::builder()
            .id(deposit_id.clone().into())
            .notional(Money::new(100_000.0, Currency::USD).expect("valid money fixture"))
            .start_date(base)
            .maturity(maturity_2y())
            .day_count(DayCount::Act360)
            .discount_curve_id("USD-OIS".into())
            .fixed_rate_opt(Some(dec!(0.04)))
            .build()
            .unwrap();
        let entity_id = format!("FUND_{}", (i % 5) + 1);
        builder = builder.position(
            Position::new(
                format!("POS_{}", position_id),
                entity_id,
                &deposit_id,
                Arc::new(deposit),
                1.0,
                PositionUnit::Units,
            )
            .unwrap(),
        );
        position_id += 1;
    }

    builder.build().unwrap()
}

/// Build a portfolio suited to generic P&L attribution benchmarks.
///
/// Credit instruments are covered by dedicated valuation and attribution tests.
/// This generic benchmark uses a manually specified hazard curve, which is not a
/// valid source for quote-space CS01, and its intermediate market states do not
/// preserve credit-index aggregates. Excluding the credit family keeps this
/// benchmark focused on portfolio attribution mechanics across instruments with
/// complete benchmark market data.
pub fn create_attribution_portfolio(num_positions: usize) -> Portfolio {
    let portfolio = create_institutional_portfolio(num_positions);
    let mut builder = Portfolio::builder(format!("ATTRIBUTION_{}", num_positions))
        .name("Attribution Benchmark Portfolio")
        .base_currency(portfolio.base_currency)
        .as_of(portfolio.as_of);

    for entity in portfolio.entities.values().cloned() {
        builder = builder.entity(entity);
    }

    for position in portfolio
        .positions()
        .iter()
        .filter(|position| {
            let id = position.instrument_id.as_str();
            !id.starts_with("CDS_")
                && !id.starts_with("CDSOPTION_")
                && !id.starts_with("CDSTRANCHE_")
        })
        .cloned()
    {
        builder = builder.position(position);
    }

    builder.build().unwrap()
}
