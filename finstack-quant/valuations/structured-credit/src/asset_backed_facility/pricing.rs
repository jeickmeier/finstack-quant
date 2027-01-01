//! Facility projection through the structured-credit engine: the synthetic
//! two-class deal, the facility note's flows, the commitment fee and
//! the residual, plus the `Instrument` / `CashflowScheduleSource` impls.

use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::dates::{Date, DateExt, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::money::Money;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};

use super::types::{AmortizationEvent, AssetBackedFacility};
use crate::structured_credit::{
    CallAssumption, CoverageRules, CoverageTestSpec, EarlyAmortizationSpec, LossAllocationPolicy,
    LossRecognition, Metadata, SimulationDiagnostics, StructuredCredit, Tranche, TrancheCashflows,
    TrancheStructure, WaterfallRules,
};
use crate::structured_credit::{TrancheDraw, TrancheReadvance};
use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricId, MetricRegistry, ShockBasis};
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;

/// Identifier of the synthetic facility note.
pub const FACILITY_TRANCHE_ID: &str = "FACILITY";
/// Identifier of the synthetic residual class.
pub const RESIDUAL_TRANCHE_ID: &str = "RESIDUAL";

/// Projected cashflows of a facility and its residual.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FacilityProjection {
    /// Interest and principal paid to the facility note.
    pub facility: TrancheCashflows,
    /// Cash paid to the residual class.
    pub residual: TrancheCashflows,
    /// Commitment fee accrued on `commitment − opening facility balance` per
    /// accrual period while the line revolves, paid on the period's payment
    /// date.
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, Money)>")]
    pub commitment_fees: Vec<(Date, Money)>,
    /// Lender draws applied (scheduled draws and re-advances) per payment
    /// date: cash the lender advances, an outflow in the lender's IRR.
    #[serde(default)]
    #[schemars(with = "Vec<(finstack_quant_core::wire::DateWire, Money)>")]
    pub draws: Vec<(Date, Money)>,
    /// Per-period deal record of the synthetic deal.
    pub diagnostics: SimulationDiagnostics,
}

impl FacilityProjection {
    /// Every cashflow to the lender in date order, summed per date:
    /// interest, principal and commitment fees as inflows, draws (scheduled draws
    /// and re-advances) as outflows.
    ///
    /// # Errors
    ///
    /// Returns `Error::CurrencyMismatch` when two flows on one date carry
    /// different currencies.
    pub fn lender_cashflows(&self) -> finstack_quant_core::Result<Vec<(Date, Money)>> {
        let mut by_date: std::collections::BTreeMap<Date, Money> =
            std::collections::BTreeMap::new();
        let draws = self
            .draws
            .iter()
            .map(|(date, amount)| (*date, amount.checked_neg()));
        for (date, amount) in self
            .facility
            .cashflows
            .iter()
            .chain(&self.commitment_fees)
            .map(|(date, amount)| (*date, *amount))
            .chain(draws)
        {
            match by_date.entry(date) {
                std::collections::btree_map::Entry::Occupied(mut total) => {
                    let sum = total.get().checked_add(amount)?;
                    *total.get_mut() = sum;
                }
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert(amount);
                }
            }
        }
        Ok(by_date.into_iter().collect())
    }
}

impl AssetBackedFacility {
    /// The two-class structured-credit deal the engine runs for this
    /// facility.
    ///
    /// The facility note is a senior class sized at `drawn` paying the
    /// margin over the index (or the fixed all-in rate); the residual is an
    /// equity class sized at the collateral balance less `drawn`
    /// (attachment points derived from the balances). A
    /// `CoverageTestType::BorrowingBase` test at 1.0 with a `PayDownSenior`
    /// action sits after the note's interest so a deficiency repays the
    /// facility ahead of the residual and suspends reinvestment. Collateral
    /// principal is reinvested until the effective revolving end (asset and
    /// rep-line pools; instrument collateral amortizes from closing), loss
    /// and excess-spread amortization events map onto the early-amortization
    /// rules, and a term-out ends in a deal call on [`Self::repayment_date`]
    /// that liquidates the collateral at `liquidation_price_pct` and repays
    /// the facility.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when the facility fails [`Self::validate`]
    /// or the synthetic deal fails the deal validation.
    pub fn synthesized_deal(&self) -> finstack_quant_core::Result<StructuredCredit> {
        self.validate()?;
        let currency = self.collateral.get_currency();
        let collateral_bal = self.collateral.total_balance()?;
        let residual_balance = self.residual_capital.unwrap_or_else(|| {
            let diff = (collateral_bal.amount() - self.drawn.amount()).max(0.0);
            Money::from_model_value(diff, currency).unwrap_or_else(|_| Money::zero(currency))
        });
        let repayment_date = self.repayment_date()?;

        let coupon = self.rate.clone();
        // When closing drawn principal is zero against a live commitment, anchor
        // the senior tranche's original capacity to `commitment` with current
        // balance `0` so live draws and commitment fees operate on the shared
        // waterfall without requiring positive closing drawn par.
        let note_original = if self.drawn.amount() > 0.0 {
            self.drawn
        } else {
            self.commitment
        };
        let mut note = Tranche::from_balance(
            FACILITY_TRANCHE_ID,
            TrancheSeniority::Senior,
            note_original,
            coupon,
            self.maturity,
        )?;
        note.current_balance = self.drawn;
        note.frequency = self.frequency;
        note.day_count = self.day_count;

        let mut tranches_vec = Vec::with_capacity(2);
        if residual_balance.amount() > 0.0 {
            let mut residual_class = Tranche::from_balance(
                RESIDUAL_TRANCHE_ID,
                TrancheSeniority::Equity,
                residual_balance,
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                self.maturity,
            )?;
            residual_class.frequency = self.frequency;
            residual_class.day_count = self.day_count;
            tranches_vec.push(residual_class);
        } else {
            // Represent a named residual entitlement with zero nominal face
            // when drawn equals or exceeds closing collateral balance.
            let mut residual_class = Tranche::from_balance(
                RESIDUAL_TRANCHE_ID,
                TrancheSeniority::Equity,
                Money::from_model_value(1.0, currency)?,
                RateSpec::Fixed {
                    rate: rust_decimal::Decimal::new(0, 1),
                },
                self.maturity,
            )?;
            residual_class.current_balance = Money::zero(currency);
            residual_class.frequency = self.frequency;
            residual_class.day_count = self.day_count;
            tranches_vec.push(residual_class);
        }
        tranches_vec.push(note);
        // Residual first: the stochastic validator wants the first-loss class
        // declared first.
        let tranches = TrancheStructure::new(tranches_vec)?;

        let mut pool = self.collateral.clone();
        // Do not synthesize a default reinvestment period from collateral type:
        // honor the explicitly configured facility reinvestment (or existing
        // pool reinvestment if authored on the pool).
        if let Some(reinvestment) = &self.reinvestment {
            pool.reinvestment_period = Some(reinvestment.clone());
        }

        let max_loss = self
            .amortization_events
            .iter()
            .find_map(|event| match event {
                AmortizationEvent::CumulativeLoss {
                    max_cumulative_loss,
                } => Some(*max_cumulative_loss),
                _ => None,
            });
        let min_excess_spread = self
            .amortization_events
            .iter()
            .find_map(|event| match event {
                AmortizationEvent::ExcessSpread {
                    min_excess_spread_3m,
                } => Some(*min_excess_spread_3m),
                _ => None,
            });
        let waterfall_rules =
            (max_loss.is_some() || min_excess_spread.is_some()).then(|| WaterfallRules {
                early_amortization: Some(EarlyAmortizationSpec {
                    max_cumulative_loss: max_loss,
                    min_excess_spread_3m: min_excess_spread,
                    ..EarlyAmortizationSpec::default()
                }),
                ..WaterfallRules::default()
            });

        let months = i32::try_from(self.frequency.months().unwrap_or(1)).unwrap_or(1);
        let mut builder = StructuredCredit::builder()
            .id(self.id.clone())
            .deal_type(pool.deal_type)
            .pool(pool)
            .tranches(tranches)
            .closing_date(self.closing_date)
            .first_payment_date(self.closing_date.add_months(months)?)
            .maturity(self.maturity)
            .frequency(self.frequency)
            .quote_compounding(self.quote_compounding)
            .discount_curve_id(self.discount_curve_id.clone())
            .credit_model(self.credit_model.clone())
            .deal_metadata(Metadata::default())
            .hedge_swaps(Vec::new())
            .attributes(self.attributes.clone())
            .coverage_triggers(vec![CoverageTestSpec::borrowing_base(
                FACILITY_TRANCHE_ID,
                1.0,
            )])
            .coverage_rules(CoverageRules {
                borrowing_base: Some(self.borrowing_base_rules.clone()),
                ..CoverageRules::default()
            })
            .loss_allocation(LossAllocationPolicy::ParPreserving)
            .loss_recognition(LossRecognition::AtDefault)
            .principal_covers_senior_interest(true);
        if let Some(calendar) = &self.calendar_id {
            builder = builder.calendar_id(calendar.clone());
        }
        if let Some(rules) = waterfall_rules {
            builder = builder.waterfall_rules(rules);
        }
        if repayment_date < self.maturity || self.term_out.is_some() {
            let liquidation_price = self.liquidation_price_pct.ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "term-out liquidation requires explicit liquidation_price_pct".to_string(),
                )
            })?;
            // The scheduled term-out end, or the same window from an
            // early-amortization event when that comes first.
            let mut call = CallAssumption::new(repayment_date, liquidation_price);
            if let Some(term_out) = self.term_out {
                call = call.with_after_early_amortization(term_out.months);
            }
            builder = builder.call_assumption(call);
            builder = builder.liquidation_price_pct(liquidation_price);
        } else if let Some(price) = self.liquidation_price_pct {
            builder = builder.liquidation_price_pct(price);
        }
        if let Some(fees) = &self.fees {
            builder = builder.fees(fees.clone());
        }
        if !self.draws.is_empty() {
            builder = builder.tranche_draws(
                self.draws
                    .iter()
                    .map(|draw| TrancheDraw {
                        tranche_id: FACILITY_TRANCHE_ID.to_string(),
                        date: draw.date,
                        amount: draw.amount,
                    })
                    .collect(),
            );
        }
        if self.readvance_to_borrowing_base {
            builder = builder.tranche_readvance(TrancheReadvance {
                tranche_id: FACILITY_TRANCHE_ID.to_string(),
                commitment: self.commitment,
            });
        }
        builder.build()
    }

    /// Project the facility through the engine.
    ///
    /// # Arguments
    ///
    /// * `market` - Discount and index curves plus fixings for the note and
    ///   the collateral.
    /// * `as_of` - Valuation date the projection starts from.
    ///
    /// # Errors
    ///
    /// Returns the deal's validation or simulation errors, or
    /// `Error::Validation` when the engine does not report both synthetic
    /// classes.
    #[tracing::instrument(
        name = "asset_backed_facility.project",
        level = "debug",
        skip(self, market),
        fields(inst_id = %self.id.as_str(), as_of = %as_of),
        err,
    )]
    pub fn project(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<FacilityProjection> {
        let deal = self.synthesized_deal()?;
        let mut run = deal.run_simulation(market, as_of)?;
        let facility = run.tranches.remove(FACILITY_TRANCHE_ID).ok_or_else(|| {
            finstack_quant_core::Error::Validation("engine reported no facility class".to_string())
        })?;
        let residual = run.tranches.remove(RESIDUAL_TRANCHE_ID).ok_or_else(|| {
            finstack_quant_core::Error::Validation("engine reported no residual class".to_string())
        })?;
        // The commitment ends with the revolving period: its scheduled end,
        // an earlier scheduled amortization date, or the early-amortization
        // event the engine reports.
        let commitment_end = run
            .diagnostics
            .early_amortization_date
            .map_or(self.effective_revolving_end(), |event| {
                event.min(self.effective_revolving_end())
            });
        let commitment_fees = self.commitment_fees(&facility, commitment_end)?;
        let draws = run
            .diagnostics
            .tranche_draws
            .iter()
            .filter(|(id, _, _)| id == FACILITY_TRANCHE_ID)
            .map(|(_, date, amount)| (*date, *amount))
            .collect();
        Ok(FacilityProjection {
            facility,
            residual,
            commitment_fees,
            draws,
            diagnostics: run.diagnostics,
        })
    }

    /// Commitment fee per accrual period that starts before `commitment_end`,
    /// split at mid-period scheduled draws and balance changes so unused
    /// commitment is integrated across actual sub-intervals (including
    /// zero-drawn live commitments).
    fn commitment_fees(
        &self,
        facility: &TrancheCashflows,
        commitment_end: Date,
    ) -> finstack_quant_core::Result<Vec<(Date, Money)>> {
        let fee_bp = self.commitment_fee_bp.to_f64().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "ABF commitment_fee_bp cannot be represented as f64".into(),
            )
        })?;
        if fee_bp <= 0.0 {
            return Ok(Vec::new());
        }
        let currency = self.commitment.currency();
        let mut fees = Vec::with_capacity(facility.accrual_periods.len());
        let mut prev_payment_date: Option<Date> = None;
        for period in &facility.accrual_periods {
            let prev_pay = prev_payment_date;
            prev_payment_date = Some(period.payment_date);
            if period.start >= commitment_end {
                continue;
            }
            let effective_end = period.end.min(commitment_end);
            if effective_end <= period.start {
                continue;
            }
            // `apply_tranche_draws` runs before `record_accrual_periods` and
            // already adds all scheduled draws with `prev_pay < date <=
            // period.payment_date` into `period.opening_balance`. Subtract
            // draws occurring strictly after `period.start` to recover the
            // true pre-draw balance at `period.start`, then step up at each
            // mid-period draw strictly inside `(period.start, effective_end)`.
            let mut total_after_start = 0.0_f64;
            let mut mid_changes: std::collections::BTreeMap<Date, f64> =
                std::collections::BTreeMap::new();
            for draw in &self.draws {
                if draw.date > period.start
                    && draw.date <= period.payment_date
                    && prev_pay.is_none_or(|p| draw.date > p)
                {
                    let amt = draw.amount.amount();
                    total_after_start += amt;
                    if draw.date < effective_end {
                        *mid_changes.entry(draw.date).or_insert(0.0) += amt;
                    }
                }
            }
            let mut sub_start = period.start;
            let mut drawn_balance = (period.opening_balance.amount() - total_after_start).max(0.0);
            let mut total_fee = 0.0_f64;
            for (change_date, delta) in mid_changes {
                let undrawn = (self.commitment.amount() - drawn_balance).max(0.0);
                if undrawn > 0.0 {
                    let accrual = self.day_count.year_fraction(
                        sub_start,
                        change_date,
                        DayCountContext::default(),
                    )?;
                    total_fee += undrawn * fee_bp / BASIS_POINTS_PER_UNIT * accrual;
                }
                drawn_balance = (drawn_balance + delta).max(0.0);
                sub_start = change_date;
            }
            let undrawn = (self.commitment.amount() - drawn_balance).max(0.0);
            if undrawn > 0.0 && effective_end > sub_start {
                let accrual = self.day_count.year_fraction(
                    sub_start,
                    effective_end,
                    DayCountContext::default(),
                )?;
                total_fee += undrawn * fee_bp / BASIS_POINTS_PER_UNIT * accrual;
            }
            if total_fee > 0.0 {
                fees.push((
                    period.payment_date,
                    Money::from_model_value(total_fee, currency)?,
                ));
            }
        }
        Ok(fees)
    }

    /// Internal rate of return of the lender: XIRR of `−drawn` on `as_of`
    /// against [`FacilityProjection::lender_cashflows`], the projected
    /// interest, principal and fee receipts net of later draws (outflows),
    /// summed per date, including entitled same-day fees/cash on `as_of`.
    ///
    /// A draw that exceeds the same date's receipts turns that date
    /// negative, so a facility with scheduled draws or re-advances usually
    /// has several sign changes. Core XIRR then returns the stream's unique
    /// root, or the root closest to zero when there are several.
    ///
    /// # Arguments
    ///
    /// * `market` - Curves and fixings for the projection.
    /// * `as_of` - Valuation date the investment is dated on.
    ///
    /// # Errors
    ///
    /// Returns the projection errors, or the XIRR error when the stream has
    /// one sign only or no rate solves.
    #[tracing::instrument(
        name = "asset_backed_facility.facility_irr",
        level = "debug",
        skip(self, market),
        fields(inst_id = %self.id.as_str(), as_of = %as_of),
        err,
    )]
    pub fn facility_irr(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<f64> {
        if self.drawn.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "facility_irr requires positive drawn capital as the opening lender investment"
                    .to_string(),
            ));
        }
        let projection = self.project(market, as_of)?;
        let mut by_date: std::collections::BTreeMap<Date, f64> = std::collections::BTreeMap::new();
        by_date.insert(as_of, -self.drawn.amount());
        for (date, amount) in projection.lender_cashflows()? {
            if date >= as_of {
                *by_date.entry(date).or_insert(0.0) += amount.amount();
            }
        }
        let flows: Vec<(Date, f64)> = by_date.into_iter().collect();
        finstack_quant_core::cashflow::xirr(&flows)
    }
}

impl finstack_quant_cashflows::CashflowScheduleSource for AssetBackedFacility {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(self.drawn))
    }

    fn raw_cashflow_schedule(
        &self,
        context: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        let projection = self.project(context, as_of)?;
        let mut flows: Vec<CashFlow> = Vec::new();
        let interest_kind = match self.rate {
            RateSpec::Floating(_) => CFKind::Floating,
            RateSpec::Fixed { .. } => CFKind::Fixed,
        };
        for (date, amount) in &projection.facility.interest_flows {
            if amount.amount() > 0.0 {
                flows.push(
                    CashFlowParams::new(*date, None, *amount, interest_kind, 0.0, None).build()?,
                );
            }
        }
        for (date, amount) in &projection.facility.principal_flows {
            if amount.amount() > 0.0 {
                flows.push({
                    // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
                    let cash = *amount;
                    CashFlowParams::new(*date, None, cash, CFKind::Amortization, 0.0, None)
                        .with_principal(cash.checked_neg(), *date)
                        .build()?
                });
            }
        }
        for (date, amount) in &projection.facility.writedown_flows {
            if amount.amount() > 0.0 {
                flows.push(
                    CashFlowParams::new(
                        *date,
                        None,
                        Money::zero(amount.currency()),
                        CFKind::DefaultedNotional,
                        0.0,
                        None,
                    )
                    // A noncash write-down: zero cash and an explicit balance decrease on its event
                    // date (record CORE-CONVENTIONS-015 #4, #6).
                    .with_principal(amount.checked_neg(), *date)
                    .build()?,
                );
            }
        }
        for (date, amount) in &projection.commitment_fees {
            flows.push(
                CashFlowParams::new(*date, None, *amount, CFKind::CommitmentFee, 0.0, None)
                    .build()?,
            );
        }
        // Draws (scheduled and re-advances) are cash the lender pays out.
        for (date, amount) in &projection.draws {
            if amount.amount() > 0.0 {
                flows.push({
                    // The par change equals the cash (record CORE-CONVENTIONS-015 #4).
                    let cash = amount.checked_neg();
                    CashFlowParams::new(*date, None, cash, CFKind::Notional, 0.0, None)
                        .with_principal(cash.checked_neg(), *date)
                        .build()?
                });
            }
        }
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Opening,
        };
        // The facility projection starts from drawn stock. A scheduled
        // term-out may end the simulation before the final legal maturity.
        let opening_date = as_of.max(self.closing_date);
        let through_date = projection
            .facility
            .accrual_periods
            .iter()
            .fold(opening_date, |end, period| {
                end.max(period.end).max(period.payment_date)
            });
        CashFlowSchedule::from_flows(
            flows,
            Some(Opening {
                opening_date,
                through_date,
                balance: self.drawn,
            }),
            CashFlowMeta {
                issue_date: Some(self.closing_date),
                maturity: Some(self.maturity),
                commitment: Some(self.commitment),
                ..CashFlowMeta::new(CashflowRepresentation::Projected)
            },
        )
    }
}

impl Instrument for AssetBackedFacility {
    fn credit_spread_basis(&self, _id: &MetricId) -> ShockBasis {
        ShockBasis::ZSpread
    }

    fn applicable_metrics(&self, menu: &[MetricId], registry: &MetricRegistry) -> Vec<MetricId> {
        let mut metrics = registry.applicable_subset(menu, self.key());
        if self.collateral.credit_curve_ids().next().is_none() {
            metrics.retain(|metric| {
                metric.base_str() != MetricId::Hazard01.as_str()
                    && metric.base_str() != MetricId::BucketedHazard01.as_str()
            });
        }
        metrics
    }

    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::AssetBackedFacility,
        crate::STRUCTURED_CREDIT
    );

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.synthesized_deal()?.validate_for_pricing()
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::Discounting
    }

    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        if let RateSpec::Floating(spec) = &self.rate {
            if let Some(id) = &spec.forward_curve_id {
                deps.add_forward_curve(id.clone());
            }
            deps.add_series_id(fixing_series_id(spec.index_id.as_str()));
        }
        self.collateral
            .add_market_dependencies(self.closing_date, &mut deps)?;
        Ok(deps)
    }

    #[tracing::instrument(
        name = "asset_backed_facility.base_value",
        level = "debug",
        skip(self, market),
        fields(inst_id = %self.id(), as_of = %as_of),
        err,
    )]
    fn base_value(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        let flows = self.get_settlements(market, as_of, as_of, false)?;
        finstack_quant_core::cashflow::npv(disc.as_ref(), as_of, &flows, false)
    }

    fn base_value_raw_with_currency(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        let disc = market.get_discount(self.discount_curve_id.as_str())?;
        let flows = self.get_settlements(market, as_of, as_of, false)?;
        let Some(&(_, first)) = flows.first() else {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        };
        let ccy = first.currency();
        let mut raw_flows = Vec::with_capacity(flows.len());
        for &(date, amount) in &flows {
            if amount.currency() != ccy {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: ccy,
                    actual: amount.currency(),
                });
            }
            raw_flows.push((date, amount.amount()));
        }
        let pv =
            finstack_quant_core::cashflow::npv_amounts(disc.as_ref(), as_of, &raw_flows, false)?;
        Ok((pv, ccy))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl FacilityProjection {
    /// Project lender and residual flows in date order, summing duplicate dates and filling absent components with zero.
    ///
    /// Columns are date, interest, principal, commitment_fee, draw, lender_total
    /// and residual, in the facility currency. Empty projections retain all columns.
    /// Mixed component, residual or draw currencies return an error before scalar export.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let currency = self.facility.total_interest.currency();
        self.facility.validate_currency(currency)?;
        self.residual.validate_currency(currency)?;
        for (_, amount) in self.commitment_fees.iter().chain(&self.draws) {
            if amount.currency() != currency {
                return Err(finstack_quant_core::Error::CurrencyMismatch {
                    expected: currency,
                    actual: amount.currency(),
                });
            }
        }
        let lender_total: std::collections::BTreeMap<Date, f64> = self
            .lender_cashflows()?
            .into_iter()
            .map(|(date, amount)| (date, amount.amount()))
            .collect();
        let mut by_date: std::collections::BTreeMap<Date, [f64; 5]> =
            lender_total.keys().map(|date| (*date, [0.0; 5])).collect();
        for (index, flows) in [
            &self.facility.interest_flows,
            &self.facility.principal_flows,
            &self.commitment_fees,
            &self.residual.cashflows,
            &self.draws,
        ]
        .into_iter()
        .enumerate()
        {
            for (date, amount) in flows {
                by_date.entry(*date).or_default()[index] += amount.amount();
            }
        }
        let mut columns = vec![TableColumn::new(
            "date",
            TableColumnData::String(by_date.keys().map(ToString::to_string).collect()),
        )];
        for (name, index) in [
            ("interest", 0),
            ("principal", 1),
            ("commitment_fee", 2),
            ("draw", 4),
        ] {
            columns.push(TableColumn::new(
                name,
                TableColumnData::Float64(by_date.values().map(|row| row[index]).collect()),
            ));
        }
        columns.push(TableColumn::new(
            "lender_total",
            TableColumnData::Float64(
                by_date
                    .keys()
                    .map(|date| lender_total.get(date).copied().unwrap_or(0.0))
                    .collect(),
            ),
        ));
        columns.push(TableColumn::new(
            "residual",
            TableColumnData::Float64(by_date.values().map(|row| row[3]).collect()),
        ));
        TableEnvelope::new(columns, Default::default())
    }

    /// Total of every [`Self::to_table`] amount column over the projection.
    ///
    /// One row with columns interest, principal, commitment_fee, draw,
    /// lender_total and residual: undiscounted sums in the facility currency,
    /// with draws (lender advances) negative inside `lender_total` as in the
    /// dated table.
    ///
    /// # Errors
    ///
    /// Returns the [`Self::to_table`] currency errors, or an internal error
    /// when a total is not finite.
    pub fn totals(&self) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let dated = self.to_table()?;
        let mut columns = Vec::with_capacity(dated.get_columns().len());
        for column in dated.into_parts().0 {
            if let TableColumnData::Float64(values) = column.data {
                let total = finstack_quant_core::math::summation::neumaier_sum(values)?;
                columns.push(TableColumn::new(
                    column.name,
                    TableColumnData::Float64(vec![total]),
                ));
            }
        }
        TableEnvelope::new(columns, Default::default())
    }
}
