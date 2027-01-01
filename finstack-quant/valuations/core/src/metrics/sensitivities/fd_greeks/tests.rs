#[test]
fn spot_bump_uses_represented_nodes_without_minimum_floor() {
    // Record 11 Cl. 2-3: no MIN_ABSOLUTE_BUMP floor and bump_fraction must be in (0, 1).
    let tiny_spot = 1e-12;
    let bump_fraction = 0.01;
    let bump = super::effective_spot_bump(tiny_spot, bump_fraction).expect("valid tiny spot bump");
    assert_eq!(bump.relative, 0.01);
    let expected_up = tiny_spot * (1.0 + bump_fraction) - tiny_spot;
    let expected_down = tiny_spot - tiny_spot * (1.0 - bump_fraction);
    assert_eq!(bump.up_width, expected_up);
    assert_eq!(bump.down_width, expected_down);

    // Out-of-domain relative bump fractions are rejected.
    assert!(super::effective_spot_bump(100.0, 0.0).is_err());
    assert!(super::effective_spot_bump(100.0, 1.0).is_err());
    assert!(super::effective_spot_bump(100.0, 1.5).is_err());
    assert!(super::effective_spot_bump(100.0, f64::NAN).is_err());

    // Unequal binary64 rounding around 2^52 records distinct actual widths.
    let s0 = (1_u64 << 52) as f64;
    let b = super::effective_spot_bump(s0, 0.625 / s0).expect("valid represented bump");
    assert_eq!(b.up_width, 1.0);
    assert_eq!(b.down_width, 0.5);
}

#[test]
fn validate_spot_rejects_nan() {
    let result = super::validate_spot(f64::NAN, "test");
    assert!(result.is_err(), "NaN spot should be rejected");
}

#[test]
fn validate_spot_rejects_infinity() {
    let result = super::validate_spot(f64::INFINITY, "test");
    assert!(result.is_err(), "infinite spot should be rejected");
}

#[test]
fn validate_spot_accepts_positive_finite() {
    let result = super::validate_spot(100.0, "test");
    assert!(result.is_ok(), "positive finite spot should be accepted");
}

#[test]
fn clone_with_crn_seed_binds_mc_models_and_preserves_explicit_or_deterministic() {
    use crate::instruments::pricing_overrides::InstrumentPricingOverrides;
    use crate::instruments::{Instrument, MarketDependencies};
    use crate::pricer::{InstrumentType, ModelKey};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;

    #[derive(Clone)]
    struct StubMcInstrument {
        attrs: Attributes,
        overrides: InstrumentPricingOverrides,
    }
    crate::impl_empty_cashflow_provider!(
        StubMcInstrument,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );
    impl Instrument for StubMcInstrument {
        fn includes_valuation_date_cashflows(&self) -> bool {
            false
        }
        fn id(&self) -> &str {
            "stub-mc"
        }
        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
        fn key(&self) -> InstrumentType {
            InstrumentType::EquityOption
        }
        fn default_model(&self) -> ModelKey {
            ModelKey::MonteCarloGBM
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn attributes(&self) -> &Attributes {
            &self.attrs
        }
        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attrs
        }
        fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
            Ok(MarketDependencies::new())
        }
        fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
            Ok(Money::zero(Currency::USD))
        }
        fn get_instrument_pricing_overrides(&self) -> Option<&InstrumentPricingOverrides> {
            Some(&self.overrides)
        }
        fn get_instrument_pricing_overrides_mut(
            &mut self,
        ) -> Option<&mut InstrumentPricingOverrides> {
            Some(&mut self.overrides)
        }
    }

    let inst = StubMcInstrument {
        attrs: Attributes::default(),
        overrides: InstrumentPricingOverrides::default(),
    };
    // Unqualified Monte Carlo stencils are refused with a structured validation error
    // rather than silently injecting a private `"fd_crn"` scenario label (Rec 11 Cl. 4).
    let mc_err = super::bump::clone_with_crn_seed(&inst, ModelKey::MonteCarloGBM)
        .err()
        .expect("unqualified stochastic MC stencil must be refused");
    assert!(
        mc_err.to_string().contains("Unqualified stochastic"),
        "unexpected error: {mc_err}"
    );
    // Equal seed strings alone do not qualify a stochastic stencil.
    let explicit = StubMcInstrument {
        attrs: Attributes::default(),
        overrides: InstrumentPricingOverrides::default().with_mc_seed_scenario("caller-seed"),
    };
    let explicit_err = super::bump::clone_with_crn_seed(&explicit, ModelKey::MonteCarloGBM)
        .err()
        .expect("seed string alone must not qualify stochastic stencil");
    assert!(
        explicit_err.to_string().contains("Unqualified stochastic"),
        "unexpected error: {explicit_err}"
    );
    // Deterministic models clone cleanly without mutating or requiring overrides.
    let det_clone =
        super::bump::clone_with_crn_seed(&inst, ModelKey::BlackScholes).expect("det clone");
    assert_eq!(
        det_clone
            .get_instrument_pricing_overrides()
            .and_then(|o| o.model_config.mc_seed_scenario.as_deref()),
        None
    );

    // Unwired MC instruments fail GenericFdDelta and GenericFdGamma with a structured error.
    use crate::metrics::MetricCalculator;
    let mut ctx = crate::metrics::MetricContext::new(
        std::sync::Arc::new(explicit),
        std::sync::Arc::new(MarketContext::new()),
        time::macros::date!(2025 - 01 - 01),
        Money::zero(Currency::USD),
        crate::metrics::MetricContext::default_config(),
    );
    assert!(super::GenericFdDelta.calculate(&mut ctx).is_err());
    assert!(super::GenericFdGamma.calculate(&mut ctx).is_err());
}

#[test]
fn generic_fd_delta_and_gamma_wire_paired_mc_spot_greek_and_publish_ci() {
    use crate::instruments::{Instrument, MarketDependencies};
    use crate::metrics::{MetricCalculator, MetricContext, MetricId};
    use crate::pricer::{InstrumentType, ModelKey};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_models::monte_carlo::greeks::finite_diff::{
        FiniteDiffEstimate, FiniteDiffUnit,
    };
    use finstack_quant_models::monte_carlo::greeks::gbm_european::{
        GbmEuropeanFdSpec, finite_diff_delta, finite_diff_gamma,
    };
    use std::sync::Arc;
    use time::macros::date;

    #[derive(Clone)]
    struct PairedMcCall {
        attrs: Attributes,
    }
    crate::impl_empty_cashflow_provider!(
        PairedMcCall,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );
    impl Instrument for PairedMcCall {
        fn includes_valuation_date_cashflows(&self) -> bool {
            false
        }
        fn id(&self) -> &str {
            "paired-mc-call"
        }
        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
        fn key(&self) -> InstrumentType {
            InstrumentType::EquityOption
        }
        fn default_model(&self) -> ModelKey {
            ModelKey::MonteCarloGBM
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn attributes(&self) -> &Attributes {
            &self.attrs
        }
        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attrs
        }
        fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
            Ok(MarketDependencies::new())
        }
        fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
            Ok(Money::zero(Currency::USD))
        }
        fn paired_mc_spot_greek(
            &self,
            _market: &MarketContext,
            _as_of: Date,
            _model: ModelKey,
            bump_fraction: f64,
            unit: FiniteDiffUnit,
        ) -> finstack_quant_core::Result<Option<FiniteDiffEstimate>> {
            let spec = GbmEuropeanFdSpec {
                spot: 100.0,
                strike: 100.0,
                rate: 0.05,
                dividend_yield: 0.0,
                volatility: 0.20,
                time_to_expiry: 1.0,
                option_type: finstack_quant_models::types::OptionType::Call,
                currency: Currency::USD,
                bump_fraction,
                num_paths: 256,
                seed: 7,
                antithetic: true,
                use_parallel: false,
            };
            let est = match unit {
                FiniteDiffUnit::CurrencyPerSpot => finite_diff_delta(spec)?,
                FiniteDiffUnit::CurrencyPerSpotSquared => finite_diff_gamma(spec)?,
            };
            Ok(Some(est))
        }
    }

    let inst = Arc::new(PairedMcCall {
        attrs: Attributes::default(),
    });
    let mut ctx = MetricContext::new(
        inst,
        Arc::new(MarketContext::new()),
        date!(2025 - 01 - 01),
        Money::zero(Currency::USD),
        MetricContext::default_config(),
    );
    let delta = super::GenericFdDelta
        .calculate(&mut ctx)
        .expect("paired delta");
    let gamma = super::GenericFdGamma
        .calculate(&mut ctx)
        .expect("paired gamma");
    assert!(delta > 0.5 && delta < 0.75, "delta={delta}");
    assert!(gamma >= 0.0 && gamma.is_finite(), "gamma={gamma}");
    let delta_se = ctx
        .computed
        .get(&MetricId::custom("delta_mc_stderr"))
        .copied()
        .expect("delta_mc_stderr");
    let delta_lo = ctx
        .computed
        .get(&MetricId::custom("delta_mc_ci_95_low"))
        .copied()
        .expect("delta_mc_ci_95_low");
    let delta_hi = ctx
        .computed
        .get(&MetricId::custom("delta_mc_ci_95_high"))
        .copied()
        .expect("delta_mc_ci_95_high");
    assert!(delta_se > 0.0 && delta_lo < delta && delta < delta_hi);
    assert!(
        ctx.computed
            .contains_key(&MetricId::custom("gamma_mc_stderr"))
    );
}
