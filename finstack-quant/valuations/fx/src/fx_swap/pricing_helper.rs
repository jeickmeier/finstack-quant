//! Shared pricing helper for FX Swap calculations.
//!
//! Centralizes the CIP forward rate calculation and PV decomposition logic
//! to ensure consistency across the main pricer and all metric calculators.

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;

use super::FxSwap;

/// Resolved market data and computed values for FX swap pricing.
#[derive(Debug, Clone)]
pub(crate) struct FxSwapPricingContext {
    /// Domestic discount factor from as_of to near_date
    pub(crate) df_dom_near: f64,
    /// Domestic discount factor from as_of to far_date
    pub(crate) df_dom_far: f64,
    /// Foreign discount factor from as_of to near_date
    pub(crate) df_for_near: f64,
    /// Foreign discount factor from as_of to far_date
    pub(crate) df_for_far: f64,
    /// Cash-equivalent FX rate `X_V` (quote per base) derived via `swap.spot_basis`
    pub(crate) model_spot: f64,
    /// Booked contract near rate
    pub(crate) contract_near_rate: f64,
    /// Booked contract far rate
    pub(crate) contract_far_rate: f64,
    /// Whether near leg is payable at `as_of`
    pub(crate) include_near: bool,
    /// Whether far leg is payable at `as_of`
    pub(crate) include_far: bool,
    /// Signed base notional (`position.sign() * notional`)
    pub(crate) signed_notional: f64,
    /// Signed booked quote-currency leg magnitude on the near leg
    pub(crate) signed_near_quote: f64,
    /// Signed booked quote-currency leg magnitude on the far leg
    pub(crate) signed_far_quote: f64,
}

impl FxSwapPricingContext {
    /// Build pricing context from market data and instrument.
    ///
    /// # Arguments
    /// * `swap` - Validated FX swap with base-currency notional, side, spot basis, and booked rates.
    /// * `curves` - Market snapshot containing quote/base discount curves and current FX spot.
    /// * `as_of` - Valuation date from which settlement discount factors and cash FX are resolved.
    pub(crate) fn build(swap: &FxSwap, curves: &MarketContext, as_of: Date) -> Result<Self> {
        let domestic_disc = curves.get_discount(swap.domestic_discount_curve_id.as_str())?;
        let foreign_disc = curves.get_discount(swap.foreign_discount_curve_id.as_str())?;

        let include_near = crate::market_inputs::cashflow_payable(
            swap.near_payment_status,
            swap.near_date,
            as_of,
        )?;
        let include_far =
            crate::market_inputs::cashflow_payable(swap.far_payment_status, swap.far_date, as_of)?;

        let (df_dom_near, df_for_near) = if include_near {
            if swap.near_date == as_of {
                (1.0, 1.0)
            } else {
                (
                    domestic_disc.df_between_dates(as_of, swap.near_date)?,
                    foreign_disc.df_between_dates(as_of, swap.near_date)?,
                )
            }
        } else {
            (1.0, 1.0)
        };
        let (df_dom_far, df_for_far) = if include_far {
            if swap.far_date == as_of {
                (1.0, 1.0)
            } else {
                (
                    domestic_disc.df_between_dates(as_of, swap.far_date)?,
                    foreign_disc.df_between_dates(as_of, swap.far_date)?,
                )
            }
        } else {
            (1.0, 1.0)
        };

        let missing_msg = format!(
            "FxSwap {} requires FxMatrix market data for {}/{}; near_rate/far_rate are contract terms and cannot be used as synthetic model spot",
            swap.id, swap.base_currency, swap.quote_currency
        );
        let raw_spot = crate::market_inputs::resolve_fx_matrix_spot(
            curves,
            swap.base_currency,
            swap.quote_currency,
            as_of,
            None,
            Some(&missing_msg),
        )?;
        let (model_spot, ..) = swap.spot_basis.cash_rate(
            raw_spot,
            domestic_disc.as_ref(),
            foreign_disc.as_ref(),
            as_of,
        )?;

        let sign = swap.position.sign();
        let signed_notional = sign * swap.notional.amount();
        let signed_near_quote = sign
            * match swap.near_quote_amount {
                Some(q) => q.amount(),
                None => swap.notional.amount() * swap.near_rate,
            };
        let signed_far_quote = sign
            * match swap.far_quote_amount {
                Some(q) => q.amount(),
                None => swap.notional.amount() * swap.far_rate,
            };

        Ok(Self {
            df_dom_near,
            df_dom_far,
            df_for_near,
            df_for_far,
            model_spot,
            contract_near_rate: swap.near_rate,
            contract_far_rate: swap.far_rate,
            include_near,
            include_far,
            signed_notional,
            signed_near_quote,
            signed_far_quote,
        })
    }

    /// Calculate signed PV of the foreign leg in base currency.
    pub(crate) fn pv_foreign_leg_base(&self) -> f64 {
        let mut pv = 0.0;
        if self.include_near {
            pv += self.signed_notional * self.df_for_near;
        }
        if self.include_far {
            pv -= self.signed_notional * self.df_for_far;
        }
        pv
    }

    /// Calculate total PV in quote (domestic) currency.
    pub(crate) fn total_pv(&self) -> f64 {
        let pv_foreign_dom = self.pv_foreign_leg_base() * self.model_spot;
        let mut pv_dom_leg = 0.0;
        if self.include_near {
            pv_dom_leg -= self.signed_near_quote * self.df_dom_near;
        }
        if self.include_far {
            pv_dom_leg += self.signed_far_quote * self.df_dom_far;
        }
        pv_foreign_dom + pv_dom_leg
    }

    /// Calculate booked forward points (`far_rate - near_rate`).
    pub(crate) fn forward_points(&self) -> f64 {
        self.contract_far_rate - self.contract_near_rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn future_near_defaults_use_date_based_outright_forwards() {
        use finstack_quant_core::types::Attributes;
        use finstack_quant_core::{
            currency::Currency,
            market_data::term_structures::DiscountCurve,
            money::{
                Money,
                fx::{FxMatrix, SimpleFxProvider},
            },
            types::InstrumentId,
        };
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;
        use std::sync::Arc;
        use time::macros::date;

        let as_of = date!(2025 - 01 - 01);
        let near = date!(2026 - 01 - 01);
        let far = date!(2027 - 01 - 01);
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, 0.951_229_424_500_714),
                (2.0, 0.904_837_418_035_959_6),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("USD curve");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, 0.980_198_673_306_755_3),
                (2.0, 0.960_789_439_152_323_2),
            ])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("EUR curve");
        // Cash EUR/USD 1.10 with 3% continuous carry for one and two years.
        let near_forward = 1.133_499_987_348_868_7;
        let far_forward = 1.168_020_201_199_895_7;
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.1)])
            .expect("FX quote");
        let market = MarketContext::new()
            .insert(usd)
            .expect("insert market curve")
            .insert(eur)
            .expect("insert market curve")
            .insert_fx(FxMatrix::new(Arc::new(provider), None));
        let swap = FxSwap::builder()
            .id(InstrumentId::new("FUTURE-NEAR"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(near)
            .far_date(far)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id("USD-OIS".into())
            .foreign_discount_curve_id("EUR-OIS".into())
            .near_rate(near_forward)
            .far_rate(far_forward)
            .attributes(Attributes::new())
            .build()
            .expect("swap");
        let ctx = FxSwapPricingContext::build(&swap, &market, as_of).expect("pricing context");
        assert!((ctx.contract_near_rate - near_forward).abs() < 1e-12);
        assert!((ctx.contract_far_rate - far_forward).abs() < 1e-12);
        assert!(
            swap.value_raw(&market, as_of)
                .expect("explicit fair PV")
                .abs()
                < 1e-8
        );
        // Booked fair-rate swap retains non-zero DV01/FX01 because strikes stay fixed under shocks.
        let result = swap
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::Dv01Domestic,
                    MetricId::Dv01Foreign,
                    MetricId::Fx01,
                ],
                PricingOptions::default(),
            )
            .expect("risk");
        assert!(result.metric(MetricId::Fx01).expect("fx01").abs() > 1.0);
        assert!(result.metric(MetricId::Dv01Domestic).expect("dom").abs() > 1.0);
        assert!(result.metric(MetricId::Dv01Foreign).expect("for").abs() > 1.0);
    }

    #[test]
    fn test_cip_forward_calculation() {
        // Test: r_dom = 5%, r_for = 0.5%, T = 1 year
        // DF_dom = exp(-0.05) ≈ 0.9512, DF_for = exp(-0.005) ≈ 0.995
        // F = S × DF_for / DF_dom = 1.0 × 0.995 / 0.9512 ≈ 1.046
        let spot = 1.0;
        let df_dom_far = 0.9512;
        let df_for_far = 0.995;

        let forward =
            crate::market_inputs::cip_forward_from_dfs(spot, df_for_far, df_dom_far, "FxSwap")
                .unwrap();

        // Forward should be at premium when r_dom > r_for
        assert!(forward > spot, "Forward should be > spot");
        assert!(
            (forward - 1.046).abs() < 0.001,
            "Forward should be ~1.046, got {}",
            forward
        );
    }

    #[test]
    fn test_cip_forward_rejects_zero_df() {
        let result = crate::market_inputs::cip_forward_from_dfs(1.0, 0.99, 0.0, "FxSwap");
        assert!(result.is_err(), "Should reject zero domestic DF");

        let result = crate::market_inputs::cip_forward_from_dfs(1.0, 0.0, 0.95, "FxSwap");
        assert!(result.is_err(), "Should reject zero foreign DF");
    }

    /// Item 5 verification: `total_pv` must equal a full four-cashflow,
    /// per-currency discounting of an *off-market* FX swap.
    ///
    /// The four cashflows are: `+N` base @near, `−N·near_rate` quote @near,
    /// `−N` base @far, `+N·far_rate` quote @far. Discounting the base flows on
    /// the foreign curve and the quote flows on the domestic curve, then
    /// converting the (already present-valued) base leg to quote at *today's*
    /// spot, is the exact PV — converting a present value never requires a
    /// future spot. This test pins that equivalence so the audit's "approximation"
    /// concern is resolved by construction; no correction was required.
    #[test]
    fn total_pv_equals_four_cashflow_per_currency_discounting() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use finstack_quant_core::money::Money;
        use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
        use finstack_quant_core::types::Attributes;
        use finstack_quant_core::types::{CurveId, InstrumentId};
        use std::sync::Arc;
        use time::macros::date;

        let as_of = date!(2025 - 01 - 15);
        let near_date = date!(2025 - 01 - 17);
        let far_date = date!(2025 - 07 - 17);

        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (0.5, 0.9760), (1.0, 0.9520)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd curve");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (0.5, 0.9900), (1.0, 0.9810)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur curve");
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
            .expect("valid rate");
        let market = MarketContext::new()
            .insert(usd)
            .expect("insert market curve")
            .insert(eur)
            .expect("insert market curve")
            .insert_fx(FxMatrix::new(Arc::new(provider), None));

        // Off-market swap: both legs priced away from model spot/forward.
        let swap = FxSwap::builder()
            .id(InstrumentId::new("EURUSD-SWAP-OFFMKT"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(near_date)
            .far_date(far_date)
            .notional(Money::from((10_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id(CurveId::new("USD-OIS"))
            .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
            .near_rate(1.0850)
            .far_rate(1.1300)
            .attributes(Attributes::new())
            .build()
            .expect("off-market swap");

        let ctx = FxSwapPricingContext::build(&swap, &market, as_of).expect("ctx");
        let total_pv = ctx.total_pv();

        // Four contractual cashflows discounted independently on Hagan-West
        // curves at 2 and 183 ACT/365F days, converted at USD 1.10 per EUR.
        let expected = 289_973.937_530_723_1;
        assert!(
            (total_pv - expected).abs() < 1e-6,
            "total_pv must equal four-cashflow per-currency discounting: \
             total_pv={total_pv} expected={expected}"
        );
    }

    #[test]
    fn settled_fx_swap_metrics_and_details_succeed() {
        use finstack_quant_core::types::Attributes;
        use finstack_quant_core::{
            currency::Currency,
            market_data::term_structures::DiscountCurve,
            money::{
                Money,
                fx::{FxMatrix, SimpleFxProvider},
            },
            types::InstrumentId,
        };
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;
        use finstack_quant_valuations_core::results::{FxValuationDetails, ValuationDetails};
        use std::sync::Arc;
        use time::macros::date;

        let near = date!(2025 - 01 - 05);
        let far = date!(2025 - 06 - 05);
        let as_of = date!(2025 - 07 - 01); // Post-settlement
        let usd = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.960_789_439_152_323_2)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("usd");
        let eur = DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.980_198_673_306_755_3)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("eur");
        let provider = SimpleFxProvider::new();
        provider
            .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
            .expect("quote");
        let market = MarketContext::new()
            .insert(usd)
            .expect("usd")
            .insert(eur)
            .expect("eur")
            .insert_fx(FxMatrix::new(Arc::new(provider), None));

        let swap = FxSwap::builder()
            .id(InstrumentId::new("SETTLED-SWAP"))
            .base_currency(Currency::EUR)
            .quote_currency(Currency::USD)
            .near_date(near)
            .far_date(far)
            .notional(Money::from((1_000_000_i64, Currency::EUR)))
            .domestic_discount_curve_id("USD-OIS".into())
            .foreign_discount_curve_id("EUR-OIS".into())
            .near_rate(1.10)
            .far_rate(1.12)
            .attributes(Attributes::new())
            .build()
            .expect("swap");

        assert_eq!(swap.fx_exposure(), Some((Currency::EUR, Currency::USD)));
        let result = swap
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::custom("base_leg_pv"),
                    MetricId::custom("forward_points"),
                    MetricId::Dv01Domestic,
                    MetricId::Dv01Foreign,
                ],
                PricingOptions::default(),
            )
            .expect("settled FX swap metrics must succeed");
        assert_eq!(result.value.amount(), 0.0);
        for (id, &val) in result.get_measures() {
            assert_eq!(val, 0.0, "settled swap metric {id:?} must be 0.0");
        }
        assert!(matches!(
            result.details,
            Some(ValuationDetails::Fx(FxValuationDetails {
                fx_triangulated: Some(false)
            }))
        ));
    }
}
