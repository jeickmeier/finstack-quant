//! General-purpose interest-rate futures-option instrument.

use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_core::instruments::FutureOptionTerms;

finstack_quant_valuations_core::define_future_option! {
    /// Option on an arbitrary interest-rate futures price.
    ///
    /// One instrument covers exchange-listed contracts and bilateral/OTC trades.
    /// All economics are caller-supplied; no exchange symbol or contract definition
    /// is embedded in the type.
    pub struct InterestRateFutureOption;
    builder: InterestRateFutureOptionBuilder,
    instrument_type: finstack_quant_valuations_core::pricer::InstrumentType::InterestRateFutureOption,
    family: crate::RATES,
    require_rate_risk: true,
}

impl InterestRateFutureOption {
    /// Create a neutral schema and serialization example.
    pub fn example() -> finstack_quant_core::Result<Self> {
        Ok(Self {
            instrument_pricing_overrides:
                finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                    .with_implied_volatility(0.20),
            ..Self::builder()
                .id(InstrumentId::new("INTEREST-RATE-FUTURE-OPTION-EXAMPLE"))
                .terms(FutureOptionTerms {
                    underlying_price_change_per_bp: Some(-0.01),
                    ..FutureOptionTerms::example()?
                })
                .build()?
        })
    }

    /// The same option with its stored futures price moved for a parallel
    /// rate shift.
    ///
    /// A futures option stores the futures price as a contract term, so a
    /// curve shift does not reach it. This moves that price by the contract's
    /// own `underlying_price_change_per_bp` for each basis point of the shift
    /// (for a SOFR future, -0.01 price points per +1 bp), keeping strike,
    /// expiry and every other term.
    ///
    /// # Arguments
    ///
    /// * `shift_bp` - Parallel rate shift in basis points; positive is a rise.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the terms carry no
    /// `underlying_price_change_per_bp`, the shift is not finite, or the moved
    /// terms fail validation.
    pub fn rate_shifted(&self, shift_bp: f64) -> finstack_quant_core::Result<Self> {
        let price_change = self.terms.underlying_price_change_per_bp.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "InterestRateFutureOption rate shift requires underlying_price_change_per_bp"
                    .to_string(),
            )
        })?;
        if !shift_bp.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "InterestRateFutureOption rate shift must be finite, got {shift_bp}"
            )));
        }
        let mut shifted = self.clone();
        shifted.terms.futures_price += price_change * shift_bp;
        shifted.terms.validate()?;
        Ok(shifted)
    }

    /// PV change for a one-basis-point increase in the mapped underlying rate.
    ///
    /// The calculation combines the option's futures-price delta channel with
    /// the premium discounting channel. The underlying price transform is an
    /// explicit contract input, so STIR and bond-future options share this type
    /// without symbol-specific logic.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the option discount curve.
    /// * `as_of` - Valuation date used for option delta and discount horizon.
    pub fn rate_dv01(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.terms.validate()?;
        let price_change = self.terms.underlying_price_change_per_bp.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "InterestRateFutureOption requires underlying_price_change_per_bp for DV01"
                    .to_string(),
            )
        })?;
        let delta_channel = self.cash_delta(market, as_of)? * price_change;
        let discount_horizon = match self.terms.settlement {
            finstack_quant_valuations_core::instruments::FutureOptionSettlement::Cash {
                payment_date,
            } => Some(payment_date),
            finstack_quant_valuations_core::instruments::FutureOptionSettlement::Future {
                ..
            } => self
                .terms
                .exercise
                .filter(|ex| as_of >= ex.date)
                .map_or(Some(self.terms.expiry), |_| None),
        };
        let discount_channel = if self.terms.premium_style
            == finstack_quant_valuations_core::instruments::FutureOptionPremiumStyle::PremiumPaid
        {
            if let Some(horizon) = discount_horizon.filter(|&h| as_of < h) {
                let t = self.terms.day_count.year_fraction(
                    as_of,
                    horizon,
                    DayCountContext::default(),
                )?;
                -t * 1.0e-4 * self.npv_raw(market, as_of)?
            } else {
                0.0
            }
        } else {
            0.0
        };
        Ok(delta_channel + discount_channel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::{
        FutureOptionPremiumStyle, FutureOptionSettlement,
    };
    use time::macros::date;

    #[test]
    fn one_type_accepts_bilateral_custom_terms() {
        let mut terms = FutureOptionTerms::example().expect("neutral future-option terms");
        terms.underlying = "OTC-CUSTOM-RATE-FUTURE".to_string();
        terms.contracts = 2.5;
        terms.multiplier = 2_500.0;
        terms.underlying_price_change_per_bp = Some(-0.0125);
        terms.premium_style = FutureOptionPremiumStyle::PremiumPaid;
        terms.settlement = FutureOptionSettlement::Cash {
            payment_date: date!(2026 - 12 - 16),
        };

        let option = InterestRateFutureOption::builder()
            .id(InstrumentId::new("OTC-RATE-FUTURE-OPTION"))
            .terms(terms)
            .build()
            .expect("custom bilateral contract");

        assert_eq!(option.terms.underlying, "OTC-CUSTOM-RATE-FUTURE");
        assert_eq!(option.terms.contracts, 2.5);
        assert_eq!(option.terms.multiplier, 2_500.0);
    }

    /// The example option prices a future at its stored price with -0.01
    /// price points per bp: a +50 bp shift lowers the price by 0.50 and a
    /// -25 bp shift raises it by 0.25, other terms unchanged.
    #[test]
    fn rate_shift_moves_the_stored_futures_price_by_the_contract_rate() {
        let option = InterestRateFutureOption::example().expect("example");
        let base = option.terms.futures_price;
        let up = option.rate_shifted(50.0).expect("shift up");
        assert!((up.terms.futures_price - (base - 0.50)).abs() < 1e-12);
        let down = option.rate_shifted(-25.0).expect("shift down");
        assert!((down.terms.futures_price - (base + 0.25)).abs() < 1e-12);
        assert_eq!(up.terms.strike, option.terms.strike);
        assert!(option.rate_shifted(f64::NAN).is_err());
        let mut unmapped = option;
        unmapped.terms.underlying_price_change_per_bp = None;
        assert!(unmapped.rate_shifted(1.0).is_err());
    }

    #[test]
    fn mapped_rate_dv01_is_available_for_custom_rate_future_options() {
        let as_of = date!(2026 - 01 - 01);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (2.0, 0.90)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve"),
            )
            .expect("insert market curve");
        let option = InterestRateFutureOption::example().expect("rate future option");
        let dv01 = option.rate_dv01(&market, as_of).expect("rate DV01");
        assert!(dv01.is_finite());
        assert!(dv01 < 0.0);
    }

    #[test]
    fn american_black_future_option_honors_node_budget_for_price_and_greeks() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_models::types::ExerciseStyle;
        use finstack_quant_valuations_core::instruments::{
            GreekBumps, OptionGreekKind, OptionGreeksProvider, OptionGreeksRequest,
        };

        let as_of = date!(2026 - 01 - 01);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F)
                    .expect("flat discount curve"),
            )
            .expect("insert curve");
        let mut option = InterestRateFutureOption::example().expect("rate future option");
        let european = option.npv_raw(&market, as_of).expect("European reference");
        option.terms.exercise_style = ExerciseStyle::American;
        option.terms.settlement = FutureOptionSettlement::Future {
            underlying_last_trading_date: option.terms.expiry,
            underlying_settlement_date: option.terms.expiry,
            underlying_settlement_price: None,
        };
        let cfg = &mut option.instrument_pricing_overrides.model_config;
        // Both default grids fit the standard limit and exceed this small one.
        cfg.tree_node_budget = Some(100);
        for result in [
            option.npv_raw(&market, as_of),
            option.cash_delta(&market, as_of),
            option.cash_gamma(&market, as_of),
            option.cash_vega(&market, as_of),
            option.cash_theta(&market, as_of),
        ] {
            assert!(
                result
                    .expect_err("tree budget exceeded")
                    .to_string()
                    .contains("exceeding 100 node evaluations")
            );
        }
        for greek in [
            OptionGreekKind::Delta,
            OptionGreekKind::Gamma,
            OptionGreekKind::Vega,
            OptionGreekKind::Theta,
        ] {
            let request = OptionGreeksRequest {
                greek,
                base_pv: None,
                bumps: GreekBumps::default(),
            };
            let error = option
                .option_greeks(&market, as_of, &request)
                .expect_err("Greek tree budget exceeded");
            assert!(
                error.to_string().contains("exceeding 100 node evaluations"),
                "{error}"
            );
        }
        // PV and Greeks now share the exact same dated civil-day ACT/365F
        // delivery lattice (347 civil days -> 60,726 nodes).
        option
            .instrument_pricing_overrides
            .model_config
            .tree_node_budget = Some(60_725);
        assert!(option.npv_raw(&market, as_of).is_err());
        assert!(option.cash_delta(&market, as_of).is_err());
        option
            .instrument_pricing_overrides
            .model_config
            .tree_node_budget = Some(60_726);
        assert!(option.npv_raw(&market, as_of).is_ok());
        assert!(
            option
                .cash_delta(&market, as_of)
                .expect("shared-grid delta")
                > 0.0
        );

        // The 5,001-step tree needs precisely 12,512,503 nodes. The 10-million
        // default rejects it, while a higher explicit budget admits it. With
        // zero rates and a martingale future, early exercise adds no value.
        let cfg = &mut option.instrument_pricing_overrides.model_config;
        cfg.tree_steps = Some(5_001);
        cfg.tree_node_budget = None;
        assert!(
            option
                .npv_raw(&market, as_of)
                .expect_err("default tree budget")
                .to_string()
                .contains("exceeding 10000000 node evaluations")
        );
        option
            .instrument_pricing_overrides
            .model_config
            .tree_node_budget = Some(12_512_503);
        // Record 03 Cl. 5 retires Leisen-Reimer for checked zero-carry CRR.
        // At 5,001 steps on F=K=100, sigma=0.20, T=347/365, zero rates,
        // CRR converges at O(1/N) (~3.9e-4 above Black-76 European).
        let price = option
            .npv_raw(&market, as_of)
            .expect("exactly budgeted tree");
        // Independent 5,001-step binomial PMF reference (Record 03 Cl. 5):
        assert!(
            (price - 7.767_696_474_818_49).abs() < 1e-9,
            "{price} vs CRR 5001"
        );
        assert!((price - european).abs() < 5e-4, "{price} vs {european}");
    }

    #[test]
    fn rate_future_option_rejects_missing_rate_risk_transform() {
        let terms = FutureOptionTerms::example().expect("terms");
        let error = InterestRateFutureOption::builder()
            .id(InstrumentId::new("MISSING-RISK"))
            .terms(terms)
            .build()
            .expect_err("missing rate-risk transform");
        assert!(error.to_string().contains("underlying_price_change_per_bp"));
    }
}
