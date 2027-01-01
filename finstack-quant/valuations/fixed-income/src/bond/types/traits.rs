//! Trait implementations for Bond (Instrument, Monte Carlo and cashflow source).
//!
//! The cashflow schedule source produces a signed canonical schedule that
//! preserves fees, signed notionals, and all valid cash events. PIK accretion
//! retains its classification and amount for accrual and balance replay; dated
//! settlement views omit the non-cash rows.

use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule, CashflowRepresentation};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::impl_instrument_base;

use super::CashflowSpec;
use super::definitions::Bond;

impl Bond {
    pub(crate) fn uses_oas_risk_view(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> bool {
        use finstack_quant_valuations_core::pricer::ModelKey;

        self.has_exercise_rights()
            || (self.credit_curve_id.is_some()
                && matches!(model, ModelKey::HazardRate | ModelKey::RatesCredit))
    }
}

// Explicit Instrument trait implementation (replaces macro for better IDE visibility)
impl finstack_quant_valuations_core::instruments::Instrument for Bond {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Bond,
        crate::FIXED_INCOME
    );

    fn earned_cash_interest(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        date: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        crate::earned_interest::EarnedCoupons::cash(schedule, date, self.notional.currency())
    }

    fn notional_draw_date(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.issue_date)
    }

    /// A coupon under an ex-coupon rule leaves PV on its ex-date (see
    /// `Bond::entitled_cashflow`); every other flow on its payment date.
    fn cash_entitlement_date(
        &self,
        flow: &finstack_quant_core::cashflow::CashFlow,
    ) -> finstack_quant_core::Result<Date> {
        match self.ex_terms() {
            Some(rule) if flow.get_kind().is_coupon() => rule.first_ex_date(flow.get_date()),
            _ => Ok(flow.get_date()),
        }
    }

    fn discounted_cashflow(
        &self,
        flow: &finstack_quant_core::cashflow::CashFlow,
        discount: &dyn finstack_quant_core::market_data::traits::Discounting,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<Money>> {
        if flow.get_date() <= as_of || !Self::entitled_cashflow(flow, self.ex_terms(), as_of)? {
            return Ok(None);
        }
        let oas = self
            .instrument_pricing_overrides
            .market_quotes
            .quoted_oas
            .unwrap_or(0.0);
        let factor = crate::bond::pricing::discount::cash_factor(
            self,
            discount,
            as_of,
            flow.get_date(),
            oas,
        )?;
        flow.get_amount().checked_mul_f64(factor).map(Some)
    }

    fn credit_cashflow_attribution(
        &self,
        market: &MarketContext,
        as_of: Date,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
    ) -> finstack_quant_core::Result<
        Option<finstack_quant_valuations_core::instruments::cashflow_export::CreditAttribution>,
    > {
        use crate::bond::pricing::hazard;
        use finstack_quant_valuations_core::instruments::cashflow_export::CreditAttribution;

        let hazard = hazard::require_hazard_curve(self, market)?;
        // At a quoted OAS the price is that of the promised cash.
        if self
            .instrument_pricing_overrides
            .market_quotes
            .quoted_oas
            .is_some()
        {
            return Ok(None);
        }
        let mut cash = Vec::with_capacity(schedule.get_flows().len());
        let mut recovery = Vec::new();
        let mut source = schedule.get_flows().iter().peekable();
        let ex_coupon = self.ex_terms();
        let currency = self.notional.currency();
        hazard::price_with_components(
            self,
            market,
            as_of,
            self.curve_fit_spread.unwrap_or(0.0),
            |date, factor, survival, default_pv| {
                while let Some(flow) = source.next_if(|row| row.get_date() <= date) {
                    let value = if flow.get_date() > as_of
                        && Self::entitled_cashflow(flow, ex_coupon, as_of)?
                    {
                        if flow.get_date() != date {
                            return Err(finstack_quant_core::Error::Validation(
                                "bond payment missing from the hazard attribution grid".into(),
                            ));
                        }
                        Some(flow.get_amount().checked_mul_f64(factor)?)
                    } else {
                        None
                    };
                    cash.push(value.map(|amount| (amount, survival)));
                }
                if default_pv != 0.0 {
                    recovery.push((date, Money::from_model_value(default_pv, currency)?));
                }
                Ok(())
            },
        )?;
        for flow in source {
            if flow.get_date() > as_of && Self::entitled_cashflow(flow, ex_coupon, as_of)? {
                return Err(finstack_quant_core::Error::Validation(
                    "bond payment extends beyond the hazard attribution grid".into(),
                ));
            }
            cash.push(None);
        }
        Ok(Some(CreditAttribution {
            curve_id: hazard.id().clone(),
            recovery_rate: hazard.recovery_rate(),
            cash,
            recovery,
        }))
    }

    fn validate_cashflow_export(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<()> {
        if !matches!(
            model,
            finstack_quant_valuations_core::pricer::ModelKey::Discounting
                | finstack_quant_valuations_core::pricer::ModelKey::HazardRate
        ) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "model '{model}' not supported for instrument_cashflows on bond '{}'; supported: 'discounting', 'hazard_rate'",
                self.id.as_str()
            )));
        }
        if self.has_exercise_rights() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "instrument_cashflows: static cashflow rows cannot decompose the \
                 exercise-contingent value of bond '{}' under model '{}'; request the model \
                 price directly",
                self.id.as_str(),
                model.as_str()
            )));
        }
        let quotes = &self.instrument_pricing_overrides.market_quotes;
        if (quotes.has_price_driver() && quotes.quoted_oas.is_none())
            || self
                .scenario_pricing_overrides
                .scenario_spread_shock_bp
                .is_some()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "bond '{}' requires a settlement-quote-specific decomposition to attribute its price",
                self.id
            )));
        }
        Ok(())
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        self.default_pricing_model()
    }

    fn metric_basis(
        &self,
        registry: &finstack_quant_valuations_core::metrics::MetricRegistry,
        id: &finstack_quant_valuations_core::metrics::MetricId,
    ) -> Option<finstack_quant_valuations_core::metrics::MetricBasis> {
        use finstack_quant_valuations_core::metrics::{MetricId, ShockBasis};
        use finstack_quant_valuations_core::pricer::ModelKey;

        let mut basis = registry.declared_basis(id, self.key())?;
        let base = id.base_str();
        if basis.shock == ShockBasis::DirectRate
            && (self.has_exercise_rights()
                || (self
                    .instrument_pricing_overrides
                    .market_quotes
                    .has_price_driver()
                    && self.uses_oas_risk_view(self.default_model())))
        {
            basis.shock = ShockBasis::CallableOas;
        } else if basis.shock == ShockBasis::ParSpread {
            if base == MetricId::Cs01.as_str()
                && self.has_exercise_rights()
                && !matches!(
                    self.default_model(),
                    ModelKey::HazardRate | ModelKey::RatesCredit
                )
            {
                return None;
            }
            basis.shock = self.credit_spread_basis(id);
        }
        Some(basis)
    }

    fn credit_spread_basis(
        &self,
        _id: &finstack_quant_valuations_core::metrics::MetricId,
    ) -> finstack_quant_valuations_core::metrics::ShockBasis {
        use finstack_quant_valuations_core::metrics::ShockBasis;
        use finstack_quant_valuations_core::pricer::ModelKey;

        if matches!(
            self.default_model(),
            ModelKey::HazardRate | ModelKey::RatesCredit
        ) {
            ShockBasis::ParSpread
        } else {
            ShockBasis::ZSpread
        }
    }

    fn applicable_metrics(
        &self,
        menu: &[finstack_quant_valuations_core::metrics::MetricId],
        registry: &finstack_quant_valuations_core::metrics::MetricRegistry,
    ) -> Vec<finstack_quant_valuations_core::metrics::MetricId> {
        use finstack_quant_valuations_core::metrics::MetricId;
        use finstack_quant_valuations_core::pricer::ModelKey;

        let mut metrics = registry.applicable_subset(menu, self.key());
        if !self.has_floating_coupons() {
            metrics.retain(|metric| *metric != MetricId::DiscountMargin);
        }
        if !matches!(
            self.default_model(),
            ModelKey::HazardRate | ModelKey::RatesCredit
        ) {
            metrics.retain(|metric| *metric != MetricId::BucketedCs01);
            if self.has_exercise_rights() {
                metrics.retain(|metric| *metric != MetricId::Cs01);
            }
        }
        metrics
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        finstack_quant_core::money::Money::from_model_value(
            finstack_quant_valuations_core::instruments::Instrument::base_value_raw(
                self, curves, as_of,
            )?,
            self.notional.currency(),
        )
    }

    fn base_value_raw(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<f64> {
        // Instrument-native default path: the unshocked pricing-policy value
        // without entering the public instrument lifecycle. Explicit registry
        // pricing bypasses inference and calls `price_for_model_raw` with the
        // caller-selected model.
        self.price_for_model_raw(self.default_pricing_model(), curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        Ok((
            finstack_quant_valuations_core::instruments::Instrument::base_value_raw(
                self, curves, as_of,
            )?,
            self.notional.currency(),
        ))
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let Some(credit_curve_id) = &self.credit_curve_id {
            deps.add_credit_curve(credit_curve_id.clone());
        }
        if let Some(rate_spec) = self.cashflow_spec.floating_rate_spec() {
            if let Some(id) = &rate_spec.forward_curve_id {
                deps.add_forward_curve(id.clone());
            }
            deps.add_series_id(finstack_quant_core::market_data::fixings::fixing_series_id(
                rate_spec.index_id.as_str(),
            ));
        }
        if let Some(call_put) = &self.call_put {
            for option in call_put.calls.iter().chain(&call_put.puts) {
                if let Some(make_whole) = &option.make_whole {
                    deps.add_discount_curve(make_whole.reference_curve_id.clone());
                }
            }
        }
        if let Some(curve_id) = &self
            .instrument_pricing_overrides
            .model_config
            .tree_discount_curve_id
        {
            deps.add_discount_curve(curve_id.clone());
        }
        if let Some(curve_id) = &self
            .instrument_pricing_overrides
            .model_config
            .asw_forward_curve_id
        {
            deps.add_forward_curve(curve_id.clone());
        }
        if let Some(curve_id) = &self
            .instrument_pricing_overrides
            .model_config
            .government_curve_id
        {
            deps.add_discount_curve(curve_id.clone());
        }
        Ok(deps)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();

    fn scenario_spread_shock_supported(&self) -> bool {
        // Mirrors the guards in `base_value`: the shock is exact only for
        // bonds without embedded options, without an assigned credit curve,
        // and without a price-pinning quote other than `quoted_z_spread`.
        !self.has_exercise_rights()
            && self.credit_curve_id.is_none()
            && !self
                .instrument_pricing_overrides
                .market_quotes
                .has_non_z_price_driver()
    }

    /// Validate the complete bond boundary before every public pricing call.
    ///
    /// Builders and deserializers can construct a `Bond` without using the
    /// convenience constructors, so the pricing lifecycle must enforce the
    /// same economic invariants as [`Bond::validate`].
    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn last_payment_date(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<Option<finstack_quant_core::dates::Date>> {
        let schedule =
            finstack_quant_cashflows::CashflowProvider::cashflow_schedule(self, curves, as_of)?;
        Ok(schedule
            .get_flows()
            .iter()
            .map(|flow| flow.get_date())
            .chain(self.expiry())
            .max())
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }

    fn expiry(&self) -> Option<finstack_quant_core::dates::Date> {
        Some(self.maturity)
    }

    fn repo_curve_id(&self) -> Option<CurveId> {
        self.repo_curve_id.clone()
    }
}

impl Bond {
    /// Reject embedded bondholder or issuer rights that the Merton MC payoff
    /// kernel does not model.
    pub(crate) fn validate_merton_mc_embedded_rights(&self) -> finstack_quant_core::Result<()> {
        if self.has_exercise_rights() || self.return_floor.is_some() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC pricing does not support embedded call, put, or return-floor rights for bond '{}'; select model 'tree' for rates-only optionality or 'rates_credit' for joint rates-credit optionality",
                self.id
            )));
        }
        Ok(())
    }

    /// Advanced Merton Monte Carlo structural-credit price for this bond.
    ///
    /// Host and registry callers should use
    /// [`Instrument::price_with_metrics`](finstack_quant_valuations_core::instruments::Instrument::price_with_metrics)
    /// with [`ModelKey::MertonMc`](finstack_quant_valuations_core::pricer::ModelKey::MertonMc)
    /// (Python: `Bond.price` / `price_instrument(..., model="merton_mc")`).
    /// This method remains for tests and calibration that need the typed
    /// `MertonMcResult` without the valuation envelope.
    ///
    /// Extracts the coupon rate from the bond's `CashflowSpec` and drives the
    /// simulation on ACT/365F with the remaining coupon dates as exact knots.
    /// Accrual fractions keep the contract's coupon day count and any required
    /// ACT/ACT (ICMA) quasi-coupon context. The full next coupon is paid, so
    /// `dirty_price_pct` is the simulated PV and `clean_price_pct` subtracts
    /// the accrued interest at `as_of`.
    ///
    /// If the config's `pik_schedule` is `Uniform(Cash)` (the default),
    /// this method overrides it based on the bond's `CouponType`:
    /// - `CouponType::Cash` → `Uniform(Cash)`
    /// - `CouponType::Pik` → `Uniform(Pik)`
    /// - `CouponType::split(c)` → `Uniform(Split{c, 1-c})`
    ///
    /// If the config already has a non-default `pik_schedule`, it is used
    /// as-is (the config schedule takes precedence).
    ///
    /// # Arguments
    ///
    /// * `config` - Structural-credit dynamics, recovery, PIK behavior and
    ///   time discretization for this simulation. The independent-estimator
    ///   count, antithetic flag and seed label come from this bond's
    ///   `instrument_pricing_overrides.model_config` (`mc_paths`,
    ///   `mc_antithetic`, `mc_seed_scenario`), with the registry
    ///   `merton_pik_bond` defaults. The seed is derived from the bond id and
    ///   seed label only, and each path draws its asset normals and
    ///   barrier-bridge uniforms before any coupon election. Two runs of the
    ///   same bond with the same path count, antithetic flag, label and time
    ///   grid therefore simulate the same asset paths, for example under a
    ///   cash and a PIK schedule: the runs use common random numbers and much
    ///   of their sampling error cancels in a difference of prices. Set a
    ///   different `mc_seed_scenario` for an independent run.
    /// * `discount_rate` - Flat annual continuously compounded decimal rate
    ///   for path and benchmark discounting when `config.cashflow_dfs` is absent.
    ///   The Merton model supplies its own drift rate.
    /// * `as_of` - Valuation date from which remaining maturity and coupon times
    ///   are measured under the bond cashflow day-count convention.
    /// * `capture` - Optional diagnostics on physical trajectories of the pricing run,
    ///   independent of the PIK election and calibration streams.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the bond contains call, put, or
    /// return-floor rights because this Merton payoff kernel does not model
    /// issuer or holder exercise. Use the rates-only `tree` model or the joint
    /// `rates_credit` model for embedded optionality. Other errors report
    /// unsupported cashflow shapes, invalid dates, or invalid MC inputs.
    pub fn price_merton_mc(
        &self,
        config: &crate::MertonMcConfig,
        discount_rate: f64,
        as_of: finstack_quant_core::dates::Date,
        capture: Option<&finstack_quant_models::capture::PathRequest>,
    ) -> finstack_quant_core::Result<crate::bond::pricing::merton_mc::MertonMcResult> {
        self.validate_merton_mc_embedded_rights()?;
        if config.calibration.is_some() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Bond::price_merton_mc does not run config.calibration for bond '{}'; \
                 use price_with_metrics with ModelKey::MertonMc (SimpleBondMertonMcPricer) \
                 or run calibrate_parameter_to_market explicitly (VALUATIONS-BONDS-09 §9)",
                self.id.as_str()
            )));
        }
        let _capture_scope = finstack_quant_models::capture::enter_direct_price(capture.copied());
        let run = self.merton_mc_run(capture.copied())?;
        self.price_merton_mc_with_run(config, &run, discount_rate, as_of)
    }

    /// Resolve physical sampling and the reporting currency for the full
    /// direct or registered Merton price. Calibration uses a separate run.
    pub(crate) fn merton_mc_run(
        &self,
        capture: Option<finstack_quant_models::capture::PathRequest>,
    ) -> finstack_quant_core::Result<crate::bond::pricing::merton_mc::MertonMcRun> {
        let mut run = crate::bond::pricing::merton_mc::MertonMcRun::resolve(
            &self.id,
            &self.instrument_pricing_overrides.model_config,
        )?;
        run.capture = capture.map(|request| (request, self.notional.currency()));
        Ok(run)
    }

    /// Merton Monte Carlo price with explicit sampling settings.
    ///
    /// Shared by [`Bond::price_merton_mc`] and the low-path market calibration.
    pub(crate) fn price_merton_mc_with_run(
        &self,
        config: &crate::MertonMcConfig,
        run: &crate::bond::pricing::merton_mc::MertonMcRun,
        discount_rate: f64,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<crate::bond::pricing::merton_mc::MertonMcResult> {
        use crate::bond::pricing::merton_mc::{MertonBondTerms, MertonMcEngine};
        use crate::{MertonMcConfig, PikMode, PikSchedule};
        use finstack_quant_cashflows::builder::CouponType;

        self.validate_merton_mc_embedded_rights()?;
        if self.has_custom_cashflows() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC pricing does not support custom cashflow schedules (bond '{}'): the engine \
                 rebuilds contractual coupon amounts from cashflow_spec rates",
                self.id.as_str()
            )));
        }

        let notional = self.notional.amount();

        let coupon_type = match &self.cashflow_spec {
            CashflowSpec::Fixed(spec) => spec.coupon_type,
            CashflowSpec::ZeroCoupon(_) => CouponType::Cash,
            CashflowSpec::Floating(_) => {
                return Err(finstack_quant_core::Error::Validation(
                    "Merton MC pricing requires a fixed-coupon or zero-coupon bond".to_string(),
                ));
            }
            CashflowSpec::StepUp(spec) => spec.coupon_type,
            // The Merton MC engine simulates a constant notional with full
            // bullet redemption at maturity; silently extracting the base
            // coupon (the previous behavior) priced amortizers as bullets.
            CashflowSpec::Amortizing { .. } => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Merton MC pricing does not support amortizing bonds (bond '{}'): the \
                     engine assumes constant notional with bullet redemption at maturity; \
                     the amortization schedule would be ignored",
                    self.id
                )));
            }
            CashflowSpec::Custom(_) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Merton MC pricing does not support custom cashflow schedules (bond '{}')",
                    self.id
                )));
            }
        };

        let schedule = crate::bond::pricing::time_basis::bond_model_schedule(self, as_of)?;
        let terms = MertonBondTerms {
            calendar: Some((as_of, &schedule)),
            notional,
            maturity_years: schedule.maturity_years,
            coupons: schedule
                .coupons
                .iter()
                .zip(schedule.coupon_rates.iter())
                .map(|(&(t, accrual, _), &rate)| (t, accrual, rate))
                .collect(),
            settlement_clean_accrued: (crate::bond::pricing::settlement::settlement_date(
                self, as_of,
            )
            .ok()
                == Some(as_of))
            .then_some(schedule.accrued),
            quote_compounding: self.quote_compounding,
        };

        // If the config uses the default schedule, derive from bond's CouponType
        let effective_config;
        let config_ref = if matches!(config.pik_schedule, PikSchedule::Uniform(PikMode::Cash)) {
            let bond_mode = match coupon_type {
                CouponType::Cash => PikMode::Cash,
                CouponType::Pik => PikMode::Pik,
                CouponType::Split { .. } => PikMode::Split {
                    cash_fraction: coupon_type.get_cash_fraction(),
                },
            };
            if !matches!(bond_mode, PikMode::Cash) {
                effective_config = MertonMcConfig {
                    pik_schedule: PikSchedule::Uniform(bond_mode),
                    ..config.clone()
                };
                &effective_config
            } else {
                config
            }
        } else {
            config
        };

        MertonMcEngine::price_terms(&terms, config_ref, run, discount_rate)
    }

    /// Price this bond with Merton MC using an explicit PCG stage stream offset
    /// and optional settlement buyer-claim date `quote_date` (`J(θ)` per
    /// VALUATIONS-BONDS-09 §3 & §5).
    pub(crate) fn price_merton_mc_with_stage(
        &self,
        config: &crate::MertonMcConfig,
        run: &crate::bond::pricing::merton_mc::MertonMcRun,
        discount_rate: f64,
        as_of: finstack_quant_core::dates::Date,
        stream_offset: u64,
        buyer_quote_date: Option<finstack_quant_core::dates::Date>,
    ) -> finstack_quant_core::Result<crate::bond::pricing::merton_mc::MertonMcResult> {
        use crate::bond::pricing::merton_mc::{MertonBondTerms, MertonMcEngine, MertonSimOptions};
        use crate::{MertonMcConfig, PikMode, PikSchedule};
        use finstack_quant_cashflows::builder::CouponType;

        self.validate_merton_mc_embedded_rights()?;
        if self.has_custom_cashflows() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Merton MC pricing does not support custom cashflow schedules (bond '{}')",
                self.id
            )));
        }
        let notional = self.notional.amount();
        let coupon_type = match &self.cashflow_spec {
            CashflowSpec::Fixed(spec) => spec.coupon_type,
            CashflowSpec::ZeroCoupon(_) => CouponType::Cash,
            CashflowSpec::Floating(_) => {
                return Err(finstack_quant_core::Error::Validation(
                    "Merton MC pricing requires a fixed-coupon or zero-coupon bond".to_string(),
                ));
            }
            CashflowSpec::StepUp(spec) => spec.coupon_type,
            CashflowSpec::Amortizing { .. } => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Merton MC pricing does not support amortizing bonds (bond '{}')",
                    self.id
                )));
            }
            CashflowSpec::Custom(_) => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Merton MC pricing does not support custom cashflow schedules (bond '{}')",
                    self.id
                )));
            }
        };

        let schedule = crate::bond::pricing::time_basis::bond_model_schedule(self, as_of)?;
        let (buyer_claim_cutoff_time, detached_mask) = match buyer_quote_date {
            Some(quote_date) if quote_date > as_of => {
                let cutoff_t = (quote_date - as_of).whole_days() as f64 / 365.0;
                let ex_terms = self.ex_terms();
                let mut mask = Vec::with_capacity(schedule.coupons.len());
                for &(_, _, coupon_date) in &schedule.coupons {
                    let detached = coupon_date <= quote_date
                        || match ex_terms {
                            Some(rule) => rule.is_detached(coupon_date, quote_date)?,
                            None => false,
                        };
                    mask.push(detached);
                }
                (Some(cutoff_t), Some(mask))
            }
            _ => (None, None),
        };

        let terms = MertonBondTerms {
            calendar: Some((as_of, &schedule)),
            notional,
            maturity_years: schedule.maturity_years,
            coupons: schedule
                .coupons
                .iter()
                .zip(schedule.coupon_rates.iter())
                .map(|(&(t, accrual, _), &rate)| (t, accrual, rate))
                .collect(),
            settlement_clean_accrued: (crate::bond::pricing::settlement::settlement_date(
                self, as_of,
            )
            .ok()
                == Some(as_of))
            .then_some(schedule.accrued),
            quote_compounding: self.quote_compounding,
        };

        let effective_config;
        let config_ref = if matches!(config.pik_schedule, PikSchedule::Uniform(PikMode::Cash)) {
            let bond_mode = match coupon_type {
                CouponType::Cash => PikMode::Cash,
                CouponType::Pik => PikMode::Pik,
                CouponType::Split { .. } => PikMode::Split {
                    cash_fraction: coupon_type.get_cash_fraction(),
                },
            };
            if !matches!(bond_mode, PikMode::Cash) {
                effective_config = MertonMcConfig {
                    pik_schedule: PikSchedule::Uniform(bond_mode),
                    ..config.clone()
                };
                &effective_config
            } else {
                config
            }
        } else {
            config
        };

        MertonMcEngine::price_terms_with_options(
            &terms,
            config_ref,
            run,
            discount_rate,
            &MertonSimOptions {
                stream_offset,
                buyer_claim_cutoff_time,
                detached_coupon_mask: detached_mask.as_deref(),
            },
        )
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for Bond {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.notional))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let schedule = self.full_cashflow_schedule(curves, as_of)?;

        let representation = if self.has_floating_coupons() {
            CashflowRepresentation::Projected
        } else {
            CashflowRepresentation::Contractual
        };

        let (flows, notional, meta) = schedule.into_parts();
        CashFlowSchedule::from_flows(
            flows,
            notional,
            CashFlowMeta {
                representation,
                ..meta
            },
        )
    }
}

#[cfg(test)]
mod dependency_tests {
    use super::*;

    #[test]
    fn floating_bond_uses_the_canonical_fixing_series_id() {
        let bond = Bond::example_floating().expect("floating bond example");
        let CashflowSpec::Floating(spec) = &bond.cashflow_spec else {
            unreachable!("floating example must have a floating coupon");
        };
        let expected = finstack_quant_core::market_data::fixings::fixing_series_id(
            spec.rate_spec.index_id.as_str(),
        );

        let deps =
            finstack_quant_valuations_core::instruments::Instrument::market_dependencies(&bond)
                .expect("dependencies");
        assert_eq!(deps.series_ids, vec![expected]);
    }
}

#[cfg(test)]
mod metrics_equivalent_tests {
    use super::*;
    use finstack_quant_cashflows::builder::{AmortizationSpec, CouponType};
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_valuations_core::instruments::Instrument;

    fn pik_step_up_spec() -> CashflowSpec {
        let mut spec =
            CashflowSpec::step_up(0.05, vec![], Tenor::semi_annual(), DayCount::Thirty360)
                .expect("finite step-up coupon");
        if let CashflowSpec::StepUp(ref mut s) = spec {
            s.coupon_type = CouponType::Pik;
        }
        spec
    }

    fn pik_floating_spec() -> CashflowSpec {
        let bond = Bond::example_floating().expect("floating bond example");
        let mut spec = bond.cashflow_spec;
        if let CashflowSpec::Floating(ref mut s) = spec {
            s.coupon_type = CouponType::Pik;
        }
        spec
    }

    /// VALUATIONS-BONDS-01 §7: `Bond` retires its custom `metrics_equivalent`
    /// override and never silently converts PIK coupons to cash or strips
    /// `merton_mc_config` when computing spread/yield metrics.
    #[test]
    fn bond_metrics_equivalent_is_retired_for_cash_pik_and_merton() {
        use crate::MertonMcConfig;
        use finstack_quant_models::credit::{AssetDynamics, MertonBarrierType, MertonModel};
        use finstack_quant_valuations_core::metrics::MetricId;
        use finstack_quant_valuations_core::pricer::ModelKey;

        let cash_bond = Bond::example().expect("bond example");
        assert!(
            cash_bond
                .metrics_equivalent(ModelKey::HazardRate, &[MetricId::ZSpread])
                .is_none()
        );
        assert!(
            Bond::example_floating()
                .expect("floating")
                .metrics_equivalent(ModelKey::HazardRate, &[MetricId::ZSpread])
                .is_none()
        );

        let merton = MertonModel::new(
            200.0,
            0.25,
            100.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("Merton model");
        for spec in [
            pik_step_up_spec(),
            pik_floating_spec(),
            CashflowSpec::amortizing(pik_step_up_spec(), AmortizationSpec::None),
            CashflowSpec::amortizing(pik_floating_spec(), AmortizationSpec::None),
        ] {
            let mut bond = Bond::example().expect("bond example");
            bond.cashflow_spec = spec;
            bond = bond
                .with_merton_mc_config(MertonMcConfig::new(merton.clone(), 0.4, 12).expect("cfg"));
            assert!(
                bond.metrics_equivalent(ModelKey::HazardRate, &[MetricId::ZSpread])
                    .is_none()
            );
            assert!(
                bond.metrics_equivalent(ModelKey::MertonMc, &[MetricId::ZSpread])
                    .is_none()
            );
        }
    }
}
