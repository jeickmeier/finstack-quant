//! Bond pricing methods, validation, and cashflow projection.

use finstack_quant_core::Result;
use finstack_quant_core::validation;
use rust_decimal::prelude::ToPrimitive;

use super::CashflowSpec;
use super::definitions::Bond;
use crate::rates_credit::CreditFactor;

impl Bond {
    /// Compounding of the bond's OAS: `oas_quote_compounding` when set, else the
    /// bond's own `quote_compounding`.
    pub(crate) fn oas_compounding(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::math::Compounding> {
        self.instrument_pricing_overrides
            .model_config
            .oas_compounding(self.quote_compounding)
    }

    /// Whether instrument-owned inputs request the joint rates-credit family
    /// on the native default path, including short-rate inputs of other
    /// models (`implied_volatility`, `bdt_sigma`, `bk_*`) that the joint resolver must
    /// reject rather than silently ignore.
    fn has_rates_credit_factor_inputs(&self) -> bool {
        let model = &self.instrument_pricing_overrides.model_config;
        model.hw1f_sigma.is_some()
            || model.hw1f_sigma_schedule.is_some()
            || model.hw1f_mean_reversion.is_some()
            || model.hazard_sigma.is_some()
            || model.hazard_mean_reversion.is_some()
            || model.rate_credit_correlation.is_some()
            || model.bdt_sigma.is_some()
            || model.bk_sigma.is_some()
            || model.bk_mean_reversion.is_some()
            || self
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility
                .is_some()
    }

    /// Whether an input specifically requests the credit factor rather than a
    /// rates-only tree configuration.
    fn configured_credit_factor_input(&self) -> Option<&'static str> {
        let model = &self.instrument_pricing_overrides.model_config;
        [
            ("hazard_sigma", model.hazard_sigma.is_some()),
            (
                "hazard_mean_reversion",
                model.hazard_mean_reversion.is_some(),
            ),
            (
                "rate_credit_correlation",
                model.rate_credit_correlation.is_some(),
            ),
        ]
        .into_iter()
        .find_map(|(field, configured)| configured.then_some(field))
    }

    /// Whether the contractual bond carries issuer or holder exercise rights.
    ///
    /// Return floors only lift separately authorized contractual issuer calls
    /// (VALUATIONS-BONDS-05) and never create exercise rights on their own.
    pub(crate) fn has_exercise_rights(&self) -> bool {
        self.call_put
            .as_ref()
            .is_some_and(super::definitions::CallPutSchedule::has_options)
    }

    /// Resolve the instrument-native default without constraining an explicit
    /// registry model selection.
    pub(crate) fn default_pricing_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        use finstack_quant_valuations_core::pricer::ModelKey;

        if self.configured_credit_factor_input().is_some()
            || (self.credit_curve_id.is_some()
                && (self.has_exercise_rights() || self.has_rates_credit_factor_inputs()))
        {
            ModelKey::RatesCredit
        } else if self.credit_curve_id.is_some() {
            ModelKey::HazardRate
        } else if self.has_exercise_rights() {
            ModelKey::Tree
        } else {
            ModelKey::Discounting
        }
    }

    pub(crate) fn validate_model_contract(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        curves: &finstack_quant_core::market_data::context::MarketContext,
    ) -> Result<()> {
        use crate::bond::pricing::hazard;
        use finstack_quant_valuations_core::pricer::ModelKey;

        if model == ModelKey::RatesCredit
            && self.credit_curve_id.is_none()
            && let Some(field) = self.configured_credit_factor_input()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Bond '{}' configures {field} but has no credit_curve_id; add the hazard curve identifier for 'rates_credit' pricing or explicitly select a rates-only model",
                self.id
            )));
        }

        match model {
            ModelKey::Discounting | ModelKey::HazardRate if self.has_exercise_rights() => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Bond '{}' has embedded call, put, or return-floor rights; model '{}' is non-callable. Use 'tree' for rates-only optional pricing or 'rates_credit' for joint rates-credit optional pricing.",
                    self.id,
                    model.as_str()
                )));
            }
            ModelKey::HazardRate | ModelKey::RatesCredit => {
                hazard::require_hazard_curve(self, curves)?;
            }
            ModelKey::Discounting | ModelKey::Tree => {}
            _ => {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Bond '{}' does not support pricing model '{}'",
                    self.id,
                    model.as_str()
                )));
            }
        }
        Ok(())
    }

    /// Price one explicit bond model at a supplied OAS without consulting any
    /// price-driving quote stored on the instrument.
    ///
    /// The OAS is the whole spread over the risk-free curve. A model that reads a
    /// hazard curve therefore prices the promised cash, without charging default
    /// losses again.
    pub(crate) fn price_at_oas_for_model_outcome(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        oas_quote_decimal: f64,
    ) -> Result<crate::bond::pricing::tree::TreePriceOutcome> {
        self.price_at_spread(
            model,
            CreditFactor::Spread,
            curves,
            as_of,
            oas_quote_decimal,
        )
    }

    /// Price one explicit bond model at a spread whose meaning `factor` gives.
    ///
    /// The choice matters only to the models that read a hazard curve.
    fn price_at_spread(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        factor: CreditFactor,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        spread: f64,
    ) -> Result<crate::bond::pricing::tree::TreePriceOutcome> {
        use crate::bond::pricing::{
            discount, hazard,
            tree::{TreePriceOutcome, TreePricer, bond_tree_config, bond_tree_settings},
        };
        use finstack_quant_valuations_core::pricer::ModelKey;

        self.validate_model_contract(model, curves)?;
        match model {
            ModelKey::HazardRate if factor == CreditFactor::Default => Ok(TreePriceOutcome {
                amount: hazard::price_raw_with_spread(self, curves, as_of, spread)?,
                lsmc: None,
            }),
            ModelKey::Discounting | ModelKey::HazardRate => Ok(TreePriceOutcome {
                amount: discount::price_with_oas(self, curves, as_of, spread)?,
                lsmc: None,
            }),
            ModelKey::Tree => TreePricer::with_config(bond_tree_config(self, curves)?)
                .prepare(self, curves, as_of)?
                .price(spread * 10_000.0),
            ModelKey::RatesCredit => TreePricer::rates_credit(bond_tree_settings(self), factor)
                .prepare(self, curves, as_of)?
                .price(spread * 10_000.0),
            _ => Err(finstack_quant_core::Error::Validation(format!(
                "Bond '{}' does not support pricing model '{}'",
                self.id,
                model.as_str()
            ))),
        }
    }

    /// Price the bond through one explicit model, retaining stochastic
    /// diagnostics from the same run that produced PV.
    pub(crate) fn price_for_model_outcome(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Result<crate::bond::pricing::tree::TreePriceOutcome> {
        use crate::bond::pricing::tree::TreePriceOutcome;
        use crate::bond::pricing::{quote_conversions, settlement};
        use finstack_quant_valuations_core::pricer::ModelKey;

        self.validate_model_contract(model, curves)?;
        self.instrument_pricing_overrides.market_quotes.validate()?;

        // The legacy scenario spread shock is defined only on the scalar
        // discounting model. Other models require a curve or OAS bump so their
        // own state and recovery mechanics remain intact.
        if let Some(shock_bp) = self.scenario_pricing_overrides.scenario_spread_shock_bp {
            if model != ModelKey::Discounting {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "scenario_spread_shock_bp is supported only by the 'discounting' bond model; selected '{}'",
                    model.as_str()
                )));
            }
            if self
                .instrument_pricing_overrides
                .market_quotes
                .has_non_z_price_driver()
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "scenario_spread_shock_bp on bond '{}' conflicts with a price-pinning quote override; remove the quote or quote via quoted_z_spread so the shock can compose additively",
                    self.id
                )));
            }
            let z_eff = self
                .instrument_pricing_overrides
                .market_quotes
                .quoted_z_spread
                .unwrap_or(0.0)
                + shock_bp * 1e-4;
            let dirty_at_quote =
                quote_conversions::price_from_z_spread(self, curves, as_of, z_eff)?;
            let quote_date = settlement::settlement_date(self, as_of)?;
            let amount =
                settlement::quote_dirty_at_as_of(self, curves, as_of, quote_date, dirty_at_quote)?;
            return Ok(TreePriceOutcome { amount, lsmc: None });
        }

        // OAS is a model input. Every supported model applies it as the whole
        // spread over the risk-free curve; no model is silently substituted.
        if let Some(oas) = self.instrument_pricing_overrides.market_quotes.quoted_oas {
            return self.price_at_oas_for_model_outcome(model, curves, as_of, oas);
        }

        // Price, yield, and spread quote forms define settlement economics.
        // Carry from settlement back to `as_of` via the selected model's
        // qualified buyer-claim bridge (VALUATIONS-BONDS-02 §5 & -03 §2):
        // deterministic additive carry applies only to `Discounting`.
        if let Some(dirty_at_quote) = quote_conversions::settlement_dirty_from_quote_overrides(
            self, curves, as_of, model, None,
        )? {
            let quote_date = settlement::settlement_date(self, as_of)?;
            let amount = settlement::quote_dirty_at_as_of_for_model(
                self,
                model,
                curves,
                as_of,
                quote_date,
                dirty_at_quote,
            )?;
            return Ok(TreePriceOutcome { amount, lsmc: None });
        }

        self.price_at_spread(
            model,
            CreditFactor::Default,
            curves,
            as_of,
            self.curve_fit_spread.unwrap_or(0.0),
        )
    }

    /// Price the bond through one explicit model as an unrounded scalar.
    pub(crate) fn price_for_model_raw(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Result<f64> {
        Ok(self.price_for_model_outcome(model, curves, as_of)?.amount)
    }

    /// Pricing-oriented dated cashflows: coupons, amortization, and positive
    /// notional (redemption). Negative notionals (initial draw) and pure PIK
    /// accretion are excluded because they are not discounted receipt flows.
    ///
    /// When the bond has an ex-coupon convention and `as_of` falls inside the
    /// ex-coupon window of a coupon, that coupon is excluded: a buyer settling
    /// in the ex-window does not receive the imminent coupon (market standard,
    /// e.g. UK gilts). Accrued interest is correspondingly negative in that
    /// window (see [`finstack_quant_cashflows::accrual::accrued_interest`]).
    ///
    /// Internal pricing engines (discount, hazard, spread solvers) should use
    /// this instead of the public `CashflowProvider::dated_cashflows` which
    /// now returns the full signed canonical schedule.
    ///
    /// Cashflows dated exactly on `as_of` are **excluded** (strict
    /// `date > as_of`): a buyer settling on `as_of` does not receive that
    /// day's payment (settlement convention). This matches the tree and YTM
    /// engines, which always filtered `> as_of`.
    pub(crate) fn pricing_dated_cashflows(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Result<
        Vec<(
            finstack_quant_core::dates::Date,
            finstack_quant_core::money::Money,
        )>,
    > {
        self.pricing_dated_cashflows_at(curves, as_of, as_of)
    }

    /// [`Bond::pricing_dated_cashflows`] with an explicit coupon-entitlement date.
    ///
    /// Market convention (e.g. UK gilts/DMO) determines coupon entitlement by
    /// whether the **settlement** date falls on/after the ex-dividend date, not
    /// the trade/valuation date. Quote-derived metrics (YTM, YTW, Z-spread, DM,
    /// I-spread, ASW) therefore pass the quote/settlement date as
    /// `entitlement_date` so that a trade whose settlement lands inside the
    /// ex-window drops the imminent coupon, consistent with the negative
    /// accrued interest computed at the same date.
    ///
    /// # Arguments
    ///
    /// * `curves` - Market context used to build the full cashflow schedule
    ///   (floating-rate projection, amortization, custom schedules).
    /// * `as_of` - Valuation date; flows dated on or before it are excluded
    ///   (strict `date > as_of`).
    /// * `entitlement_date` - Date at which coupon entitlement is tested
    ///   against each coupon's ex-date; the quote/settlement date for market
    ///   quotes, `as_of` for model PV.
    pub(crate) fn pricing_dated_cashflows_at(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        entitlement_date: finstack_quant_core::dates::Date,
    ) -> Result<
        Vec<(
            finstack_quant_core::dates::Date,
            finstack_quant_core::money::Money,
        )>,
    > {
        let schedule = match (&self.cached_schedule, self.cashflow_spec.custom_schedule()) {
            (Some(schedule), _) | (None, Some(schedule)) => schedule,
            (None, None) => &self.full_cashflow_schedule(curves, as_of)?,
        };
        self.pricing_dated_cashflows_from_schedule(schedule, as_of, entitlement_date)
    }

    /// Filter a prebuilt schedule into holder-view pricing cashflows.
    ///
    /// Reuses one materialized schedule when multiple entitlement dates must
    /// be compared, avoiding repeated projection and schedule construction.
    pub(crate) fn pricing_dated_cashflows_from_schedule(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        as_of: finstack_quant_core::dates::Date,
        entitlement_date: finstack_quant_core::dates::Date,
    ) -> Result<
        Vec<(
            finstack_quant_core::dates::Date,
            finstack_quant_core::money::Money,
        )>,
    > {
        self.pricing_dated_cashflows_from_schedule_with_boundary(
            schedule,
            as_of,
            entitlement_date,
            false,
        )
    }

    /// Filter a prebuilt schedule for an exercise valuation that occurs on
    /// `as_of`, retaining holder cash payable immediately before that decision.
    pub(crate) fn pricing_dated_cashflows_from_schedule_inclusive(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        as_of: finstack_quant_core::dates::Date,
        entitlement_date: finstack_quant_core::dates::Date,
    ) -> Result<
        Vec<(
            finstack_quant_core::dates::Date,
            finstack_quant_core::money::Money,
        )>,
    > {
        self.pricing_dated_cashflows_from_schedule_with_boundary(
            schedule,
            as_of,
            entitlement_date,
            true,
        )
    }

    /// Whether a schedule row is cash the holder receives: excludes noncash
    /// balance events (PIK, write-downs) and the negative initial `Notional`
    /// funding draw.
    pub(crate) fn is_holder_cashflow(cf: &finstack_quant_core::cashflow::CashFlow) -> bool {
        use finstack_quant_core::cashflow::CFKind;
        cf.get_kind().is_cash_settlement()
            && !(cf.get_kind() == CFKind::Notional && cf.get_amount().amount() < 0.0)
    }

    /// Filter a prebuilt schedule into `(Date, f64)` holder-view cashflows.
    pub(crate) fn pricing_dated_flow_amounts_from_schedule(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        as_of: finstack_quant_core::dates::Date,
    ) -> Result<Vec<(finstack_quant_core::dates::Date, f64)>> {
        let ex_coupon = self.ex_terms();
        let mut flows = Vec::with_capacity(schedule.get_flows().len());
        for cf in schedule.get_flows() {
            if cf.get_date() <= as_of || !Self::entitled_cashflow(cf, ex_coupon, as_of)? {
                continue;
            }
            flows.push((cf.get_date(), cf.get_amount().amount()));
        }
        Ok(flows)
    }

    fn pricing_dated_cashflows_from_schedule_with_boundary(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        as_of: finstack_quant_core::dates::Date,
        entitlement_date: finstack_quant_core::dates::Date,
        include_as_of: bool,
    ) -> Result<
        Vec<(
            finstack_quant_core::dates::Date,
            finstack_quant_core::money::Money,
        )>,
    > {
        let ex_coupon = self.ex_terms();
        let mut flows = Vec::with_capacity(schedule.get_flows().len());
        for cf in schedule.get_flows() {
            let after_boundary = cf.get_date() > as_of || (include_as_of && cf.get_date() == as_of);
            if !after_boundary || !Self::entitled_cashflow(cf, ex_coupon, entitlement_date)? {
                continue;
            }
            flows.push((cf.get_date(), cf.get_amount()));
        }
        Ok(flows)
    }

    pub(crate) fn entitled_cashflow(
        flow: &finstack_quant_core::cashflow::CashFlow,
        ex_coupon: Option<&crate::bond::BondSettlementConvention>,
        entitlement_date: finstack_quant_core::dates::Date,
    ) -> Result<bool> {
        if !Self::is_holder_cashflow(flow) {
            return Ok(false);
        }
        if flow.get_kind().is_coupon()
            && let Some(rule) = ex_coupon
        {
            return Ok(!rule.is_detached(flow.get_date(), entitlement_date)?);
        }
        Ok(true)
    }

    /// Validate all bond parameters.
    ///
    /// Performs comprehensive validation of the bond instrument:
    /// - Issue date must be before maturity date
    /// - Notional must be positive
    /// - Coupon rate must be non-negative (for fixed-rate bonds)
    /// - Call/put prices must be positive
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` with a descriptive message if any validation fails.
    ///
    /// # Example
    ///
    /// ```
    /// use finstack_quant_valuations_fixed_income::bond::Bond;
    ///
    /// # fn main() -> finstack_quant_core::Result<()> {
    /// let bond = Bond::example()?;
    /// bond.validate()?; // Validates all parameters
    /// # Ok(())
    /// # }
    /// ```
    pub fn validate(&self) -> Result<()> {
        self.instrument_pricing_overrides.validate()?;
        validation::require_with(
            self.instrument_pricing_overrides
                .model_config
                .call_rate
                .is_none(),
            || {
                "Bond does not support model_config.call_rate, which is a term-loan rule; \
                 use call_friction_cents"
                    .to_string()
            },
        )?;
        self.metric_pricing_overrides.validate()?;
        self.scenario_pricing_overrides.validate()?;
        if let Some(ref merton_mc_config) = self.merton_mc_config {
            merton_mc_config.validate()?;
        }
        validation::require_with(self.maturity > self.issue_date, || {
            format!(
                "Bond issue date ({}) must be before maturity date ({})",
                self.issue_date, self.maturity
            )
        })?;

        validation::require_with(self.notional.amount() > 0.0, || {
            format!(
                "Bond notional must be positive, got {}",
                self.notional.amount()
            )
        })?;

        // Validate coupon rate / cashflow spec (including custom schedule currency)
        Self::validate_coupon_rate(&self.cashflow_spec, self.notional.currency())?;

        // Validate call/put prices and exercise date ranges.
        if let Some(ref call_put) = self.call_put {
            call_put.validate_for_life(self.issue_date, self.maturity, "Bond")?;
        }
        if let Some((down_bp, up_bp)) = self.effective_shocks_bp
            && (!down_bp.is_finite() || down_bp <= 0.0 || !up_bp.is_finite() || up_bp <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Bond '{}' effective_shocks_bp must contain finite positive values, got ({down_bp}, {up_bp})",
                self.id.as_str()
            )));
        }
        if let Some(issue_price) = self.issue_price {
            let v0 = issue_price.resolve(self.notional)?;
            if let Some(ref return_floor) = self.return_floor {
                let floor_v0 = return_floor.issue_price.resolve(self.notional)?;
                if (v0 - floor_v0).abs() > 1e-9 * v0.abs().max(floor_v0.abs()).max(1.0) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Bond '{}' issue_price ({v0}) conflicts with return_floor.issue_price ({floor_v0})",
                        self.id.as_str()
                    )));
                }
            }
        }
        if let Some(ref history) = self.settled_history {
            for entry in &history.flows {
                if entry.amount.currency() != self.notional.currency() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Bond '{}' settled_history entry on {} has currency {}, expected {}",
                        self.id.as_str(),
                        entry.date,
                        entry.amount.currency(),
                        self.notional.currency()
                    )));
                }
                if !entry.amount.amount().is_finite() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Bond '{}' settled_history entry on {} has non-finite amount",
                        self.id.as_str(),
                        entry.date
                    )));
                }
                if entry.date > history.through_date {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Bond '{}' settled_history entry on {} exceeds through_date {}",
                        self.id.as_str(),
                        entry.date,
                        history.through_date
                    )));
                }
            }
        }
        if let Some(ref return_floor) = self.return_floor {
            return_floor.validate()?;
            return_floor.issue_price.resolve(self.notional)?;
            let has_calls = self
                .call_put
                .as_ref()
                .is_some_and(|cp| !cp.calls.is_empty());
            if !has_calls {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Bond '{}' return_floor requires separately authorized contractual issuer calls (VALUATIONS-BONDS-05)",
                    self.id.as_str()
                )));
            }
        }

        Ok(())
    }

    /// Returns `true` when coupon cashflows depend on forward curve projection (floating FRNs).
    ///
    /// True for [`CashflowSpec::Floating`] and for [`CashflowSpec::Amortizing`] when the
    /// base specification is floating.
    pub fn has_floating_coupons(&self) -> bool {
        self.cashflow_spec.floating_rate_spec().is_some()
    }

    /// Fixed coupon terms: rate, schedule (frequency, day count, conventions)
    /// and cash/PIK type.
    ///
    /// Present for [`CashflowSpec::Fixed`] and for [`CashflowSpec::Amortizing`]
    /// over a fixed base; `None` for floating and step-up coupons.
    pub fn fixed_coupon(&self) -> Option<&finstack_quant_cashflows::builder::FixedCouponSpec> {
        self.cashflow_spec.fixed_coupon_spec()
    }

    /// Floating coupon terms: index, spread, reset rules and schedule.
    ///
    /// Present for [`CashflowSpec::Floating`] and for
    /// [`CashflowSpec::Amortizing`] over a floating base; `None` otherwise.
    pub fn floating_coupon(
        &self,
    ) -> Option<&finstack_quant_cashflows::builder::FloatingCouponSpec> {
        self.cashflow_spec.floating_coupon_spec()
    }

    /// Recursively validate fixed and step-up coupon rates (VALUATIONS-BONDS-01 §2).
    ///
    /// Exact signed cash-paid rates (including negative coupons) are admitted.
    /// PIK and split-PIK rates remain constrained to be non-negative so
    /// capitalized principal never shrinks via negative PIK accrual.
    fn validate_coupon_rate(
        spec: &CashflowSpec,
        notional_currency: finstack_quant_core::currency::Currency,
    ) -> Result<()> {
        use finstack_quant_cashflows::builder::CouponType;

        match spec {
            CashflowSpec::Fixed(s) => {
                let rate = s.rate.to_f64().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "Bond fixed coupon rate '{}' is not finite",
                        s.rate
                    ))
                })?;
                if !rate.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Bond fixed coupon rate must be finite, got {rate}"
                    )));
                }
                if !matches!(s.coupon_type, CouponType::Cash) && rate < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Bond PIK/split fixed coupon rate must be non-negative, got {rate}"
                    )));
                }
            }
            CashflowSpec::StepUp(s) => {
                let rate = s.initial_rate.to_f64().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "Bond step-up initial coupon rate '{}' is not finite",
                        s.initial_rate
                    ))
                })?;
                if !rate.is_finite() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Bond step-up initial coupon rate must be finite, got {rate}"
                    )));
                }
                if !matches!(s.coupon_type, CouponType::Cash) && rate < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Bond PIK/split step-up initial coupon rate must be non-negative, got {rate}"
                    )));
                }
                for (_, step_rate) in &s.step_schedule {
                    let r = step_rate.to_f64().ok_or_else(|| {
                        finstack_quant_core::Error::Validation(format!(
                            "Bond step-up coupon rate '{step_rate}' is not finite"
                        ))
                    })?;
                    if !r.is_finite() {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "Bond step-up coupon rate must be finite, got {r}"
                        )));
                    }
                    if !matches!(s.coupon_type, CouponType::Cash) && r < 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "Bond PIK/split step-up coupon rate must be non-negative, got {r}"
                        )));
                    }
                }
            }
            CashflowSpec::Amortizing { base, .. } => {
                if matches!(**base, CashflowSpec::Amortizing { .. }) {
                    return Err(finstack_quant_core::Error::Validation(
                        "amortizing cashflow spec cannot nest another amortizing spec".to_string(),
                    ));
                }
                if matches!(**base, CashflowSpec::Custom(_)) {
                    return Err(finstack_quant_core::Error::Validation(
                        "amortizing cashflow spec cannot wrap a custom cashflow schedule"
                            .to_string(),
                    ));
                }
                Self::validate_coupon_rate(base, notional_currency)?;
            }
            CashflowSpec::Floating(_) | CashflowSpec::ZeroCoupon(_) => {
                // No fixed coupon rate to validate
            }
            CashflowSpec::Custom(custom) => {
                if let Some(opening) = custom.schedule.get_opening()
                    && opening.balance.currency() != notional_currency
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "custom cashflow schedule opening currency ({}) does not match bond notional currency ({notional_currency})",
                        opening.balance.currency()
                    )));
                }
                for cf in custom.schedule.get_flows() {
                    if cf.get_amount().currency() != notional_currency {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "custom cashflow on {} has currency ({}), expected {notional_currency}",
                            cf.get_date(),
                            cf.get_amount().currency()
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::{CallPut, CallPutSchedule, IssuePrice, MakeWholeSpec, ReturnFloorSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::CurveId;
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::macros::date;

    fn ex_coupon_bond() -> Bond {
        let mut bond = {
    let __issue = date!(2025 - 01 - 01);
    let __maturity = date!(2030 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("EX-FLOWS".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("valid bond");
        bond.settlement_convention = Some(super::super::BondSettlementConvention {
            ex_coupon_days: 7,
            settlement_calendar_id: Some("usny".into()),
            ..Default::default()
        });
        bond
    }

    fn deterministic_credit_bond_and_market()
    -> (Bond, MarketContext, finstack_quant_core::dates::Date) {
        let as_of = date!(2025 - 01 - 01);
        let mut bond = {
    let __issue = as_of;
    let __maturity = date!(2027 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("DETERMINISTIC-CREDIT-BULLET".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("valid deterministic credit bond");
        bond.credit_curve_id = Some("ACME-HZD".into());
        bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
        bond.instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.0);
        bond.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.0);
        bond.instrument_pricing_overrides
            .model_config
            .hazard_mean_reversion = Some(0.0);
        let discount = DiscountCurve::flat(
            "USD-OIS",
            as_of,
            0.03,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("discount curve");
        let hazard = HazardCurve::flat(
            "ACME-HZD",
            as_of,
            0.02,
            0.4,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("hazard curve");
        (
            bond,
            MarketContext::new()
                .insert(discount)
                .expect("insert market curve")
                .insert(hazard)
                .expect("insert market curve"),
            as_of,
        )
    }

    #[test]
    fn pricing_flows_exclude_coupon_inside_ex_window() {
        let bond = ex_coupon_bond();
        let coupon_date = date!(2025 - 07 - 01);
        let market = MarketContext::new();

        // Inside the ex-window (5 days before the coupon): the imminent coupon
        // is not a buyer flow.
        let as_of = coupon_date - time::Duration::days(5);
        let flows = bond.pricing_dated_cashflows(&market, as_of).expect("flows");
        assert!(
            !flows.iter().any(|(d, _)| *d == coupon_date),
            "ex-period coupon must be excluded from buyer flows"
        );

        // Outside the ex-window (8 days before): the coupon is still a buyer flow.
        let as_of = coupon_date - time::Duration::days(8);
        let flows = bond.pricing_dated_cashflows(&market, as_of).expect("flows");
        assert!(
            flows.iter().any(|(d, _)| *d == coupon_date),
            "cum-coupon flows must include the next coupon"
        );
    }

    #[test]
    fn gilt_record_date_keeps_coupon_in_pricing_and_model_grid() {
        let bond = {
            let __issue = date!(2024 - 07 - 31);
            let __maturity = date!(2032 - 01 - 31);
            let __conv: crate::BondConvention = crate::BondConvention::UkGilt;
            let __rate: finstack_quant_core::types::Rate =
                finstack_quant_core::types::Rate::from_percent(1.0).expect("gilt coupon");
            finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(
                |__dec_rate| {
                    let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                        finstack_quant_cashflows::builder::ScheduleParamsInput {
                            frequency: __conv.frequency(),
                            day_count: __conv.day_count(),
                            business_day_convention: __conv.business_day_convention(),
                            calendar_id: Some(
                                __conv
                                    .calendar_id()
                                    .unwrap_or(finstack_quant_core::dates::WEEKENDS_ONLY_ID)
                                    .into(),
                            ),
                            stub: __conv.stub_convention(),
                            grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue)
                                == __issue
                                && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                                    == __maturity
                            {
                                finstack_quant_core::dates::GridMode::EndOfMonth
                            } else {
                                finstack_quant_core::dates::GridMode::Natural
                            },
                            payment_lag_days: 0,
                            adjust_accrual_dates: false,
                        },
                    )?;
                    crate::bond::Bond::builder()
                        .id("1% Treasury Gilt 2032".into())
                        .notional(Money::from((100_000_000_i64, Currency::GBP)))
                        .issue_date(__issue)
                        .maturity(__maturity)
                        .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                            finstack_quant_cashflows::builder::FixedCouponSpec {
                                coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                                rate: __dec_rate,
                                schedule: __schedule,
                            },
                        ))
                        .quote_compounding(__conv.quote_compounding())
                        .discount_curve_id("GBP-SONIA".into())
                        .settlement_convention(crate::bond::BondSettlementConvention {
                            settlement_days: __conv.settlement_days(),
                            settlement_calendar_id: match __conv {
                                crate::BondConvention::UsTreasury
                                | crate::BondConvention::UsAgency => Some("ficc_gsd".into()),
                                _ => __conv
                                    .calendar_id()
                                    .map(Into::into)
                                    .or_else(|| Some("weekends_only".into())),
                            },
                            ex_coupon_days: __conv.ex_coupon_days().unwrap_or(0),
                            ex_coupon_after_record: __conv == crate::BondConvention::UkGilt,
                            ex_coupon_calendar_id: __conv.calendar_id().map(Into::into),
                        })
                        .build()
                },
            )
        }
        .expect("gilt");
        let as_of = date!(2025 - 01 - 21);
        let discount = DiscountCurve::flat(
            "GBP-SONIA",
            as_of,
            0.0,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("flat discount curve");
        let market = MarketContext::new().insert(discount).expect("market");
        let payment = date!(2025 - 01 - 31);
        // Offline UK gilt reference in GBP. The 184-day coupon period has
        // 175 accrued days on the last cum date and 8 days remaining ex.
        for (settlement, entitled, expected_dirty, expected_accrued) in [
            (
                date!(2025 - 01 - 22),
                true,
                100_500_000.0,
                475_543.478_260_869_57,
            ),
            (
                date!(2025 - 01 - 23),
                false,
                100_000_000.0,
                -21_739.130_434_782_608,
            ),
        ] {
            let flows = bond
                .pricing_dated_cashflows(&market, settlement)
                .expect("pricing flows");
            assert_eq!(flows.iter().any(|(date, _)| *date == payment), entitled);
            let carried = crate::bond::pricing::settlement::model_dirty_at_quote_date(
                &bond,
                &market,
                as_of,
                settlement,
                100_500_000.0,
            )
            .expect("carry to settlement");
            assert_eq!(carried, expected_dirty);
            let model = crate::bond::pricing::time_basis::bond_model_schedule(&bond, settlement)
                .expect("model grid");
            assert_eq!(
                model.coupons.iter().any(|(_, _, date)| *date == payment),
                entitled
            );
            assert!(
                (model.accrued - expected_accrued).abs() < 0.01,
                "settlement {settlement}: {}",
                model.accrued
            );
        }
    }

    /// Entitlement is a settlement-date rule: a trade whose settlement lands
    /// inside the ex-window must drop the coupon even when the trade date is
    /// still cum-coupon.
    #[test]
    fn entitlement_date_controls_ex_window_exclusion() {
        let bond = ex_coupon_bond();
        let coupon_date = date!(2025 - 07 - 01);
        let market = MarketContext::new();

        // Trade 8 days before the coupon (cum at trade date), settling 5 days
        // before (inside the 7-day ex-window): the coupon is not a buyer flow.
        let trade_date = coupon_date - time::Duration::days(8);
        let settle_date = coupon_date - time::Duration::days(5);
        let flows = bond
            .pricing_dated_cashflows_at(&market, trade_date, settle_date)
            .expect("flows");
        assert!(
            !flows.iter().any(|(d, _)| *d == coupon_date),
            "coupon must be excluded when the entitlement (settlement) date is in the ex-window"
        );

        // Same trade date with entitlement also at the trade date keeps the coupon.
        let flows = bond
            .pricing_dated_cashflows_at(&market, trade_date, trade_date)
            .expect("flows");
        assert!(
            flows.iter().any(|(d, _)| *d == coupon_date),
            "coupon must be included when the entitlement date is cum-coupon"
        );
    }

    #[test]
    fn validation_rejects_non_finite_call_and_make_whole_quotes() {
        let mut bond = ex_coupon_bond();
        bond.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.01);
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2027 - 01 - 01),
                end: date!(2027 - 01 - 01),
                price_pct_of_par: f64::NAN,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        assert!(
            bond.validate()
                .expect_err("NaN call price must fail")
                .to_string()
                .contains("finite")
        );

        let call = &mut bond.call_put.as_mut().expect("schedule").calls[0];
        call.price_pct_of_par = 101.0;
        call.make_whole = Some(MakeWholeSpec {
            reference_curve_id: CurveId::new("USD-TREASURY"),
            spread_bp: f64::INFINITY,
        });
        assert!(
            bond.validate()
                .expect_err("infinite make-whole spread must fail")
                .to_string()
                .contains("make-whole")
        );
    }

    #[test]
    fn bond_validation_enforces_return_floor_and_resolved_issue_price() {
        assert!(
            Money::new(f64::NAN, Currency::USD).is_err(),
            "Money rejects NaN before it can enter IssuePrice::Amount"
        );
        let base = ex_coupon_bond();
        let invalid = [
            ReturnFloorSpec::moic(
                f64::NAN,
                crate::bond::IssuePrice::Par,
                crate::bond::ProtectionWindow::Full,
            ),
            ReturnFloorSpec::moic(
                1.0,
                crate::bond::IssuePrice::Par,
                crate::bond::ProtectionWindow::Full,
            )
            .issue_price(IssuePrice::PctOfPar(f64::NAN)),
            ReturnFloorSpec::moic(
                1.0,
                crate::bond::IssuePrice::Par,
                crate::bond::ProtectionWindow::Full,
            )
            .issue_price(IssuePrice::PctOfPar(0.0)),
            ReturnFloorSpec::moic(
                1.0,
                crate::bond::IssuePrice::Par,
                crate::bond::ProtectionWindow::Full,
            )
            .issue_price(IssuePrice::PctOfPar(-1.0)),
            ReturnFloorSpec::moic(
                1.0,
                crate::bond::IssuePrice::Par,
                crate::bond::ProtectionWindow::Full,
            )
            .issue_price(IssuePrice::Amount(Money::from((0_i64, Currency::USD)))),
            ReturnFloorSpec::moic(
                1.0,
                crate::bond::IssuePrice::Par,
                crate::bond::ProtectionWindow::Full,
            )
            .issue_price(IssuePrice::Amount(Money::from((-1_i64, Currency::USD)))),
            ReturnFloorSpec::moic(
                1.0,
                crate::bond::IssuePrice::Par,
                crate::bond::ProtectionWindow::Full,
            )
            .issue_price(IssuePrice::Amount(Money::from((100_i64, Currency::EUR)))),
        ];
        for return_floor in invalid {
            let mut bond = base.clone();
            bond.return_floor = Some(return_floor);
            assert!(
                bond.validate().is_err(),
                "invalid return-floor state must fail the Bond invariant boundary"
            );
        }
    }

    #[test]
    fn public_value_enforces_complete_bond_validation() {
        let mut bond = ex_coupon_bond();
        bond.notional = Money::from((0_i64, Currency::USD));
        let err = bond
            .value(&MarketContext::new(), date!(2025 - 01 - 02))
            .expect_err("zero bond notional must fail before market lookup");
        assert!(err.to_string().contains("positive"));
    }

    #[test]
    fn public_value_rejects_non_positive_dirty_quote() {
        let mut bond = ex_coupon_bond();
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_dirty_price_currency = Some(-1.0);
        let err = bond
            .value(&MarketContext::new(), date!(2025 - 01 - 02))
            .expect_err("negative dirty price must fail before market lookup");
        assert!(err.to_string().contains("must be positive"));
    }

    #[test]
    fn native_joint_credit_bullet_rejects_inert_correlation() {
        let (mut bond, market, as_of) = deterministic_credit_bond_and_market();
        bond.instrument_pricing_overrides
            .model_config
            .rate_credit_correlation = Some(0.5);

        let error = bond
            .value(&market, as_of)
            .expect_err("native joint-model inference must validate inert correlation");
        assert!(error.to_string().contains("inert"), "{error}");
    }

    #[test]
    fn native_joint_credit_bullet_rejects_legacy_and_scheduled_rate_inputs() {
        let (bond, market, as_of) = deterministic_credit_bond_and_market();

        let mut legacy_vol = bond.clone();
        legacy_vol
            .instrument_pricing_overrides
            .model_config
            .hw1f_sigma = None;
        legacy_vol
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.20);
        let error = legacy_vol
            .value(&market, as_of)
            .expect_err("native joint-model inference must validate legacy implied volatility");
        assert!(error.to_string().contains("implied_volatility"), "{error}");

        let mut bdt = bond.clone();
        bdt.instrument_pricing_overrides.model_config.bdt_sigma = Some(0.20);
        let error = bdt
            .value(&market, as_of)
            .expect_err("native joint-model inference must reject a BDT volatility");
        assert!(error.to_string().contains("bdt_sigma"), "{error}");

        let mut scheduled = bond;
        scheduled
            .instrument_pricing_overrides
            .model_config
            .hw1f_sigma_schedule = Some(
            PiecewiseConstantCurve::new(vec![0.0, 2.0], vec![0.01, 0.012])
                .expect("valid volatility schedule"),
        );
        let error = scheduled.value(&market, as_of).expect_err(
            "native joint-model inference must validate unsupported volatility schedules",
        );
        assert!(error.to_string().contains("hw1f_sigma_schedule"), "{error}");
    }

    #[test]
    fn native_joint_credit_bullet_checks_active_grid_support() {
        let (bond, market, as_of) = deterministic_credit_bond_and_market();
        for rates in [true, false] {
            let mut invalid = bond.clone();
            let model = &mut invalid.instrument_pricing_overrides.model_config;
            if rates {
                model.hw1f_sigma = Some(0.01);
                model.hw1f_mean_reversion = Some(1000.0);
            } else {
                model.hazard_sigma = Some(0.01);
                model.hazard_mean_reversion = Some(1000.0);
            }
            let error = invalid
                .value(&market, as_of)
                .expect_err("negative binary branch probability");
            assert!(
                error.to_string().contains("unsupported binary law"),
                "{error}"
            );
        }
    }

    #[test]
    fn explicit_hazard_rate_with_attached_joint_config_keeps_scalar_frp_price() {
        use finstack_quant_valuations_core::pricer::ModelKey;

        let (mut bond, market, as_of) = deterministic_credit_bond_and_market();
        bond.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);
        bond.instrument_pricing_overrides.model_config.hazard_sigma = Some(0.005);
        bond.instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.05);
        bond.instrument_pricing_overrides
            .model_config
            .hazard_mean_reversion = Some(0.04);
        bond.instrument_pricing_overrides
            .model_config
            .rate_credit_correlation = Some(0.25);

        assert_eq!(
            bond.default_pricing_model(),
            ModelKey::RatesCredit,
            "native inference must select the joint model when joint controls are attached"
        );

        let expected = crate::bond::pricing::hazard::price_raw(&bond, &market, as_of)
            .expect("scalar FRP price");
        let actual = bond
            .price_for_model_raw(ModelKey::HazardRate, &market, as_of)
            .expect("explicit hazard-rate price");
        assert!((actual - expected).abs() < 1.0e-12);
    }

    #[test]
    fn native_default_model_is_selected_from_bond_economics() {
        use finstack_quant_valuations_core::pricer::ModelKey;

        let vanilla = ex_coupon_bond();
        assert_eq!(vanilla.default_pricing_model(), ModelKey::Discounting);

        let mut credit = vanilla.clone();
        credit.credit_curve_id = Some("ACME-HZD".into());
        assert_eq!(credit.default_pricing_model(), ModelKey::HazardRate);

        let mut callable = vanilla;
        callable.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: date!(2027 - 01 - 01),
                end: date!(2027 - 01 - 01),
                price_pct_of_par: 100.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        assert_eq!(callable.default_pricing_model(), ModelKey::Tree);

        callable.credit_curve_id = Some("ACME-HZD".into());
        assert_eq!(callable.default_pricing_model(), ModelKey::RatesCredit);

        let mut configured_credit = credit;
        configured_credit
            .instrument_pricing_overrides
            .model_config
            .hw1f_sigma = Some(0.0);
        assert_eq!(
            configured_credit.default_pricing_model(),
            ModelKey::RatesCredit,
            "an explicit joint-factor input must not be silently ignored by the native default"
        );
    }
}
