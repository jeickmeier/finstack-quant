use super::{StructuredCredit, TrancheCashflows};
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
    /// Monte Carlo stochastic pricing with explicit estimator-count and
    /// pairing configuration.
    ///
    /// # Arguments
    ///
    /// * `market` - Market context supplying the discount and forward curves.
    /// * `as_of` - Requested valuation date.
    /// * `num_paths` - Number of independent estimators; falls back only to an
    ///   explicitly configured `model_config.mc_paths` (no hidden 5,000 default).
    /// * `antithetic` - Explicit antithetic pairing flag; falls back only to an
    ///   explicitly configured `model_config.mc_antithetic` (no hidden default).
    /// * `capture` - Optional physical path selection and diagnostic fields.
    ///   Omit to retain only the aggregate pricing results.
    ///
    /// # Errors
    ///
    /// Returns the deal's validation error (including when `num_paths`,
    /// `antithetic`, or the seed policy is omitted), or the Monte Carlo
    /// pricer's error when a path cannot be simulated or discounted.
    pub fn price_stochastic(
        &self,
        market: &MarketContext,
        as_of: Date,
        num_paths: Option<usize>,
        antithetic: Option<bool>,
        capture: Option<&CaptureRequest>,
    ) -> finstack_quant_core::Result<StochasticPricingResult> {
        self.validate_for_pricing()?;
        let mode = self.resolve_mc_mode(num_paths, antithetic)?;
        self.price_stochastic_with_mode(market, as_of, mode, capture)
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

    pub(crate) fn resolve_mc_mode(
        &self,
        num_paths: Option<usize>,
        antithetic: Option<bool>,
    ) -> Result<StructuredCreditPricingMode> {
        let model_config = &self.instrument_pricing_overrides.model_config;
        let num_paths = num_paths.or(model_config.mc_paths).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "structured-credit stochastic pricing requires explicit estimator count \
                 (num_paths or model_config.mc_paths; automatic 5,000 default is retired)"
                    .into(),
            )
        })?;
        let antithetic = antithetic.or(model_config.mc_antithetic).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "structured-credit stochastic pricing requires explicit antithetic pairing \
                 (antithetic or model_config.mc_antithetic; automatic antithetic default is retired)"
                    .into(),
            )
        })?;
        if num_paths < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "structured-credit stochastic pricing requires at least 2 independent estimators, got {num_paths}"
            )));
        }
        Ok(StructuredCreditPricingMode::MonteCarlo {
            num_paths,
            antithetic,
        })
    }

    pub(crate) fn price_stochastic_base(
        &self,
        context: &MarketContext,
        effective_as_of: Date,
    ) -> finstack_quant_core::Result<StochasticPricingResult> {
        let mode = self.resolve_mc_mode(None, None)?;
        self.price_stochastic_base_with_mode(context, effective_as_of, mode)
    }

    pub(crate) fn price_stochastic_raw_with_currency(
        &self,
        context: &MarketContext,
        effective_as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        let mode = self.resolve_mc_mode(None, None)?;
        if self
            .instrument_pricing_overrides
            .model_config
            .tree_steps
            .is_some()
        {
            return Err(finstack_quant_core::Error::Validation(
                "structured-credit stochastic pricing does not accept model_config.tree_steps \
                 horizon overrides (Record 15 item 2)"
                    .into(),
            ));
        }
        let resolved = self.resolved_for_pricing()?;
        let tree_config = resolved.build_scenario_tree_config(effective_as_of)?;
        let discount_curve = context.get_discount(self.discount_curve_id.as_str())?;
        let mut config =
            StochasticPricerConfig::new(effective_as_of, discount_curve, tree_config, mode);
        config.include_same_day_cashflows = self.include_same_day_cashflows;
        config.compute_draw_spread_attribution = self.compute_draw_spread_attribution;
        if let Some(granularity) = self
            .instrument_pricing_overrides
            .model_config
            .structured_credit_pool_granularity
        {
            config = config.with_pool_granularity(granularity);
        }
        resolved.tranches.validate_structure()?;
        StochasticPricer::new(config).price_raw(&resolved, context)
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
        let effective_as_of = lifecycle.effective_as_of(market, as_of)?;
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
        if self
            .instrument_pricing_overrides
            .model_config
            .tree_steps
            .is_some()
        {
            return Err(finstack_quant_core::Error::Validation(
                "structured-credit stochastic pricing does not accept model_config.tree_steps \
                 horizon overrides (Record 15 item 2)"
                    .into(),
            ));
        }
        let resolved = self.resolved_for_pricing()?;
        let tree_config = resolved.build_scenario_tree_config(effective_as_of)?;
        let discount_curve = context.get_discount(self.discount_curve_id.as_str())?;
        let mut config =
            StochasticPricerConfig::new(effective_as_of, discount_curve, tree_config, pricing_mode);
        config.include_same_day_cashflows = self.include_same_day_cashflows;
        config.compute_draw_spread_attribution = self.compute_draw_spread_attribution;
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
        result.npv = self.scenario_pricing_overrides.apply_to_value(result.npv)?;
        result.clean_price = result.clean_price.map(|p| p * factor);
        result.dirty_price = result.dirty_price.map(|p| p * factor);
        result.pv_std_error *= factor.abs();
        let lo = result.pv_confidence_interval.0 * factor;
        let hi = result.pv_confidence_interval.1 * factor;
        result.pv_confidence_interval = (lo.min(hi), lo.max(hi));
        for tranche in &mut result.tranche_results {
            tranche.npv = self
                .scenario_pricing_overrides
                .apply_to_value(tranche.npv)?;
            tranche.price_pct = tranche.price_pct.map(|p| p * factor);
        }
        Ok(result)
    }

    fn run_stochastic_pricer(
        &self,
        config: StochasticPricerConfig,
        context: &MarketContext,
    ) -> finstack_quant_core::Result<StochasticPricingResult> {
        // Validate waterfall & capital structure directly without the retired
        // positive-performing-balance shortcut (Record 15 item 2).
        self.tranches.validate_structure()?;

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
        let (prepay, default) = self.effective_stochastic_specs()?;
        let recovery = match &self.credit_model.stochastic_recovery_spec {
            Some(spec) => spec.clone(),
            None => {
                RecoverySpec::constant(self.validated_credit_model()?.recovery_spec.get_rate(1)?)
                    .map_err(|err| finstack_quant_core::Error::Validation(err.to_string()))?
            }
        };
        let has_stochastic_channel = prepay.is_stochastic()
            || default.is_stochastic()
            || matches!(recovery, RecoverySpec::LogisticNormal { .. });
        let factor_mean_reversion = match (
            &default,
            self.credit_model.factor_mean_reversion,
            has_stochastic_channel,
        ) {
            (
                StochasticDefaultSpec::LognormalIntensity { mean_reversion, .. },
                Some(explicit),
                _,
            ) => {
                if (explicit - *mean_reversion).abs() > 1e-12 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "conflicting factor_mean_reversion ({explicit}) and LognormalIntensity mean_reversion ({mean_reversion})"
                    )));
                }
                *mean_reversion
            }
            (StochasticDefaultSpec::LognormalIntensity { mean_reversion, .. }, None, _) => {
                *mean_reversion
            }
            (_, Some(explicit), _) => explicit,
            (_, None, true) => {
                return Err(finstack_quant_core::Error::Validation(
                    "stochastic pricing requires explicit credit_model.factor_mean_reversion \
                     (>= 0.0; use 0.0 for a persistent single-draw factor)"
                        .into(),
                ));
            }
            (_, None, false) => 0.0,
        };
        // Reject unused/conflicting `credit_model.correlation_structure` on
        // non-revolver statistical pools (Record 15 item 3).
        let has_stochastic_revolver = self.pool.instruments.as_ref().is_some_and(|inst| {
            inst.revolvers.iter().any(|r| {
                matches!(
                    r.draw_repay_spec,
                    finstack_quant_valuations_fixed_income::revolving_credit::DrawRepaySpec::Stochastic(_)
                )
            })
        });
        if self.credit_model.correlation_structure.is_some() && !has_stochastic_revolver {
            return Err(finstack_quant_core::Error::Validation(
                "credit_model.correlation_structure is unused on pools without stochastic \
                 revolvers; set asset correlation directly on the stochastic default copula"
                    .into(),
            ));
        }

        let seed = self.resolve_stochastic_seed()?;
        let mut tree_config = ScenarioTreeConfig::new(
            months_to_maturity,
            factor_mean_reversion,
            prepay,
            default,
            recovery,
            seed,
        )?;

        if matches!(
            &tree_config.prepay_spec,
            StochasticPrepaySpec::RefinancingBurnout { .. }
        ) {
            let mc = self.market_conditions.as_ref().ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "RefinancingBurnout stochastic prepayment requires explicit market_conditions.refi_rate"
                        .into(),
                )
            })?;
            if !mc.refi_rate.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "refinancing rate must be finite".into(),
                ));
            }
        } else if let Some(mc) = &self.market_conditions
            && !mc.refi_rate.is_finite()
        {
            return Err(finstack_quant_core::Error::Validation(
                "refinancing rate must be finite".into(),
            ));
        }
        tree_config.market_refi_rate = self.market_conditions.as_ref().map(|mc| mc.refi_rate);
        tree_config.seasoning_months = self.pool.seasoning_months(as_of, self.closing_date)?;
        Ok(tree_config)
    }

    /// Resolve the explicit RNG seed for stochastic pricing (Record 01 item 6,
    /// Record 15 item 5). Implicit ID/date FNV seeding is retired.
    fn resolve_stochastic_seed(&self) -> Result<u64> {
        let scenario_label = self
            .instrument_pricing_overrides
            .model_config
            .mc_seed_scenario
            .as_deref();
        match (self.stochastic_seed, scenario_label) {
            (Some(seed), None) => Ok(seed),
            (None, Some(label)) => Ok(finstack_quant_models::monte_carlo::seed::derive_seed(
                &self.id, label,
            )),
            (Some(_), Some(_)) => Err(finstack_quant_core::Error::Validation(
                "specify either stochastic_seed or model_config.mc_seed_scenario, not both".into(),
            )),
            (None, None) => Err(finstack_quant_core::Error::Validation(
                "stochastic pricing requires an explicit seed (stochastic_seed or \
                 model_config.mc_seed_scenario; implicit ID/date FNV seeding is retired)"
                    .into(),
            )),
        }
    }

    fn effective_stochastic_specs(&self) -> Result<(StochasticPrepaySpec, StochasticDefaultSpec)> {
        let model = self.validated_credit_model()?;
        // The stochastic engines size defaults from a per-month rate on the
        // surviving balance; curves stated against the original balance and
        // severities by month of default are deterministic-only.
        if model.default_spec.is_target() {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic pricing supports constant, SDA and vector default curves; \
                 cumulative-loss and timing curves are deterministic-only"
                    .to_string(),
            ));
        }
        if matches!(
            model.recovery_spec.curve(),
            finstack_quant_cashflows::builder::RecoveryCurve::Vector { .. }
        ) {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic pricing uses a flat recovery rate; \
                 recovery_spec.severity_by_month is deterministic-only"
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
        if self.pool.assets.iter().any(|asset| {
            !asset.defaulted
                && asset
                    .balloon
                    .is_some_and(|b| b.extension_prob > 0.0 || b.loss_prob > 0.0)
        }) {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic pricing does not support unresolved modeled CMBS balloon splits \
                 (Record 06 item 7)"
                    .to_string(),
            ));
        }
        if model.card.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "stochastic pricing does not support active card master-trust portfolios \
                 (Record 07 item 7)"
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

    /// Explicit scalar for the revolver's spread process, independent of the
    /// copula coefficient. Rejects `Sectored` and `Matrix` structures via
    /// [`CorrelationStructure::asset_correlation`].
    pub(crate) fn revolver_asset_correlation(&self) -> Result<Option<f64>> {
        self.credit_model
            .correlation_structure
            .as_ref()
            .map(CorrelationStructure::asset_correlation)
            .transpose()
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
        let cashflows = self.tranche_cashflows(tranche_id, market, as_of)?;
        let effective_as_of = self.resolve_pricing_as_of(market, as_of)?;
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
        let eligible = |date: Date| {
            if self.include_same_day_cashflows {
                date >= as_of
            } else {
                date > as_of
            }
        };

        let mut pv = Money::from((0_i64, self.pool.get_currency()));
        for (date, amount) in &cashflows.cashflows {
            if eligible(*date) {
                let df = if *date == as_of {
                    1.0
                } else {
                    disc.df_between_dates(as_of, *date)?
                };
                let flow_pv = Money::from_model_value(amount.amount() * df, amount.currency())?;
                pv = pv.checked_add(flow_pv)?;
            }
        }
        for flow in &cashflows.detailed_flows {
            if flow.get_kind() == finstack_quant_core::cashflow::CFKind::Notional
                && flow.get_amount().amount() < 0.0
                && eligible(flow.get_date())
            {
                let df = if flow.get_date() == as_of {
                    1.0
                } else {
                    disc.df_between_dates(as_of, flow.get_date())?
                };
                let flow_pv = Money::from_model_value(
                    flow.get_amount().amount() * df,
                    flow.get_amount().currency(),
                )?;
                pv = pv.checked_add(flow_pv)?;
            }
        }

        Ok(pv)
    }

    /// Unrounded binary64 present value of tranche cashflows in the pool
    /// currency, skipping intermediate `Money` rounding (Framework #17).
    pub(crate) fn value_tranche_cashflows_raw_amount(
        &self,
        cashflows: &TrancheCashflows,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        let disc = context.get_discount(&self.discount_curve_id)?;
        let ccy = self.pool.get_currency();
        let mut raw_flows =
            Vec::with_capacity(cashflows.cashflows.len() + cashflows.detailed_flows.len());
        for &(date, amount) in &cashflows.cashflows {
            if amount.currency() != ccy {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: ccy,
                    actual: amount.currency(),
                });
            }
            raw_flows.push((date, amount.amount()));
        }
        for flow in &cashflows.detailed_flows {
            if flow.get_kind() == finstack_quant_core::cashflow::CFKind::Notional
                && flow.get_amount().amount() < 0.0
            {
                if flow.get_amount().currency() != ccy {
                    return Err(finstack_quant_core::Error::CurrencyMismatch {
                        expected: ccy,
                        actual: flow.get_amount().currency(),
                    });
                }
                raw_flows.push((flow.get_date(), flow.get_amount().amount()));
            }
        }
        let pv = finstack_quant_core::cashflow::npv_amounts(
            disc.as_ref(),
            as_of,
            &raw_flows,
            self.include_same_day_cashflows,
        )?;
        Ok((pv, ccy))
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
        deal.stochastic_seed = Some(42);
        deal.credit_model.prepayment_spec =
            PrepaymentModelSpec::constant_cpr(0.23).expect("valid model");
        deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.12).expect("valid model");
        deal.credit_model.recovery_spec =
            finstack_quant_cashflows::builder::RecoveryModelSpec::constant(
                0.71,
                deal.credit_model.recovery_spec.get_lag_months(),
            )
            .expect("valid recovery");
        let config = deal
            .build_scenario_tree_config(deal.closing_date)
            .expect("config");
        let StochasticPrepaySpec::Deterministic(prepay) = config.prepay_spec else {
            panic!("deterministic default prepayment");
        };
        let StochasticDefaultSpec::Deterministic(default) = config.default_spec else {
            panic!("deterministic default model");
        };
        // Offline Decimal twelfth roots of 77% and 88% annual survival.
        assert!((prepay.smm(12).expect("SMM") - 0.021_544_916_879_633_274).abs() < 1e-14);
        assert!((default.mdr(12, None).expect("MDR") - 0.010_596_241_035_319_002).abs() < 1e-14);
        assert!(
            matches!(config.recovery_spec, RecoverySpec::Constant { rate } if (rate - 0.71).abs() < 1e-14)
        );
    }

    #[test]
    fn production_structured_stochastic_includes_collateral_seasoning() {
        let mut deal = StructuredCredit::example().expect("example");
        deal.stochastic_seed = Some(42);
        deal.pool.assets[0].acquisition_date = Some(date!(2022 - 01 - 01));
        let config = deal
            .build_scenario_tree_config(date!(2024 - 07 - 01))
            .expect("config");
        assert_eq!(config.seasoning_months, 30);
    }
}
