//! Domain accessors, `Instrument`, and `CashflowScheduleSource` implementations for [`RevolvingCredit`].

use super::{DrawRepayEvent, DrawRepaySpec, OveradvancePolicy, RevolvingCredit};
use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::impl_instrument_base;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

/// Explicit credit spread risk experiment elected on a revolving credit facility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RevolvingCreditCs01Experiment {
    /// Live par-CDS quote-rebootstrap CS01 on a replayable credit curve.
    ParSpread,
    /// Fixed-strip settlement Z-spread CS01 on a deterministic facility with no active credit.
    ZSpread,
}

impl RevolvingCredit {
    /// Settlement date of a quote on `as_of`: `settlement_days` business days
    /// forward on `calendar_id`, or weekdays when no calendar is set.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date the settlement lag is counted from.
    ///
    /// # Errors
    ///
    /// Returns an error when the settlement-day count exceeds the signed offset
    /// range, the shifted date exceeds the calendar, `calendar_id` names an
    /// unknown calendar, or the business-day roll fails.
    pub fn settlement_date(&self, as_of: Date) -> finstack_quant_core::Result<Date> {
        crate::loan_terms::settlement_date(as_of, self.settlement_days, self.calendar_id.as_deref())
    }

    /// Replay deterministic draw/repay events, commitment steps, borrowing-base
    /// changes, and LC events from `anchor` through `date` (inclusive).
    ///
    /// Returns `(closing_balance, mandatory_cures)` where `mandatory_cures`
    /// lists `(date, cure_amount)` mandatory prepayments emitted under
    /// [`OveradvancePolicy::AutoPaydown`].
    pub(crate) fn replay_deterministic_trajectory<'a>(
        &self,
        events: impl IntoIterator<Item = &'a DrawRepayEvent>,
        anchor: Date,
        up_to: Date,
    ) -> finstack_quant_core::Result<(Money, Vec<(Date, Money)>)> {
        let events: Vec<&DrawRepayEvent> = events
            .into_iter()
            .filter(|e| e.date > anchor && e.date <= up_to)
            .collect();

        let mut dates: Vec<Date> = events
            .iter()
            .map(|e| e.date)
            .chain(self.commitment_steps.iter().map(|step| step.date))
            .chain(
                self.borrowing_base
                    .iter()
                    .flat_map(|bb| bb.step_dates(self.issue_date)),
            )
            .chain(
                self.lc
                    .iter()
                    .flat_map(|lc| lc.events.iter().map(|event| event.date)),
            )
            .filter(|&d| d > anchor && d <= up_to)
            .collect();
        dates.sort_unstable();
        dates.dedup();

        let mut balance = self.drawn;
        let mut cures = Vec::new();
        for d in dates {
            let limit = self.effective_limit_at(d);
            let lc = self.lc_outstanding_at(d)?;
            for event in events.iter().copied().filter(|e| e.date == d) {
                balance = super::super::schedule_projection::apply_draw_repay_event(
                    balance, event, limit, lc,
                )?;
            }
            let usage = balance.checked_sum_exact([lc])?;
            if usage.amount_decimal() > limit.amount_decimal() {
                if lc.amount_decimal() > limit.amount_decimal() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "RevolvingCredit '{}': letters of credit {} exceed effective limit {} \
                         on {d}; LC overadvance cannot be cured by cash paydown",
                        self.id, lc, limit
                    )));
                }
                match self.overadvance_policy {
                    OveradvancePolicy::Error => {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "RevolvingCredit '{}': effective limit {} in force on {d} is below \
                             the drawn balance {} plus letters of credit {}; schedule a repayment \
                             on or before {d} or set overadvance_policy to auto_paydown",
                            self.id, limit, balance, lc
                        )));
                    }
                    OveradvancePolicy::AutoPaydown => {
                        let cure = usage.checked_sum_exact([limit.checked_neg()])?;
                        balance = balance.checked_sum_exact([cure.checked_neg()])?;
                        cures.push((d, cure));
                    }
                }
            }
        }
        Ok((balance, cures))
    }

    /// Drawn balance on `date` of a deterministic draw/repay schedule.
    ///
    /// Starts from `drawn`, the balance at `anchor`, and replays in
    /// order the `events` dated strictly after `anchor` and on or before
    /// `date`, including any mandatory overadvance paydowns under
    /// [`OveradvancePolicy::AutoPaydown`].
    ///
    /// # Arguments
    ///
    /// * `events` - Draw/repay events sorted by date ascending.
    /// * `anchor` - Date `drawn` refers to; events on or before it are
    ///   not replayed.
    /// * `date` - Date the balance is wanted for; events dated on it apply.
    ///
    /// # Errors
    ///
    /// Returns a validation error when a draw would exceed the effective limit
    /// in force, a repayment exceeds the running balance, or an uncureable
    /// overadvance occurs.
    pub(crate) fn drawn_balance_at<'a>(
        &self,
        events: impl IntoIterator<Item = &'a DrawRepayEvent>,
        anchor: Date,
        date: Date,
    ) -> finstack_quant_core::Result<Money> {
        let (balance, _) = self.replay_deterministic_trajectory(events, anchor, date)?;
        Ok(balance)
    }

    /// Commitment in force on `date`: the last `commitment_steps` entry
    /// dated on or before it, else the opening `commitment`.
    ///
    /// # Arguments
    ///
    /// * `date` - Date the commitment is wanted for.
    pub fn commitment_at(&self, date: Date) -> Money {
        crate::loan_terms::commitment_in_force(&self.commitment_steps, self.commitment, date)
    }

    /// Corporate ABL borrowing-base cap in force on `date`, when a
    /// [`borrowing_base`](Self::borrowing_base) is configured.
    ///
    /// # Arguments
    ///
    /// * `date` - Date on which to evaluate the borrowing base.
    pub fn borrowing_base_at(&self, date: Date) -> Option<Money> {
        self.borrowing_base
            .as_ref()
            .and_then(|bb| bb.borrowing_base_at(date, self.commitment.currency()))
    }

    /// Effective drawable ceiling in force on `date`:
    /// `min(commitment_at(date), borrowing_base_at(date))`.
    ///
    /// Equals [`commitment_at`](Self::commitment_at) when no borrowing base
    /// applies on `date`. Commitment and facility fees continue accruing on
    /// contractual commitment per market ABL convention.
    ///
    /// # Arguments
    ///
    /// * `date` - Date on which to evaluate the effective borrowing limit.
    pub fn effective_limit_at(&self, date: Date) -> Money {
        let commit = self.commitment_at(date);
        match self.borrowing_base_at(date) {
            Some(bb) if bb.amount_decimal() < commit.amount_decimal() => bb,
            _ => commit,
        }
    }

    /// Drawn balance at the simulation anchor over the commitment in force on
    /// `date`, as a decimal in `[0, 1]`.
    ///
    /// # Arguments
    ///
    /// * `date` - Date the commitment is read on, normally the simulation
    ///   anchor.
    pub fn utilization_at(&self, date: Date) -> f64 {
        let commitment = self.commitment_at(date).amount();
        if commitment <= 0.0 {
            0.0
        } else {
            (self.drawn.amount() / commitment).clamp(0.0, 1.0)
        }
    }

    /// Cumulative margin change in force on `date`, in basis points: the sum
    /// of every `margin_steps` entry dated on or before it.
    ///
    /// # Arguments
    ///
    /// * `date` - Accrual date the margin is wanted for.
    pub fn margin_delta_bp_at(&self, date: Date) -> f64 {
        self.margin_steps
            .iter()
            .filter(|step| step.date <= date)
            .map(|step| step.delta_bp.to_f64().unwrap_or_default())
            .sum()
    }

    /// Every date on which a commitment, borrowing-base, margin, fee, LC, or
    /// term-out step takes effect, sorted and deduplicated. Both cashflow
    /// engines slice accrual on them.
    pub fn step_dates(&self) -> Vec<Date> {
        let mut dates: Vec<Date> = self
            .commitment_steps
            .iter()
            .map(|step| step.date)
            .chain(
                self.borrowing_base
                    .iter()
                    .flat_map(|bb| bb.step_dates(self.issue_date)),
            )
            .chain(self.term_out.iter().map(|t| t.conversion_date))
            .chain(self.margin_steps.iter().map(|step| step.date))
            .chain(self.fees.steps.iter().map(|step| step.date))
            .chain(
                self.lc
                    .iter()
                    .flat_map(|lc| lc.events.iter().map(|event| event.date)),
            )
            .collect();
        dates.sort_unstable();
        dates.dedup();
        dates
    }

    /// Letter-of-credit face outstanding on `date`: the opening `outstanding`
    /// plus every issuance, less every expiry, dated on or before it. Zero
    /// without an LC sub-facility.
    ///
    /// # Arguments
    ///
    /// * `date` - Date the LC outstanding is wanted for.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when LC events drive
    /// the balance below zero or above the LC sublimit, or on currency mismatch.
    pub fn lc_outstanding_at(&self, date: Date) -> finstack_quant_core::Result<Money> {
        let ccy = self.commitment.currency();
        let Some(lc) = &self.lc else {
            return Ok(Money::from((0_i64, ccy)));
        };
        let mut balance = lc.outstanding;
        for event in lc.events.iter().filter(|event| event.date <= date) {
            balance = if event.is_issue {
                balance.checked_sum_exact([event.amount])?
            } else {
                balance.checked_sum_exact([event.amount.checked_neg()])?
            };
        }
        if balance.amount_decimal() < Decimal::ZERO
            || balance.amount_decimal() > lc.sublimit.amount_decimal()
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit '{}': LC outstanding on {date} ({balance}) lies outside \
                 [0, sublimit {}]",
                self.id, lc.sublimit
            )));
        }
        Ok(balance)
    }

    /// Letter-of-credit fee in force on `date`, in basis points per annum:
    /// `lc.fee_bp` when set, else the floating spread plus the cumulative
    /// margin step delta. Zero without an LC sub-facility.
    ///
    /// # Arguments
    ///
    /// * `date` - Accrual date the fee is evaluated on.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when the effective
    /// LC fee rate is non-finite or negative.
    pub fn lc_fee_bp_at(&self, date: Date) -> finstack_quant_core::Result<f64> {
        let Some(lc) = &self.lc else {
            return Ok(0.0);
        };
        let rate = match (lc.fee_bp, &self.rate) {
            (Some(fee_bp), _) => fee_bp,
            (None, RateSpec::Floating(spec)) => {
                let spread = spec.spread_bp.to_f64().ok_or_else(|| {
                    finstack_quant_core::Error::Validation(format!(
                        "RevolvingCredit '{}': floating spread_bp is not representable as f64",
                        self.id
                    ))
                })?;
                spread + self.margin_delta_bp_at(date)
            }
            (None, RateSpec::Fixed { .. }) => 0.0,
        };
        if !rate.is_finite() || rate < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit '{}': effective LC fee on {date} must be finite and \
                 non-negative, got {rate} bp",
                self.id
            )));
        }
        Ok(rate)
    }

    /// Explicit credit-spread risk experiment selected by
    /// `attributes.meta["cs01_experiment"]`, when set.
    ///
    /// Supported values are `"par_spread"` and `"z_spread"`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] for an unknown
    /// experiment name.
    pub(crate) fn cs01_experiment(
        &self,
    ) -> finstack_quant_core::Result<Option<RevolvingCreditCs01Experiment>> {
        self.attributes
            .get_meta("cs01_experiment")
            .map(|value| match value.trim() {
                "par_spread" => Ok(RevolvingCreditCs01Experiment::ParSpread),
                "z_spread" => Ok(RevolvingCreditCs01Experiment::ZSpread),
                other => Err(finstack_quant_core::Error::Validation(format!(
                    "RevolvingCredit '{}': unknown cs01_experiment '{other}' \
                     (expected \"par_spread\" or \"z_spread\")",
                    self.id
                ))),
            })
            .transpose()
    }

    /// Model named by `attributes.meta["pricing_model"]`, when set.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when the value is not a `ModelKey` string,
    /// instead of silently pricing with the default model.
    pub(crate) fn pricing_model_override(
        &self,
    ) -> finstack_quant_core::Result<Option<finstack_quant_valuations_core::pricer::ModelKey>> {
        self.attributes
            .get_meta("pricing_model")
            .map(|model| {
                <finstack_quant_valuations_core::pricer::ModelKey as ::std::str::FromStr>::from_str(
                    model,
                )
                .map_err(|_| {
                    finstack_quant_core::Error::Validation(format!(
                        "RevolvingCredit '{}': unknown pricing_model '{model}'",
                        self.id
                    ))
                })
            })
            .transpose()
    }

    /// Fronting fee in force, in basis points per annum (zero without an LC
    /// sub-facility).
    pub fn fronting_fee_bp(&self) -> f64 {
        self.lc.as_ref().map_or(0.0, |lc| lc.fronting_fee_bp)
    }

    /// Letter-of-credit face assumed drawn at default on `date`:
    /// `lc.leq × LC outstanding`, in the facility currency.
    ///
    /// # Arguments
    ///
    /// * `date` - Date the contingent exposure is wanted for.
    ///
    /// # Errors
    ///
    /// Propagates [`Self::lc_outstanding_at`] validation errors.
    pub fn lc_exposure_at_default(&self, date: Date) -> finstack_quant_core::Result<f64> {
        let Some(lc) = &self.lc else {
            return Ok(0.0);
        };
        Ok(lc.leq * self.lc_outstanding_at(date)?.amount())
    }

    /// Upfront fee amount in the facility currency (zero when none), resolved
    /// against the opening commitment.
    ///
    /// # Errors
    ///
    /// Returns an error when a fractional fee is non-finite or the fee is
    /// outside the Decimal range.
    pub fn upfront_fee_amount(&self) -> finstack_quant_core::Result<Money> {
        self.fees.upfront_fee.as_ref().map_or_else(
            || Ok(Money::from((0_i64, self.commitment.currency()))),
            |fee| fee.amount(self.commitment),
        )
    }

    /// Amortization of the upfront fee: evenly by days over the commitment, from
    /// `issue_date` to `maturity`, whatever is drawn.
    ///
    /// The fee buys the commitment, so repaying a drawing does not retire it.
    /// `oid_eir.include_fees = false` leaves it out and nothing amortizes.
    ///
    /// # Errors
    ///
    /// Returns an error when the upfront fee amount is not representable.
    pub fn oid_schedule(&self) -> finstack_quant_core::Result<crate::loan_quotes::OidSchedule> {
        let include_upfront = self.oid_eir.clone().unwrap_or_default().includes_upfront();
        let fee = self.upfront_fee_amount()?;
        let mut paid = std::collections::BTreeMap::new();
        if include_upfront && fee.amount() > 0.0 {
            paid.insert(self.issue_date, fee.amount());
        }
        Ok(crate::loan_quotes::OidSchedule::ratable(
            &paid,
            self.issue_date,
            self.maturity,
            fee.currency(),
        ))
    }

    /// Scheduled fixed fees dated after `as_of`, as `(date, amount)`.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date; fees dated on or before it are history.
    pub fn scheduled_fees_after(&self, as_of: Date) -> Vec<(Date, Money)> {
        self.scheduled_fees
            .iter()
            .filter(|fee| fee.date > as_of && fee.amount.amount() > 0.0)
            .map(|fee| (fee.date, fee.amount))
            .collect()
    }

    /// Reduction fees payable on commitment step-downs dated after `as_of`:
    /// `(previous commitment − new commitment) × reduction_fee_bp`, one entry per step
    /// that lowers the commitment and carries a positive fee.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation date; steps dated on or before it are history.
    ///
    /// # Errors
    ///
    /// Returns an error when a fee amount is not representable as `Money`.
    pub fn commitment_step_fees(
        &self,
        as_of: Date,
    ) -> finstack_quant_core::Result<Vec<(Date, Money)>> {
        let mut previous = self.commitment;
        let mut fees = Vec::new();
        for step in &self.commitment_steps {
            let reduction = previous.amount() - step.amount.amount();
            let fee_bp = step.reduction_fee_bp.to_f64().unwrap_or_default();
            if step.date > as_of && reduction > 0.0 && fee_bp > 0.0 {
                fees.push((
                    step.date,
                    Money::new(reduction * fee_bp * 1e-4, previous.currency())?,
                ));
            }
            previous = step.amount;
        }
        Ok(fees)
    }

    /// Check if the facility uses deterministic cashflows.
    pub fn is_deterministic(&self) -> bool {
        matches!(self.draw_repay_spec, DrawRepaySpec::Deterministic(_))
    }

    /// Check if the facility uses stochastic utilization.
    pub fn is_stochastic(&self) -> bool {
        matches!(self.draw_repay_spec, DrawRepaySpec::Stochastic(_))
    }
}

// Implement the Instrument trait
impl finstack_quant_valuations_core::instruments::Instrument for RevolvingCredit {
    fn credit_spread_basis(
        &self,
        _id: &finstack_quant_valuations_core::metrics::MetricId,
    ) -> finstack_quant_valuations_core::metrics::ShockBasis {
        use finstack_quant_valuations_core::metrics::ShockBasis;
        match self.cs01_experiment() {
            Ok(Some(RevolvingCreditCs01Experiment::ZSpread)) => ShockBasis::ZSpread,
            _ => ShockBasis::ParSpread,
        }
    }

    fn cashflow_discount_curve(&self) -> Option<&finstack_quant_core::types::CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        false
    }
    fn validate_cashflow_export(
        &self,
        model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<()> {
        if self.is_stochastic()
            || self.credit_curve_id.is_some()
            || model != finstack_quant_valuations_core::pricer::ModelKey::Discounting
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "revolving credit '{}' requires a model-specific cashflow decomposition for stochastic utilization or credit-dependent claims",
                self.id
            )));
        }
        Ok(())
    }

    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::RevolvingCredit,
        crate::FIXED_INCOME
    );

    fn earned_cash_interest(
        &self,
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        date: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        crate::revolving_credit::earned::cash(self, schedule, date)
    }

    fn validate_invariants(&self) -> finstack_quant_core::Result<()> {
        self.validate()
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
        if let RateSpec::Floating(spec) = &self.rate {
            if let Some(id) = &spec.forward_curve_id {
                deps.add_forward_curve(id.clone());
            }
            deps.add_series_id(finstack_quant_core::market_data::fixings::fixing_series_id(
                spec.index_id.as_str(),
            ));
        }
        Ok(deps)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        // `validate` rejects an unknown `pricing_model`, so only a valid
        // override or none reaches here. Stochastic facilities default to
        // MonteCarloThreeFactor rather than auto-running MC under Discounting.
        self.pricing_model_override()
            .ok()
            .flatten()
            .unwrap_or_else(|| {
                if self.is_deterministic() {
                    finstack_quant_valuations_core::pricer::ModelKey::Discounting
                } else {
                    finstack_quant_valuations_core::pricer::ModelKey::MonteCarloThreeFactor
                }
            })
    }

    fn base_value(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_core::money::Money> {
        // Optional model override via attributes metadata (e.g., meta["pricing_model"] = "monte_carlo_three_factor")
        if let Some(model) = self.pricing_model_override()? {
            let registry =
                finstack_quant_valuations_core::instruments::Instrument::family(self).pricers();
            let result = registry
                .price_with_metrics(self, model, curves, as_of, &[], Default::default())
                .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()))?;
            return Ok(result.value);
        }

        // Use the same automatic deterministic/Monte Carlo dispatch as the
        // registry and host-language JSON entry points. A stochastic facility
        // must have one canonical value regardless of which public lifecycle
        // invokes it.
        crate::revolving_credit::RevolvingCreditPricer::price(self, curves, as_of)
    }

    fn base_value_raw_with_currency(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::currency::Currency)> {
        if let Some(model) = self.pricing_model_override()? {
            let registry =
                finstack_quant_valuations_core::instruments::Instrument::family(self).pricers();
            return registry
                .price_raw_with_currency(self, model, curves, as_of)
                .map_err(|e| finstack_quant_core::Error::Validation(e.to_string()));
        }
        let pv = crate::revolving_credit::RevolvingCreditPricer::price(self, curves, as_of)?;
        Ok((pv.amount(), pv.currency()))
    }

    fn theta_observed_state(
        &self,
        _market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: Date,
        rolled_date: Date,
        _model: finstack_quant_valuations_core::pricer::ModelKey,
    ) -> finstack_quant_core::Result<
        Option<Box<dyn finstack_quant_valuations_core::instruments::Instrument>>,
    > {
        let old_anchor = self.issue_date.max(as_of);
        let new_anchor = self.issue_date.max(rolled_date);
        if new_anchor <= old_anchor {
            return Ok(None);
        }
        // Leave invalid opening facilities alone so normal validation reports them.
        let det_events = match &self.draw_repay_spec {
            DrawRepaySpec::Deterministic(events) => {
                if events.iter().any(|e| e.date <= old_anchor) {
                    return Ok(None);
                }
                events.as_slice()
            }
            DrawRepaySpec::Stochastic(_) => &[],
        };
        if self
            .lc
            .as_ref()
            .is_some_and(|lc| lc.events.iter().any(|e| e.date <= old_anchor))
        {
            return Ok(None);
        }
        // Wait if term-out already happened inside the roll; don't corrupt state.
        let has_crossed_event = det_events
            .iter()
            .any(|e| e.date > old_anchor && e.date <= new_anchor)
            || self.lc.as_ref().is_some_and(|lc| {
                lc.events
                    .iter()
                    .any(|e| e.date > old_anchor && e.date <= new_anchor)
            })
            || self
                .commitment_steps
                .iter()
                .any(|s| s.date > old_anchor && s.date <= new_anchor)
            || self.borrowing_base.as_ref().is_some_and(|bb| {
                bb.step_dates(self.issue_date)
                    .into_iter()
                    .any(|d| d > old_anchor && d <= new_anchor)
            });
        if !has_crossed_event {
            return Ok(None);
        }
        if self
            .term_out
            .as_ref()
            .is_some_and(|spec| spec.conversion_date <= new_anchor)
        {
            return Ok(None);
        }
        let (new_drawn, _) =
            self.replay_deterministic_trajectory(det_events, old_anchor, new_anchor)?;
        let mut observed = self.clone();
        observed.drawn = new_drawn;
        if let DrawRepaySpec::Deterministic(ref mut events) = observed.draw_repay_spec {
            events.retain(|e| e.date > new_anchor);
        }
        if let Some(ref mut lc) = observed.lc {
            lc.outstanding = self.lc_outstanding_at(new_anchor)?;
            lc.events.retain(|e| e.date > new_anchor);
        }
        Ok(Some(Box::new(observed)))
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

// Implement CashflowProvider for standard cashflow interface
impl finstack_quant_cashflows::CashflowScheduleSource for RevolvingCredit {
    fn notional(&self) -> finstack_quant_core::Result<Option<finstack_quant_core::money::Money>> {
        Ok(Some(self.commitment))
    }

    fn raw_cashflow_schedule(
        &self,
        curves: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        // Stochastic facilities expose their Monte Carlo expected schedule
        // (path-averaged flow by flow) so theta carry and the exporters work.
        if self.is_stochastic() {
            return crate::revolving_credit::RevolvingCreditPricer::expected_cashflows(
                self, curves, as_of,
            );
        }

        self.cashflow_schedule_with_adjustments(
            curves,
            as_of,
            &crate::loan_terms::LoanScheduleAdjustments::default(),
        )
    }
}

impl RevolvingCredit {
    /// Recompile the deterministic contractual schedule with dynamic schedule
    /// adjustments applied.
    ///
    /// The schedule is rebuilt from the facility's own terms: interest
    /// accrues on the dated drawn balance with any dynamic margin steps
    /// applied, draw stops halt future contractual draws, commitment and usage
    /// fees follow the changed drawn and undrawn amounts, and an accelerated
    /// maturity truncates the schedule and redeems the drawn balance early.
    /// With default adjustments this is the facility's ordinary deterministic
    /// schedule.
    ///
    /// # Arguments
    ///
    /// * `market` - Market the facility's floating coupons and fixings are
    ///   read from; a fixed-rate facility needs none of it.
    /// * `as_of` - Valuation date. `drawn` is the balance at the later of
    ///   this date and the commitment date, and cashflows paid on or before
    ///   it are excluded.
    /// * `adjustments` - Off-schedule principal postings, dynamic margin
    ///   steps, fee steps, draw-stop date, and accelerated maturity date. `elections`
    ///   must be empty because revolvers do not carry PIK toggle terms.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a stochastic facility, non-empty coupon
    /// elections, a posting in another currency or on/before the balance
    /// anchor, a repayment above the drawn balance, a draw/posting exceeding
    /// available capacity (net of letters of credit), or an invalid
    /// accelerated maturity, and propagates schedule errors.
    pub fn cashflow_schedule_with_adjustments(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        as_of: finstack_quant_core::dates::Date,
        adjustments: &crate::loan_terms::LoanScheduleAdjustments<'_>,
    ) -> finstack_quant_core::Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use crate::revolving_credit::cashflow_engine::CashflowEngine;
        if !adjustments.elections.is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit '{}': coupon elections are unsupported on revolving credit facilities",
                self.id
            )));
        }
        let mut stepped = std::borrow::Cow::Borrowed(self);
        if !adjustments.fee_steps.is_empty() {
            stepped
                .to_mut()
                .fees
                .steps
                .extend_from_slice(adjustments.fee_steps);
        }
        let path_schedule = CashflowEngine::deterministic(&stepped, market, as_of, adjustments)?;
        Ok(path_schedule.schedule)
    }

    /// Unadjusted start date of each interest period, in order.
    ///
    /// # Errors
    ///
    /// Propagates the payment schedule's construction error.
    pub fn coupon_period_starts(
        &self,
    ) -> finstack_quant_core::Result<Vec<finstack_quant_core::dates::Date>> {
        let periods = crate::revolving_credit::schedule_projection::build_payment_periods(self)?;
        Ok(periods
            .iter()
            .map(|period| period.get_accrual_start())
            .collect())
    }
}
