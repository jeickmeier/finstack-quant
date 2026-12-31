//! General-purpose interest-rate futures-option instrument.

use finstack_quant_core::dates::Date;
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

    /// Mapped underlying futures-price sensitivity for a one-basis-point
    /// increase in the mapped reference rate (`cash_delta * underlying_price_change_per_bp`).
    ///
    /// This isolates the underlying price channel from discount-curve exposure.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the option discount curve.
    /// * `as_of` - Valuation date used for option delta.
    pub fn mapped_rate_dv01(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        self.terms.validate()?;
        let price_change = self.terms.underlying_price_change_per_bp.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "InterestRateFutureOption requires underlying_price_change_per_bp for mapped rate DV01"
                    .to_string(),
            )
        })?;
        let delta = self.cash_delta(market, as_of)?;
        finstack_quant_core::validation::require_finite_f64(
            delta * price_change,
            "InterestRateFutureOption mapped rate DV01",
        )
    }

    /// Discount-curve DV01 from a central ±1 bp parallel bump of the option's
    /// discount curve, holding the futures price and volatility fixed.
    ///
    /// Reprices the full contract (including any eligible fixed cash claims)
    /// on both bumped curves; live futures-style quotes have zero discount
    /// sensitivity because their discount factor is one.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the option discount curve.
    /// * `as_of` - Valuation date used for repricing on the bumped curves.
    pub fn discount_dv01(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::market_data::bumps::BumpSpec;

        self.terms.validate()?;
        let target = market.curve_target(&self.terms.discount_curve_id)?;
        let bumped_up = market.bump([target.clone().into_bump(BumpSpec::parallel_bp(1.0))])?;
        let bumped_down = market.bump([target.into_bump(BumpSpec::parallel_bp(-1.0))])?;
        let pv_up = self.npv_raw(&bumped_up, as_of)?;
        let pv_down = self.npv_raw(&bumped_down, as_of)?;
        finstack_quant_core::validation::require_finite_f64(
            0.5 * (pv_up - pv_down),
            "InterestRateFutureOption discount DV01",
        )
    }

    /// PV change for a one-basis-point increase in the mapped underlying rate
    /// plus the actual ±1 bp discount-curve bump DV01.
    ///
    /// The calculation combines [`Self::mapped_rate_dv01`] with
    /// [`Self::discount_dv01`]. The underlying price transform is an explicit
    /// contract input, so STIR and bond-future options share this type without
    /// symbol-specific logic.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context containing the option discount curve.
    /// * `as_of` - Valuation date used for option delta and curve-bumped repricing.
    pub fn rate_dv01(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        let mapped = self.mapped_rate_dv01(market, as_of)?;
        let discount = self.discount_dv01(market, as_of)?;
        finstack_quant_core::validation::require_finite_f64(
            mapped + discount,
            "InterestRateFutureOption rate DV01",
        )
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
    fn mapped_and_discount_dv01_use_analytic_delta_and_bumped_payment_curve() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_models::types::{ExerciseStyle, OptionType};
        use finstack_quant_valuations_core::instruments::Position;
        use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;

        let as_of = date!(2026 - 01 - 01);
        let expiry = date!(2026 - 07 - 02); // 182 ACT/365F days
        let payment_date = date!(2026 - 10 - 02); // 274 ACT/365F days
        let flat_rate = 0.026_912_365_587_207_295; // exp(-r * 274/365) = 0.98
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", as_of, flat_rate, DayCount::Act365F)
                    .expect("flat discount curve"),
            )
            .expect("insert market curve");

        let terms = FutureOptionTerms::builder()
            .underlying("SOFR-FUT".to_string())
            .futures_price(98.5)
            .strike(98.5)
            .contracts(2.0)
            .multiplier(2_500.0)
            .currency(Currency::USD)
            .option_type(OptionType::Call)
            .position(Position::Long)
            .exercise_style(ExerciseStyle::European)
            .expiry(expiry)
            .settlement(FutureOptionSettlement::Cash { payment_date })
            .model(finstack_quant_valuations_core::instruments::FutureOptionModel::Normal)
            .premium_style(FutureOptionPremiumStyle::PremiumPaid)
            .day_count(DayCount::Act365F)
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .underlying_price_change_per_bp(-0.01)
            .build()
            .expect("valid Bachelier call terms");
        let option = InterestRateFutureOption::builder()
            .id(InstrumentId::new("RATES-REC10-DV01"))
            .terms(terms)
            .instrument_pricing_overrides(
                InstrumentPricingOverrides::default().with_implied_volatility(1.2),
            )
            .build()
            .expect("build option");

        let mapped = option
            .mapped_rate_dv01(&market, as_of)
            .expect("mapped rate dv01");
        let discount = option.discount_dv01(&market, as_of).expect("discount dv01");
        let total = option.rate_dv01(&market, as_of).expect("total rate dv01");

        // Offline Bachelier analytic delta * -0.01 and central ±1 bp continuous
        // curve-bump repricing to payment_date (274/365, DF=0.98).
        assert!((mapped - -24.50).abs() < 1e-10, "mapped={mapped}");
        assert!(
            (discount - -0.124_346_725_277_974).abs() < 1e-10,
            "discount={discount}"
        );
        assert!(
            (total - -24.624_346_725_277_974).abs() < 1e-10,
            "total={total}"
        );

        // Live futures-style quote PV has factor 1, so discount DV01 is zero.
        let mut futures_style = option;
        futures_style.terms.premium_style = FutureOptionPremiumStyle::FuturesStyle;
        futures_style.terms.option_reference_price = Some(0.25);
        assert_eq!(
            futures_style
                .discount_dv01(&market, as_of)
                .expect("futures-style discount dv01"),
            0.0
        );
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
