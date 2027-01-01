//! NDF pricing, instrument trait, and cashflow schedule implementations.

use super::types::Ndf;
use crate::NdfQuoteConvention;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::impl_instrument_base;

impl Ndf {
    /// Estimate the forward rate when in pre-fixing mode.
    ///
    /// The forward rate is estimated in the same convention as `quote_convention`:
    /// - **BasePerSettlement**: Returns base per settlement (e.g., CNY/USD)
    /// - **SettlementPerBase**: Returns settlement per base (e.g., USD/CNY)
    fn estimate_forward_rate(
        &self,
        market: &MarketContext,
        as_of: Date,
        df_settlement_cached: Option<f64>,
    ) -> Result<f64> {
        if let Some(rate) = self.quoted_forward {
            Self::validate_rate("quoted_forward", rate)?;
            return Ok(rate);
        }

        let spot = self.spot_rate(market, as_of)?;

        let df_settlement = match df_settlement_cached {
            Some(df) => df,
            None => market
                .get_discount(self.domestic_discount_curve_id.as_str())?
                .df_between_dates(as_of, self.maturity)?,
        };

        if let Some(ref foreign_curve_id) = self.foreign_discount_curve_id {
            let foreign_disc = market.get_discount(foreign_curve_id.as_str())?;
            let df_foreign = foreign_disc.df_between_dates(as_of, self.maturity)?;
            let (df_num, df_den) = match self.quote_convention {
                NdfQuoteConvention::BasePerSettlement => (df_settlement, df_foreign),
                NdfQuoteConvention::SettlementPerBase => (df_foreign, df_settlement),
            };
            return crate::market_inputs::cip_forward_from_dfs(spot, df_num, df_den, "Ndf");
        }

        Err(finstack_quant_core::Error::Validation(format!(
            "NDF {} requires foreign_discount_curve_id or quoted_forward for pre-fixing forward estimation",
            self.id
        )))
    }

    /// Spot rate in `quote_convention` units: `quoted_spot` when set, else the
    /// `FxMatrix` rate at `as_of`.
    fn spot_rate(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        // The `FxProvider::rate` contract returns `to` per unit of `from`.
        let (from_currency, to_currency) = match self.quote_convention {
            NdfQuoteConvention::BasePerSettlement => (self.settlement_currency, self.base_currency),
            NdfQuoteConvention::SettlementPerBase => (self.base_currency, self.settlement_currency),
        };
        let missing_msg = format!(
            "NDF {} requires FxMatrix or quoted_spot to estimate a forward rate",
            self.id
        );
        crate::market_inputs::resolve_fx_matrix_spot(
            market,
            from_currency,
            to_currency,
            as_of,
            self.quoted_spot,
            Some(&missing_msg),
        )
    }

    pub(super) fn settlement_amount(&self, market: &MarketContext, as_of: Date) -> Result<f64> {
        self.settlement_amount_with_df(market, as_of, None)
    }

    fn settlement_amount_with_df(
        &self,
        market: &MarketContext,
        as_of: Date,
        df_settlement_cached: Option<f64>,
    ) -> Result<f64> {
        // Realized cash is built for an opening date on a market that knows
        // later fixings. A fixing recorded for a later date is not known yet.
        let known = market.get_information_date(as_of);
        let recorded = self.observed_fixing.filter(|_| self.fixing_date <= known);
        let observed_fixing = if let Some(fixed_rate) = recorded {
            fixed_rate
        } else if crate::market_inputs::event_has_occurred(self.fixing_date, known) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "NDF {} is past fixing date ({}) but no observed_fixing is set. \
                 Use with_observed_fixing() to set the observed rate.",
                self.id, self.fixing_date
            )));
        } else {
            self.estimate_forward_rate(market, as_of, df_settlement_cached)?
        };
        Self::validate_rate("observed_fixing", observed_fixing)?;
        // At-market NDF: the contract rate equals the market forward, so the
        // settlement amount is zero.
        let Some(contract_rate) = self.contract_rate else {
            return Ok(0.0);
        };
        Self::validate_rate("contract_rate", contract_rate)?;

        // Express both rates in settlement currency per unit of base, then
        // value the same long-base position under either quotation convention.
        let settlement_per_base = |rate: f64| match self.quote_convention {
            NdfQuoteConvention::BasePerSettlement => rate.recip(),
            NdfQuoteConvention::SettlementPerBase => rate,
        };
        Ok(self.notional.amount()
            * (settlement_per_base(observed_fixing) - settlement_per_base(contract_rate)))
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for Ndf {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn with_bumped_fx_quote(
        &self,
        relative: f64,
        as_of: Date,
    ) -> Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>> {
        let mut bumped = self.clone();
        // From the fixing date an observed fixing settles the contract and the
        // quote no longer prices it.
        if bumped.observed_fixing.is_none() || as_of < bumped.fixing_date {
            let quote = if bumped.quoted_forward.is_some() {
                bumped.quoted_forward.as_mut()?
            } else {
                bumped.quoted_spot.as_mut()?
            };
            match bumped.quote_convention {
                NdfQuoteConvention::SettlementPerBase => *quote *= 1.0 + relative,
                NdfQuoteConvention::BasePerSettlement => *quote /= 1.0 + relative,
            }
        }
        Some(Box::new(bumped))
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Ndf,
        crate::FX
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn cashflow_export_terms(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<
        finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms,
    > {
        use finstack_quant_cashflows::CashflowProvider;
        let mut terms = finstack_quant_valuations_core::instruments::cashflow_export::CashflowExportTerms::from_schedule(
            self.cashflow_schedule(market, as_of)?);
        terms.discount_curve_id = Some(self.domestic_discount_curve_id.clone());
        terms.reporting_currency = Some(self.settlement_currency);
        Ok(terms)
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.domestic_discount_curve_id.clone());
        if let Some(foreign_curve) = &self.foreign_discount_curve_id {
            deps.add_discount_curve(foreign_curve.clone());
        }
        deps.add_fx_pair(self.base_currency, self.settlement_currency);
        Ok(deps)
    }

    fn fx_exposure(&self) -> Option<(Currency, Currency)> {
        Some((self.base_currency, self.settlement_currency))
    }

    fn valuation_details(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> Option<finstack_quant_valuations_core::results::ValuationDetails> {
        let spot_overridden = self.observed_fixing.is_some()
            || self.quoted_forward.is_some()
            || self.quoted_spot.is_some();
        Some(crate::market_inputs::fx_valuation_details(
            market,
            self.base_currency,
            self.settlement_currency,
            as_of,
            spot_overridden,
        ))
    }

    #[tracing::instrument(
        name = "ndf.base_value",
        level = "debug",
        skip(self, market),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        let (pv, ccy) = self.base_value_raw_with_currency(market, as_of)?;
        Money::from_model_value(pv, ccy)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, Currency)> {
        // End-of-day policy: settlement remains live on maturity.
        if crate::market_inputs::event_has_occurred(self.maturity, as_of) {
            return Ok((0.0, self.settlement_currency));
        }

        let settlement_disc = market.get_discount(self.domestic_discount_curve_id.as_str())?;
        let df_settlement = settlement_disc.df_between_dates(as_of, self.maturity)?;

        let settlement_amount =
            self.settlement_amount_with_df(market, as_of, Some(df_settlement))?;

        Ok((settlement_amount * df_settlement, self.settlement_currency))
    }

    /// Record the fixing a theta roll passes.
    ///
    /// Theta holds the market fixed, so a fixing date in `(as_of, rolled_date]`
    /// fixes at the held level, also when the trade records the later observed
    /// rate: `quoted_forward` when the
    /// trade carries one, else the `as_of` spot (`quoted_spot` or `FxMatrix`).
    /// Either is the level the pre-fixing forward converges to at maturity
    /// under the held market.
    ///
    /// # Arguments
    /// * `market` - Market at `as_of` supplying the spot held over the roll.
    /// * `as_of` - Valuation date the roll starts from.
    /// * `rolled_date` - Date theta reprices at.
    /// * `_model` - Selected pricing model. This observation rule uses the instrument's lifecycle terms.
    fn theta_observed_state(
        &self,
        market: &MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        if self.fixing_date <= as_of || self.fixing_date > rolled_date {
            return Ok(None);
        }
        let held = match self.quoted_forward {
            Some(rate) => rate,
            None => self.spot_rate(market, as_of)?,
        };
        Ok(Some(Box::new(self.clone().with_observed_fixing(held)?)))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for Ndf {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        self.validate()?;
        if crate::market_inputs::event_has_occurred(self.maturity, as_of) {
            return crate::market_inputs::settled_schedule();
        }
        let settlement_amount = self.settlement_amount(market, as_of)?;
        let ccy = self.settlement_currency;
        let representation = if self.observed_fixing.is_some()
            && self.fixing_date <= market.get_information_date(as_of)
        {
            finstack_quant_cashflows::builder::CashflowRepresentation::Contractual
        } else {
            finstack_quant_cashflows::builder::CashflowRepresentation::Projected
        };
        let schedule = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
            vec![
                finstack_quant_core::cashflow::CashFlowParams::new(
                    self.maturity,
                    None,
                    Money::from_model_value(settlement_amount, ccy)?,
                    CFKind::DerivativeSettlement,
                    0.0,
                    None,
                )
                .build()?,
            ],
            None,
            finstack_quant_cashflows::builder::CashFlowMeta {
                representation,
                ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                )
            },
        )?;
        Ok(schedule)
    }
}
