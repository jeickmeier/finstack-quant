//! Common test fixtures and utilities for CDS Option tests.
//!
//! Provides reusable market setups, option builders, and assertion helpers
//! to maintain DRY principles across the test suite.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::dates::DateExt;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_models::types::OptionType;
pub use finstack_quant_test_utils::assert::relative_eq;
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::{
    CdsOption, CdsOptionStrike, ProtectionStartConvention,
};
use finstack_quant_valuations::instruments::credit_derivatives::constants::isda::STANDARD_RECOVERY_SENIOR;
use rust_decimal::Decimal;

/// Standard flat discount curve for testing
pub fn flat_discount(id: &str, base: Date, rate: f64) -> DiscountCurve {
    super::super::common::calibrated_discount(id, base, rate)
}

/// Standard flat hazard curve for testing
pub fn flat_hazard(id: &str, base: Date, recovery: f64, hazard_rate: f64) -> HazardCurve {
    HazardCurve::builder(id)
        .base_date(base)
        .recovery_rate(recovery)
        .knots([(1.0, hazard_rate), (5.0, hazard_rate), (10.0, hazard_rate)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .unwrap()
}

/// Standard market context with typical curves
pub fn standard_market(as_of: Date) -> MarketContext {
    let disc = flat_discount("USD-OIS", as_of, 0.03);
    let credit = flat_hazard("HZ-SN", as_of, STANDARD_RECOVERY_SENIOR, 0.02);

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(credit)
        .expect("insert market curve")
}

/// Market with a uniform CDS par quote at each replayable maturity.
pub fn replayable_market(as_of: Date, spread_bp: f64) -> MarketContext {
    let source = MarketContext::new()
        .insert(flat_discount("USD-OIS", as_of, 0.03))
        .expect("insert market curve");
    let pillars = [
        (as_of.add_months(12).expect("valid date shift"), spread_bp),
        (as_of.add_months(36).expect("valid date shift"), spread_bp),
        (as_of.add_months(60).expect("valid date shift"), spread_bp),
        (as_of.add_months(120).expect("valid date shift"), spread_bp),
    ];
    let hazard = crate::instruments::test_support::credit::calibrated_hazard_curve_from_spec(
        crate::instruments::test_support::credit::CalibratedHazardSpec {
            source_market: &source,
            base_date: as_of,
            curve_id: "HZ-SN",
            entity: "CDS-OPTION-ENTITY",
            discount_curve_id: "USD-OIS",
            pillars: &pillars,
            recovery_rate: STANDARD_RECOVERY_SENIOR,
            cds_valuation_convention: None,
            quote_doc_clause:
                finstack_quant_valuations::market::conventions::ids::CdsDocClause::IsdaNa,
            doc_clause: None,
        },
    )
    .expect("hazard calibration should succeed");
    source.insert(hazard).expect("insert market curve")
}

/// Test builder for `CdsOption`. Strikes are accepted in basis points for
/// readability and converted to decimal internally.
pub struct CdsOptionBuilder {
    id: String,
    strike_bp: f64,
    clean_price_strike_pct: Option<f64>,
    option_type: OptionType,
    expiry_months: i32,
    cds_maturity_months: i32,
    notional: Money,
    implied_vol: Option<f64>,
    is_index: bool,
    index_factor: Option<f64>,
    strike_index_factor: Option<f64>,
    realized_loss: Option<f64>,
    coupon_bp: Option<f64>,
    protection_start_convention: ProtectionStartConvention,
    knockout: bool,
}

impl CdsOptionBuilder {
    pub fn new() -> Self {
        Self {
            id: "CDSOPT-TEST".to_string(),
            strike_bp: 100.0,
            clean_price_strike_pct: None,
            option_type: OptionType::Call,
            expiry_months: 12,
            cds_maturity_months: 60,
            notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            implied_vol: Some(0.30),
            is_index: false,
            index_factor: None,
            strike_index_factor: None,
            realized_loss: None,
            coupon_bp: None,
            protection_start_convention: ProtectionStartConvention::Forward,
            knockout: true,
        }
    }

    #[allow(dead_code)]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = id.into();
        self
    }

    pub fn strike(mut self, bp: f64) -> Self {
        self.strike_bp = bp;
        self
    }

    /// Use a clean-price strike quoted in percentage points (CDX HY
    /// convention), e.g. `107.0`. Implies an index underlying; combine with
    /// [`Self::with_index`] and [`Self::strike_index_factor`].
    #[allow(dead_code)]
    pub fn clean_price_strike(mut self, pct: f64) -> Self {
        self.clean_price_strike_pct = Some(pct);
        self
    }

    /// Contractual index factor `f0` at the time the strike was set.
    #[allow(dead_code)]
    pub fn strike_index_factor(mut self, f0: f64) -> Self {
        self.strike_index_factor = Some(f0);
        self
    }

    /// Realized cumulative index loss per unit original notional.
    #[allow(dead_code)]
    pub fn realized_loss(mut self, loss: f64) -> Self {
        self.realized_loss = Some(loss);
        self
    }

    pub fn call(mut self) -> Self {
        self.option_type = OptionType::Call;
        self
    }

    pub fn put(mut self) -> Self {
        self.option_type = OptionType::Put;
        self
    }

    pub fn expiry_months(mut self, months: i32) -> Self {
        self.expiry_months = months;
        self
    }

    pub fn cds_maturity_months(mut self, months: i32) -> Self {
        self.cds_maturity_months = months;
        self
    }

    pub fn notional(mut self, amount: f64, currency: Currency) -> Self {
        self.notional = Money::new(amount, currency).expect("valid money fixture");
        self
    }

    pub fn implied_vol(mut self, vol: f64) -> Self {
        self.implied_vol = Some(vol);
        self
    }

    #[allow(dead_code)]
    pub fn no_vol_override(mut self) -> Self {
        self.implied_vol = None;
        self
    }

    pub fn with_index(mut self, factor: f64) -> Self {
        self.is_index = true;
        self.index_factor = Some(factor);
        self.knockout = false;
        self
    }

    /// Set the contractual coupon `c` of the underlying CDS in basis
    /// points. Required for CDX-style index options (e.g. 100 bp) where
    /// the running coupon differs from the option strike.
    #[allow(dead_code)]
    pub fn coupon_bp(mut self, bp: f64) -> Self {
        self.coupon_bp = Some(bp);
        self
    }

    #[allow(dead_code)]
    pub fn protection_start_convention(mut self, convention: ProtectionStartConvention) -> Self {
        self.protection_start_convention = convention;
        self
    }

    pub fn knockout(mut self, knockout: bool) -> Self {
        self.knockout = knockout;
        self
    }

    pub fn build(self, as_of: Date) -> CdsOption {
        let expiry = as_of
            .add_months(self.expiry_months)
            .expect("valid date shift");
        let underlying_maturity = as_of
            .add_months(self.cds_maturity_months)
            .expect("valid date shift");

        let strike = match self.clean_price_strike_pct {
            Some(pct) => CdsOptionStrike::CleanPricePct(
                Decimal::try_from(pct).expect("valid clean-price strike"),
            ),
            None => {
                let rate = finstack_quant_core::types::Rate::from_bp(self.strike_bp)
                    .expect("valid spread");
                CdsOptionStrike::Spread(
                    Decimal::try_from(rate.as_decimal()).expect("decimal spread"),
                )
            }
        };
        let mut builder = CdsOption::builder()
            .id(self.id.into())
            .strike(strike)
            .option_type(self.option_type)
            .expiry(expiry)
            .underlying_maturity(underlying_maturity)
            .notional(self.notional)
            .settlement(finstack_quant_valuations::instruments::SettlementType::Cash)
            .protection_start_convention(self.protection_start_convention)
            .recovery_rate(STANDARD_RECOVERY_SENIOR)
            .discount_curve_id("USD-OIS".into())
            .credit_curve_id("HZ-SN".into())
            .vol_surface_id("CDS-OPT-VOL".into())
            .knockout(self.knockout)
            .underlying_is_index(self.is_index);
        if let Some(factor) = self.index_factor {
            builder = builder.index_factor(factor);
        }
        if let Some(loss) = self.realized_loss {
            builder = builder.realized_loss(loss);
        }
        if let Some(f0) = self.strike_index_factor {
            builder = builder.strike_index_factor(f0);
        }
        if let Some(bp) = self.coupon_bp {
            builder =
                builder.coupon_bp(rust_decimal::Decimal::try_from(bp).expect("valid coupon bp"));
        }
        let mut option = builder.build().expect("valid CDS option");

        if let Some(vol) = self.implied_vol {
            option
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(vol);
        }

        finstack_quant_valuations::instruments::Instrument::validate_for_pricing(&option)
            .expect("valid CDS option");

        option
    }
}

impl Default for CdsOptionBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Assert monotonic increasing property
pub fn assert_increasing(values: &[(f64, f64)], x_label: &str, y_label: &str) {
    for i in 1..values.len() {
        assert!(
            values[i].1 > values[i - 1].1,
            "{} should increase with {}: {}={} gives {}={}, but {}={} gives {}={}",
            y_label,
            x_label,
            x_label,
            values[i - 1].0,
            y_label,
            values[i - 1].1,
            x_label,
            values[i].0,
            y_label,
            values[i].1
        );
    }
}

/// Assert monotonic decreasing property
pub fn assert_decreasing(values: &[(f64, f64)], x_label: &str, y_label: &str) {
    for i in 1..values.len() {
        assert!(
            values[i].1 < values[i - 1].1,
            "{} should decrease with {}: {}={} gives {}={}, but {}={} gives {}={}",
            y_label,
            x_label,
            x_label,
            values[i - 1].0,
            y_label,
            values[i - 1].1,
            x_label,
            values[i].0,
            y_label,
            values[i].1
        );
    }
}
