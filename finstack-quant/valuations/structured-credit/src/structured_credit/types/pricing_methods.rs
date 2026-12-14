use super::{DealType, StructuredCredit, TrancheCashflows};
use crate::structured_credit::pricing::stochastic::calibrations::{
    abs_auto_correlation_structure, clo_correlation_structure, cmbs_correlation_structure,
    rmbs_correlation_structure,
};
use crate::structured_credit::pricing::stochastic::pricer::ScenarioTreeConfig;
use crate::structured_credit::pricing::stochastic::pricer::{
    StochasticPricer, StochasticPricerConfig,
};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::capture::{CaptureRequest, with_capture};
use finstack_quant_models::correlation::RecoverySpec;
use finstack_quant_models::credit::pool::StochasticPrepaySpec;
use finstack_quant_models::credit::pool::{CorrelationStructure, StochasticDefaultSpec};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::results::structured_credit::{
    StochasticPricingResult, StructuredCreditPricingMode,
};

impl StructuredCredit {
    /// Monte Carlo stochastic pricing with optional estimator-count and
    /// pairing overrides.
    ///
    /// This is the typed entry point bound by the Python and WASM hosts and
    /// returns a `StochasticPricingResult`. Registry callers that want the
    /// valuation envelope use
    /// [`Instrument::price_with_metrics`]
    /// with [`ModelKey::StructuredCreditStochastic`](finstack_quant_valuations_core::pricer::ModelKey::StructuredCreditStochastic);
    /// [`Self::price_stochastic_with_mode`] forces an explicit estimator count.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context supplying the discount and forward curves.
    /// * `as_of` - Requested valuation date.
    /// * `num_paths` - Number of independent estimators; `None` uses
    ///   `model_config.mc_paths` (default 5,000).
    /// * `antithetic` - Pair each estimator's path with its sign-flipped
    ///   mirror, so the engine simulates `2 × num_paths` scenario paths;
    ///   `None` uses `model_config.mc_antithetic` (default `true`).
    /// * `capture` - Optional physical path selection and diagnostic fields.
    ///   Omit to retain only the aggregate pricing results.
    ///
    /// # Errors
    ///
    /// Returns the deal's validation error, or the Monte Carlo pricer's
    /// error when a path cannot be simulated or discounted.
    pub fn price_stochastic(
        &self,
        market: &MarketContext,
        as_of: Date,
        num_paths: Option<usize>,
        antithetic: Option<bool>,
        capture: Option<&CaptureRequest>,
    ) -> finstack_quant_core::Result<StochasticPricingResult> {
        let model_config = &self.instrument_pricing_overrides.model_config;
        self.price_stochastic_with_mode(
            market,
            as_of,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: num_paths.or(model_config.mc_paths).unwrap_or(5_000),
                antithetic: antithetic.or(model_config.mc_antithetic).unwrap_or(true),
            },
            capture,
        )
    }

    /// Projected cashflows of one tranche from the deterministic simulation.
    ///
    /// # Arguments
    ///
    /// * `tranche_id` - Identifier of a tranche of this deal.
    /// * `market` - Market context supplying the discount and forward curves.
    /// * `as_of` - Requested valuation date.
    ///
    /// # Errors
    ///
    /// Returns `InputError::NotFound` when `tranche_id` is not a class of the
    /// deal, and the simulation's error otherwise.
    pub fn tranche_cashflows(
        &self,
        tranche_id: &str,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<super::TrancheCashflows> {
        self.run_simulation(market, as_of)?
            .tranches
            .remove(tranche_id)
            .ok_or_else(|| {
                finstack_quant_core::InputError::NotFound {
                    id: format!("tranche {tranche_id:?} of deal {:?}", self.id.as_str()),
                }
                .into()
            })
    }

    /// Monte Carlo with `model_config.mc_paths` independent estimators
    /// (minimum two, default 5,000) and `model_config.mc_antithetic` pairing
    /// (default on). Each antithetic pair counts as one estimator.
    fn default_stochastic_pricing_mode(&self) -> StructuredCreditPricingMode {
        let model_config = &self.instrument_pricing_overrides.model_config;
        StructuredCreditPricingMode::MonteCarlo {
            num_paths: model_config.mc_paths.unwrap_or(5_000),
            antithetic: model_config.mc_antithetic.unwrap_or(true),
        }
    }

    pub(crate) fn price_stochastic_base(
        &self,
        context: &MarketContext,
        effective_as_of: Date,
    ) -> finstack_quant_core::Result<StochasticPricingResult> {
        self.price_stochastic_base_with_mode(
            context,
            effective_as_of,
            self.default_stochastic_pricing_mode(),
        )
    }

    /// Stochastic pricing with an explicit Monte Carlo mode.
    ///
    /// Prefer the registry `StructuredCreditStochastic` model key for host
    /// pricing. Use this method only when a caller needs to force a
    /// [`StructuredCreditPricingMode`] without going through `price_with_metrics`.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context supplying the discount and forward curves.
    /// * `as_of` - Requested valuation date.
    /// * `pricing_mode` - Monte Carlo estimator count and antithetic pairing.
    /// * `capture` - Optional physical path selection and diagnostic fields.
    ///   Omit to retain only the aggregate pricing results.
    ///
    /// # Errors
    ///
    /// Returns the deal's validation error, or the pricer's error when a
    /// scenario cannot be simulated or discounted.
    pub fn price_stochastic_with_mode(
        &self,
        market: &MarketContext,
        as_of: Date,
        pricing_mode: StructuredCreditPricingMode,
        capture: Option<&CaptureRequest>,
    ) -> finstack_quant_core::Result<StochasticPricingResult> {
        let lifecycle =
            finstack_quant_valuations_core::instruments::lifecycle::ValidatedPricingLifecycle::new(
                self,
            )?;
        let effective_as_of = lifecycle.effective_as_of(market, as_of);
        let (mut result, capture) = with_capture(capture, || {
            self.price_stochastic_base_with_mode(market, effective_as_of, pricing_mode)
        })?;
        result.capture = capture.map(Box::new);
        self.apply_stochastic_price_scenario(result)
    }

    fn price_stochastic_base_with_mode(
        &self,
        context: &MarketContext,
        effective_as_of: Date,
        pricing_mode: StructuredCreditPricingMode,
    ) -> finstack_quant_core::Result<StochasticPricingResult> {
        let resolved = self.resolved_for_pricing()?;
        let mut tree_config = resolved.build_scenario_tree_config(effective_as_of)?;
        if let Some(tree_steps) = self.instrument_pricing_overrides.model_config.tree_steps {
            tree_config.num_periods = tree_steps.max(1);
        }
        let discount_curve = context.get_discount(self.discount_curve_id.as_str())?;
        let mut config =
            StochasticPricerConfig::new(effective_as_of, discount_curve, tree_config, pricing_mode);
        if let Some(granularity) = self
            .instrument_pricing_overrides
            .model_config
            .structured_credit_pool_granularity
        {
            config = config.with_pool_granularity(granularity);
        }
        resolved.run_stochastic_pricer(config, context)
    }

    /// Scale a stochastic result by the deal's scenario price shock: npv,
    /// clean/dirty price, standard error, confidence interval and tranche PVs.
    pub(crate) fn apply_stochastic_price_scenario(
        &self,
        mut result: StochasticPricingResult,
    ) -> finstack_quant_core::Result<StochasticPricingResult> {
        let Some(shock) = self.scenario_pricing_overrides.scenario_price_shock_decimal else {
            return Ok(result);
        };
        let factor = 1.0 + shock;
        result.npv = Money::from_model_value(result.npv.amount() * factor, result.npv.currency())?;
        result.clean_price *= factor;
        result.dirty_price *= factor;
        result.pv_std_error *= factor.abs();
        let lo = result.pv_confidence_interval.0 * factor;
        let hi = result.pv_confidence_interval.1 * factor;
        result.pv_confidence_interval = (lo.min(hi), lo.max(hi));
        for tranche in &mut result.tranche_results {
            tranche.npv =
                Money::from_model_value(tranche.npv.amount() * factor, tranche.npv.currency())?;
            tranche.price_pct *= factor;
        }
        Ok(result)
    }

    fn run_stochastic_pricer(
        &self,
        config: StochasticPricerConfig,
        context: &MarketContext,
    ) -> finstack_quant_core::Result<StochasticPricingResult> {
        let notional = self.pool.total_balance()?.amount();

        if notional.abs() <= f64::EPSILON {
            return Err(finstack_quant_core::Error::Validation(
                "structured-credit stochastic pricing requires positive pool notional".to_string(),
            ));
        }

        self.validate_stochastic_tranches()?;

        let pricer = StochasticPricer::new(config);
        let result = pricer.price(self, context)?;

        if result.tranche_results.len() != self.tranches.tranches.len() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "stochastic pricing produced {} tranche results for {} input tranches",
                result.tranche_results.len(),
                self.tranches.tranches.len()
            )));
        }

        Ok(result)
    }

    pub(crate) fn build_scenario_tree_config(
        &self,
        as_of: Date,
    ) -> finstack_quant_core::Result<ScenarioTreeConfig> {
        let months_to_maturity = if as_of < self.maturity {
            as_of.months_until(self.maturity)?.max(1) as usize
        } else {
            1
        };
        let mut tree_config = ScenarioTreeConfig::new(months_to_maturity);

        let (prepay, default) = self.effective_stochastic_specs()?;
        tree_config.prepay_spec = prepay;
        tree_config.default_spec = default;
        tree_config.recovery_spec = match &self.credit_model.stochastic_recovery_spec {
            Some(spec) => spec.clone(),
            None => RecoverySpec::constant(self.validated_credit_model()?.recovery_spec.rate)
                .map_err(|err| finstack_quant_core::Error::Validation(err.to_string()))?,
        };
        // Explicit deal correlation overrides the copula spec's scalar.
        // The engine consumes only this scalar override; per-pair
        // Matrix/Sectored correlation in the copula is a deferred feature.
        tree_config.asset_correlation_override = self
            .credit_model
            .correlation_structure
            .as_ref()
            .map(CorrelationStructure::asset_correlation);
        // The intensity model's κ drives the systematic OU factor in
        // `dX = κ(θ − X)dt + σdW`, making
        // `λ = λ₀ exp(-βσX - 0.5β²σ²)` an exponential-OU intensity
        // (Duffie-Singleton 1999; Lando 1998). κ = 0 intentionally retains the
        // horizon-persistent factor of the base scenario configuration.
        if let StochasticDefaultSpec::IntensityProcess { mean_reversion, .. } =
            &tree_config.default_spec
            && *mean_reversion > 0.0
        {
            tree_config.factor_spec =
                finstack_quant_models::correlation::LatentFactorSpec::SingleFactor {
                    volatility: 1.0,
                    mean_reversion: *mean_reversion,
                };
        }

        if !self.market_conditions.refi_rate.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "refinancing rate must be finite".into(),
            ));
        }
        tree_config.market_refi_rate = self.market_conditions.refi_rate;
        tree_config.seasoning_months = self.pool.seasoning_months(as_of, self.closing_date);
        tree_config.seed = self.derive_seed(as_of);
        Ok(tree_config)
    }

    fn validate_stochastic_tranches(&self) -> finstack_quant_core::Result<()> {
        let mut previous_detachment = 0.0;
        const EPS: f64 = 1e-9;

        for (idx, tranche) in self.tranches.tranches.iter().enumerate() {
            let attachment = tranche.effective_attach_pct();
            let detachment = tranche.effective_detach_pct();
            if !attachment.is_finite() || !detachment.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "structured-credit tranche '{}' has non-finite attachment/detachment",
                    tranche.id
                )));
            }
            if !(0.0..=100.0).contains(&attachment)
                || !(0.0..=100.0).contains(&detachment)
                || attachment >= detachment
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "structured-credit tranche '{}' has invalid attachment/detachment [{attachment}, {detachment}]",
                    tranche.id
                )));
            }
            if idx == 0 && attachment.abs() > EPS {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "structured-credit tranche '{}' starts at {attachment}; first attachment must be 0",
                    tranche.id
                )));
            }
            if idx > 0 && (attachment - previous_detachment).abs() > EPS {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "structured-credit tranche '{}' creates a gap/overlap: attachment {attachment} after previous detachment {previous_detachment}",
                    tranche.id
                )));
            }
            previous_detachment = detachment;
        }

        if !self.tranches.tranches.is_empty() && (previous_detachment - 100.0).abs() > EPS {
            return Err(finstack_quant_core::Error::Validation(format!(
                "structured-credit final tranche detachment must be exactly 100, got {previous_detachment}"
            )));
        }

        Ok(())
    }

    fn derive_seed(&self, as_of: Date) -> u64 {
        // Use a simple deterministic mixing of the ID and date bytes to ensure reproducibility
        // across different Rust versions/platforms (unlike DefaultHasher).
        let mut seed: u64 = 0xcbf29ce484222325; // FNV offset basis

        for byte in self.id.as_bytes() {
            seed ^= *byte as u64;
            seed = seed.wrapping_mul(0x100000001b3); // FNV prime
        }

        // Mix in date
        let date_val = as_of.to_julian_day() as u64;
        seed ^= date_val;
        seed = seed.wrapping_mul(0x100000001b3);

        seed
    }

    fn effective_stochastic_specs(&self) -> Result<(StochasticPrepaySpec, StochasticDefaultSpec)> {
        let model = self.validated_credit_model()?;
        // The stochastic engines size defaults from a per-month rate on the
        // surviving balance; curves stated against the original balance and
        // severities by month of default are deterministic-only.
        if matches!(
            model.default_spec,
            finstack_quant_cashflows::builder::DefaultModelSpec::CumulativeLoss { .. }
                | finstack_quant_cashflows::builder::DefaultModelSpec::Timing { .. }
        ) {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic pricing supports constant, SDA and vector default curves; \
                 cumulative-loss and timing curves are deterministic-only"
                    .to_string(),
            ));
        }
        if model.recovery_spec.severity_vector.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic pricing uses a flat recovery rate; \
                 recovery_spec.severity_vector is deterministic-only"
                    .to_string(),
            ));
        }
        if self
            .pool
            .assets
            .iter()
            .any(|asset| asset.liquidation.is_some())
        {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic pricing does not model NPL resolution timelines; \
                 PoolAsset.liquidation is deterministic-only"
                    .to_string(),
            ));
        }
        let prepay = model
            .stochastic_prepay_spec
            .clone()
            .unwrap_or_else(|| StochasticPrepaySpec::Deterministic(model.prepayment_spec.clone()));
        let default = model
            .stochastic_default_spec
            .clone()
            .unwrap_or_else(|| StochasticDefaultSpec::Deterministic(model.default_spec.clone()));

        Ok((prepay, default))
    }

    /// Effective asset correlation of the deal's correlation structure (the
    /// explicit structure, else the deal-type default), as a decimal.
    pub(crate) fn effective_asset_correlation(&self) -> Result<f64> {
        let correlation = match &self.credit_model.correlation_structure {
            Some(correlation) => correlation.clone(),
            None => match self.deal_type {
                DealType::Rmbs => rmbs_correlation_structure()?,
                DealType::Clo | DealType::Cbo => clo_correlation_structure()?,
                DealType::Cmbs => cmbs_correlation_structure()?,
                _ => abs_auto_correlation_structure()?,
            },
        };
        Ok(correlation.asset_correlation())
    }

    /// Present value of one named tranche.
    ///
    /// Deal-level host pricing uses
    /// [`Instrument::price_with_metrics`]
    /// (deterministic) or `ModelKey::StructuredCreditStochastic` (stochastic).
    /// This method is the advanced per-tranche convenience used by tests and
    /// scenario metrics; it does not run the registry pipeline.
    #[tracing::instrument(
        name = "structured_credit.value_tranche",
        level = "debug",
        skip(self, market),
        fields(
            inst_id = %self.id.as_str(),
            tranche_id = %tranche_id,
            as_of = %as_of,
        ),
        err,
    )]
    pub fn value_tranche(
        &self,
        tranche_id: &str,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        let cashflows = (self).tranche_cashflows(tranche_id, market, as_of)?;
        let effective_as_of = self.resolve_pricing_as_of(market, as_of);
        self.value_tranche_cashflows(&cashflows, market, effective_as_of)
    }

    pub(crate) fn value_tranche_cashflows(
        &self,
        cashflows: &TrancheCashflows,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        finstack_quant_valuations_core::instruments::lifecycle::apply_scenario_value(
            self,
            self.value_tranche_cashflows_raw(cashflows, context, as_of)?,
        )
    }

    pub(crate) fn value_tranche_cashflows_raw(
        &self,
        cashflows: &TrancheCashflows,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        let disc = context.get_discount(&self.discount_curve_id)?;

        let mut pv = Money::from((0_i64, self.pool.get_currency()));
        for (date, amount) in &cashflows.cashflows {
            if *date > as_of {
                let df = disc.df_between_dates(as_of, *date)?;
                let flow_pv = Money::from_model_value(amount.amount() * df, amount.currency())?;
                pv = pv.checked_add(flow_pv)?;
            }
        }
        for flow in &cashflows.detailed_flows {
            if flow.get_kind() == finstack_quant_core::cashflow::CFKind::Notional
                && flow.get_amount().amount() < 0.0
                && flow.get_date() > as_of
            {
                let df = disc.df_between_dates(as_of, flow.get_date())?;
                let flow_pv = Money::from_model_value(
                    flow.get_amount().amount() * df,
                    flow.get_amount().currency(),
                )?;
                pv = pv.checked_add(flow_pv)?;
            }
        }

        Ok(pv)
    }
}

#[cfg(test)]
mod production_structured_assumptions {
    use super::*;
    use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec};
    use time::macros::date;

    #[test]
    fn production_structured_stochastic_uses_credit_model() {
        let mut deal = StructuredCredit::example().expect("example");
        deal.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.23);
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.12);
        deal.credit_model.recovery_spec.rate = 0.71;
        let config = deal
            .build_scenario_tree_config(deal.closing_date)
            .expect("config");
        let StochasticPrepaySpec::Deterministic(prepay) = config.prepay_spec else {
            panic!("deterministic default prepayment");
        };
        let StochasticDefaultSpec::Deterministic(default) = config.default_spec else {
            panic!("deterministic default model");
        };
        assert!(
            (prepay.smm(12).expect("SMM")
                - deal
                    .credit_model
                    .prepayment_spec
                    .smm(12)
                    .expect("resolved SMM"))
            .abs()
                < 1e-14
        );
        assert!(
            (default.mdr(12).expect("MDR")
                - deal
                    .credit_model
                    .default_spec
                    .mdr(12)
                    .expect("resolved MDR"))
            .abs()
                < 1e-14
        );
        assert!(
            matches!(config.recovery_spec, RecoverySpec::Constant { rate } if (rate - 0.71).abs() < 1e-14)
        );
    }

    #[test]
    fn production_structured_stochastic_includes_collateral_seasoning() {
        let mut deal = StructuredCredit::example().expect("example");
        deal.pool.assets[0].acquisition_date = Some(date!(2022 - 01 - 01));
        let config = deal
            .build_scenario_tree_config(date!(2024 - 07 - 01))
            .expect("config");
        assert_eq!(config.seasoning_months, 30);
    }
}
