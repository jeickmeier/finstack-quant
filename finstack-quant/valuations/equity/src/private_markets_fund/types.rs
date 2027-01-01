//! Private markets fund investment instrument type and implementations.

use crate::private_markets_fund::waterfall::{
    AllocationLedger, EquityWaterfallEngine, FundEvent, FundEventKind, PeFundWaterfallSpec,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::Instrument;
use time::macros::date;

#[cfg(test)]
thread_local! {
    pub(crate) static WATERFALL_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Private markets fund investment instrument.
///
/// Models a private equity, private credit, or alternative fund with a
/// cashflow waterfall that determines LP/GP allocation. Future LP cashflows
/// are selected relative to the caller's valuation date and optionally
/// discounted with `discount_curve_id`.
#[derive(
    PartialEq,
    Clone,
    Debug,
    finstack_quant_valuations_macros::FinancialBuilder,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct PrivateMarketsFund {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Functional currency of the fund.
    pub currency: Currency,
    /// Waterfall specification defining LP/GP allocation tiers.
    pub waterfall_spec: PeFundWaterfallSpec,
    /// Time-ordered list of fund events (contributions, proceeds, distributions).
    pub events: Vec<FundEvent>,
    /// Optional discount curve for future LP cashflows.
    ///
    /// When `None`, future cashflows are included undiscounted relative to the
    /// caller's valuation date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discount_curve_id: Option<CurveId>,
    /// Unrealized net asset value attributable to the LP, stated as of the
    /// fund's valuation date.
    ///
    /// Holder-view residual value : the fund's present
    /// value is the PV of LP cashflows strictly after the valuation date plus
    /// this NAV. When `None`, the residual value is zero — a fully realized
    /// fund prices to ~0.
    ///
    /// **Do not combine a NAV mark with forecast distribution events after
    /// the valuation date.** The NAV mark already embeds the value of the
    /// fund's future realizations, so supplying both double counts them:
    /// model either realized history + NAV mark (marked fund), or realized
    /// history + projected future events with no NAV (cashflow projection).
    /// The NAV is added undiscounted, taken as stated at the valuation date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unrealized_nav: Option<Money>,
    /// Instrument-owned pricing inputs.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[builder(default)]
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Attributes for scenario selection and tagging.
    #[serde(default)]
    #[builder(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(PrivateMarketsFund);

impl PrivateMarketsFund {
    /// Create a validated private markets fund instrument.
    ///
    /// # Arguments
    ///
    /// * `id` - Stable instrument identifier.
    /// * `currency` - Fund currency; every event amount must be in it.
    /// * `waterfall_spec` - Distribution waterfall the events are allocated
    ///   through.
    /// * `events` - Dated contributions, distributions and proceeds
    ///   (non-negative amounts).
    ///
    /// # Errors
    ///
    /// Returns the [`Instrument::validate_invariants`] error: an invalid
    /// waterfall, an event in another currency, or a negative event amount.
    pub fn new(
        id: impl Into<InstrumentId>,
        currency: Currency,
        waterfall_spec: PeFundWaterfallSpec,
        events: Vec<FundEvent>,
    ) -> finstack_quant_core::Result<Self> {
        let fund = Self {
            id: id.into(),
            currency,
            waterfall_spec,
            events,
            discount_curve_id: None,
            unrealized_nav: None,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        };
        fund.validate_invariants()?;
        Ok(fund)
    }

    /// Create a canonical example private markets fund with a simple waterfall and events.
    pub fn example() -> finstack_quant_core::Result<Self> {
        use super::waterfall::{PeFundWaterfallSpec, PeFundWaterfallTranche, WaterfallStyle};
        use finstack_quant_core::currency::Currency;
        // Build a simple European-style waterfall: Return of capital -> 8% pref -> 50% catch-up -> 80/20 promote
        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::European,
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PreferredIrr { hurdle_irr: 0.08 },
                PeFundWaterfallTranche::CatchUp { gp_share: 0.5 },
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.12,
                    lp_share: 0.8,
                    gp_share: 0.2,
                },
            ],
            ..Default::default()
        };
        spec.validate()?;
        // Define a few cashflow events: contributions in year 1, proceeds in year 3, distribution in year 4
        let events = vec![
            super::waterfall::FundEvent::contribution(
                date!(2024 - 01 - 15),
                Money::from((5_000_000_i64, Currency::USD)),
            ),
            super::waterfall::FundEvent::contribution(
                date!(2024 - 06 - 15),
                Money::from((2_000_000_i64, Currency::USD)),
            ),
            super::waterfall::FundEvent::proceeds(
                date!(2026 - 03 - 01),
                Money::from((4_000_000_i64, Currency::USD)),
                "DEAL-1",
            ),
            super::waterfall::FundEvent::distribution(
                date!(2027 - 01 - 01),
                Money::from((4_000_000_i64, Currency::USD)),
            ),
        ];
        Ok(PrivateMarketsFund::new(
            InstrumentId::new("PMF-EXAMPLE"),
            Currency::USD,
            spec,
            events,
        )?
        .with_discount_curve_id("USD-OIS"))
    }
    /// Set the discount curve for NAV present-value calculations.
    pub fn with_discount_curve_id(mut self, discount_curve_id: impl Into<CurveId>) -> Self {
        self.discount_curve_id = Some(discount_curve_id.into());
        self
    }

    /// Set the unrealized NAV attributable to the LP as of the valuation date.
    pub fn with_unrealized_nav(mut self, unrealized_nav: Money) -> Self {
        self.unrealized_nav = Some(unrealized_nav);
        self
    }

    /// Run the waterfall allocation engine on all fund events.
    pub fn run_waterfall(&self) -> finstack_quant_core::Result<AllocationLedger> {
        #[cfg(test)]
        WATERFALL_CALLS.with(|count| count.set(count.get() + 1));
        finstack_quant_valuations_core::instruments::Instrument::validate_invariants(self)?;
        let engine = EquityWaterfallEngine::new(&self.waterfall_spec);
        engine.run(&self.events)
    }

    /// Compute LP cashflows from running the waterfall.
    pub(crate) fn lp_cashflows(&self) -> finstack_quant_core::Result<Vec<(Date, Money)>> {
        let ledger = self.run_waterfall()?;
        ledger.lp_cashflows()
    }
}

// Attributable is provided via blanket impl for all Instrument types

impl Instrument for PrivateMarketsFund {
    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        self.discount_curve_id
            .as_ref()
            .filter(|_| self.unrealized_nav.is_none())
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::PrivateMarketsFund,
        crate::EQUITY
    );

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        if let Some(discount_curve_id) = &self.discount_curve_id {
            deps.add_discount_curve(discount_curve_id.clone());
        }
        Ok(deps)
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.waterfall_spec.validate()?;

        for event in &self.events {
            if event.amount.currency() != self.currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: self.currency,
                    actual: event.amount.currency(),
                });
            }
            if event.amount.amount() < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "PrivateMarketsFund event amount must be non-negative, got {} on {}",
                    event.amount.amount(),
                    event.date
                )));
            }
        }

        if let Some(nav) = self.unrealized_nav
            && nav.currency() != self.currency
        {
            return Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: self.currency,
                actual: nav.currency(),
            });
        }

        Ok(())
    }

    /// Holder-view present value of the fund position.
    ///
    /// Uses one residual-value mode at a time:
    /// - stated `unrealized_nav` as of `as_of`, with no future realization events; or
    /// - projected future LP cashflows, with no NAV mark.
    ///
    /// Realized flows on or before `as_of` are sunk and excluded.
    fn base_value(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        self.validate_invariants()?;
        if self.unrealized_nav.is_some()
            && self.events.iter().any(|event| {
                event.date > as_of
                    && matches!(
                        event.kind,
                        FundEventKind::Distribution | FundEventKind::Proceeds
                    )
            })
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "PrivateMarketsFund '{}' cannot combine unrealized_nav with future \
                 distribution/proceeds events after {as_of}; choose a NAV mark or \
                 projected-cashflow valuation mode",
                self.id
            )));
        }
        let nav = self
            .unrealized_nav
            .unwrap_or_else(|| Money::from((0_i64, self.currency)));

        let future_flows: Vec<(Date, Money)> = self
            .lp_cashflows()?
            .into_iter()
            .filter(|(d, _)| *d > as_of)
            .collect();

        let future_pv = if let Some(ref discount_curve_id) = self.discount_curve_id {
            let disc = curves.get_discount(discount_curve_id.as_str())?;
            // npv requires a cashflow to infer currency. With no future
            // LP payments the holder has only the residual NAV.
            if future_flows.is_empty() {
                return Ok(nav);
            }
            // Discount and cashflow cutoff share the caller's valuation date.
            finstack_quant_core::cashflow::npv(disc.as_ref(), as_of, &future_flows, false)?
        } else {
            let total: f64 = future_flows.iter().map(|(_, m)| m.amount()).sum();
            Money::new(total, self.currency)?
        };

        future_pv.checked_add(nav)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        self.validate_invariants()?;
        if self.unrealized_nav.is_some()
            && self.events.iter().any(|event| {
                event.date > as_of
                    && matches!(
                        event.kind,
                        FundEventKind::Distribution | FundEventKind::Proceeds
                    )
            })
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "PrivateMarketsFund '{}' cannot combine unrealized_nav with future \
                 distribution/proceeds events after {as_of}; choose a NAV mark or \
                 projected-cashflow valuation mode",
                self.id
            )));
        }
        let nav = self.unrealized_nav.map_or(0.0, |m| m.amount());
        let future_flows: Vec<(Date, Money)> = self
            .lp_cashflows()?
            .into_iter()
            .filter(|(d, _)| *d > as_of)
            .collect();
        let future_pv = if let Some(ref discount_curve_id) = self.discount_curve_id {
            use finstack_quant_core::market_data::traits::Discounting;
            let disc = curves.get_discount(discount_curve_id.as_str())?;
            if future_flows.is_empty() {
                0.0
            } else {
                let mut acc = finstack_quant_core::math::summation::NeumaierAccumulator::new();
                for (date, amount) in &future_flows {
                    acc.add(amount.amount() * disc.df_between_dates(as_of, *date)?)?;
                }
                acc.get_total()?
            }
        } else {
            future_flows.iter().map(|(_, m)| m.amount()).sum()
        };
        Ok((future_pv + nav, self.currency))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for PrivateMarketsFund {
    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let mut flows = self.lp_cashflows()?;
        flows.retain(|(d, _)| *d > as_of);
        flows.sort_by_key(|(d, _)| *d);
        finstack_quant_cashflows::schedule_from_dated_flows(
            flows,
            finstack_quant_core::cashflow::CFKind::Fixed,
            None,
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Projected,
            ),
        )
    }
}

#[cfg(test)]
mod dependency_tests {
    use super::*;

    #[test]
    fn market_dependencies_include_only_the_configured_discount_curve() {
        let mut fund = PrivateMarketsFund::example().expect("example");
        let discount_curve_id = fund
            .discount_curve_id
            .clone()
            .expect("example discount curve");

        let deps = Instrument::market_dependencies(&fund).expect("dependencies");
        assert_eq!(deps.curves.discount_curves.as_slice(), &[discount_curve_id]);

        fund.discount_curve_id = None;
        let deps = Instrument::market_dependencies(&fund).expect("dependencies without curve");
        assert!(deps.curves.discount_curves.is_empty());
    }
}

#[cfg(test)]
mod pricing_tests {
    use super::*;
    use crate::private_markets_fund::waterfall::{
        FundEvent, PeFundWaterfallSpec, PeFundWaterfallTranche,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_valuations_core::instruments::Instrument;
    use time::macros::date;

    fn fully_realized_fund() -> PrivateMarketsFund {
        // 100% LP promote tier: the LP receives the full 2M distribution.
        let spec = PeFundWaterfallSpec {
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 1.0,
                    gp_share: 0.0,
                },
            ],
            ..Default::default()
        };
        spec.validate().expect("spec should validate");
        let events = vec![
            FundEvent::contribution(
                date!(2020 - 01 - 01),
                Money::from((1_000_000_i64, Currency::USD)),
            ),
            FundEvent::distribution(
                date!(2025 - 01 - 01),
                Money::from((2_000_000_i64, Currency::USD)),
            ),
        ];
        PrivateMarketsFund::new("PMF-M13", Currency::USD, spec, events).expect("valid fund")
    }

    #[test]
    fn fully_realized_fund_prices_to_zero() {
        // Holder view: all flows are on or before the requested valuation
        // date, so the residual position value is zero.
        let fund = fully_realized_fund();
        let market = MarketContext::new();
        let as_of = date!(2025 - 06 - 01);
        let pv = fund.value(&market, as_of).expect("pv should compute");
        assert!(
            pv.amount().abs() < 1e-9,
            "fully realized fund should price to ~0, got {}",
            pv.amount()
        );
    }

    #[test]
    fn exhausted_discounted_schedule_leaves_only_the_nav() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        let as_of = date!(2025 - 01 - 01);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F)
                    .expect("discount curve"),
            )
            .expect("market");
        let fund = fully_realized_fund().with_discount_curve_id("USD-OIS");
        assert_eq!(
            fund.value(&market, as_of).expect("fully realized"),
            Money::from((0_i64, Currency::USD))
        );
        let marked = fund.with_unrealized_nav(Money::from((250_000_i64, Currency::USD)));
        assert_eq!(
            marked.value(&market, as_of).expect("marked fund"),
            Money::from((250_000_i64, Currency::USD))
        );
    }

    #[test]
    fn unrealized_nav_adds_to_pv() {
        let fund =
            fully_realized_fund().with_unrealized_nav(Money::from((750_000_i64, Currency::USD)));
        let market = MarketContext::new();
        let as_of = date!(2025 - 06 - 01);
        let pv = fund.value(&market, as_of).expect("pv should compute");
        assert!(
            (pv.amount() - 750_000.0).abs() < 1e-9,
            "PV should equal the stated unrealized NAV, got {}",
            pv.amount()
        );
    }

    #[test]
    fn canonical_pricing_includes_future_lp_flows_undiscounted_without_curve() {
        let fund = fully_realized_fund();
        let market = MarketContext::new();
        let as_of = date!(2024 - 01 - 01);
        let pv = fund.value(&market, as_of).expect("pv should compute");
        assert!(
            (pv.amount() - 2_000_000.0).abs() < 1e-6,
            "future LP distribution should be included, got {}",
            pv.amount()
        );
    }

    #[test]
    fn unrealized_nav_rejects_future_realization_events() {
        let fund =
            fully_realized_fund().with_unrealized_nav(Money::from((750_000_i64, Currency::USD)));
        let error = fund
            .base_value(&MarketContext::new(), date!(2024 - 01 - 01))
            .expect_err("NAV plus future distributions must fail");
        assert!(error.to_string().contains("valuation mode"));
    }

    #[test]
    fn unrealized_nav_currency_mismatch_errors() {
        let fund = fully_realized_fund().with_unrealized_nav(Money::from((100_i64, Currency::EUR)));
        let market = MarketContext::new();
        let result = fund.base_value(&market, date!(2025 - 01 - 01));
        assert!(matches!(
            result,
            Err(finstack_quant_core::Error::CurrencyMismatch { .. })
        ));
    }

    #[test]
    fn raw_cashflow_schedule_excludes_unrealized_nav_as_settlement_cash() {
        use finstack_quant_cashflows::CashflowProvider;

        let as_of = date!(2025 - 06 - 01);
        let market = MarketContext::new();
        // Realized history + unrealized NAV + one future capital call.
        let mut fund =
            fully_realized_fund().with_unrealized_nav(Money::from((750_000_i64, Currency::USD)));
        let call_date = date!(2026 - 01 - 01);
        fund.events.push(FundEvent::contribution(
            call_date,
            Money::from((100_000_i64, Currency::USD)),
        ));

        // Holder PV includes both unrealized NAV (750k) and future call (-100k) = 650k.
        let pv = fund.value(&market, as_of).expect("pv");
        assert!(
            (pv.amount() - 650_000.0).abs() < 1e-9,
            "got {}",
            pv.amount()
        );

        // Cashflow schedule contains ONLY the dated future LP capital call, NOT unrealized_nav at as_of.
        let schedule = fund.cashflow_schedule(&market, as_of).expect("schedule");
        assert_eq!(schedule.get_flows().len(), 1);
        assert_eq!(schedule.get_flows()[0].get_date(), call_date);
        assert_eq!(
            schedule.get_flows()[0].get_amount(),
            Money::from((-100_000_i64, Currency::USD))
        );

        // With no future LP events, schedule is empty even when unrealized_nav is non-zero.
        let nav_only =
            fully_realized_fund().with_unrealized_nav(Money::from((750_000_i64, Currency::USD)));
        let empty_sched = nav_only
            .cashflow_schedule(&market, as_of)
            .expect("schedule");
        assert!(empty_sched.get_flows().is_empty());
    }
}
