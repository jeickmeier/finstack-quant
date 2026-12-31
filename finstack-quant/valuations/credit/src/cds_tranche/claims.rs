//! Confirmed tranche obligations, distinct from prospective modeled loss.
//! Cash terms use buyer signs until the eligible projection is emitted.
use super::CdsTranche;
use finstack_quant_core::{Error, Result, cashflow::CFKind, dates::Date, money::Money};
use finstack_quant_valuations_core::instruments::PayReceive;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Payment state of one contractual component or a net settlement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum TranchePayment {
    /// The whole amount remains payable.
    Unpaid {},
    /// No remaining entitlement.
    Settled {},
    /// The signed booked portion and authoritative remainder must sum exactly to the obligation.
    Partial {
        /// Aggregate amount already exchanged, in signed buyer cash.
        paid: Money,
        /// Remaining obligation due on the supplied date, in signed buyer cash.
        unpaid: Money,
    },
}

/// Origin of a confirmed cash obligation. Effective event dates identify
/// the corresponding recognized close in the trade's credit history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrancheClaimKind {
    /// Replaces the earned coupon of one completed or exhausted period.
    Earned {
        /// Inclusive first accrual date of the original coupon slice.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        period_start: Date,
    },
    /// Replaces the separately booked upfront. Its buyer cash sign is reversed
    /// relative to a positive buyer-paid contractual upfront.
    Upfront {},
    /// Actual protection receipt after a recognized credit event.
    Protection {
        /// Covered date on which the event occurred.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        occurrence: Date,
        /// Date the principal loss became effective at close.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        effective: Date,
    },
    /// Signed event adjustment separate from the original earned coupon.
    Rebate {
        /// Inclusive start of the coupon being adjusted, including an earlier period.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        period_start: Date,
        /// Covered event date.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        occurrence: Date,
        /// Recognition close of the underlying event.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        effective: Date,
    },
    /// One legal net settlement replaces the listed unpaid component balances.
    Net {
        /// At least two distinct IDs of non-net components on this trade.
        components: Vec<String>,
    },
}

/// Confirmed entitlement with an authenticated payment state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TrancheClaim {
    /// Nonempty identifier unique among components and net settlements.
    pub id: String,
    /// Reference to the coupon, event, upfront or replaced components.
    pub kind: TrancheClaimKind,
    /// Actual due date, including any confirmed resolution of overdue cash.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub due: Date,
    /// Exact full obligation, positive when received by the protection buyer.
    pub amount: Money,
    /// Payment state at the confirmed close.
    pub payment: TranchePayment,
}

/// Explicit entitlement election for completed coupon periods, premium earned
/// through exhaustion, and actual event or upfront cash. Live premium remains
/// on the prospective projection until the period ends or exposure is exhausted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrancheClaims {
    /// All earned cash and upfront settled. No other confirmed claims remain.
    Settled {},
    /// Earned coupons and upfront settle as scheduled. Earlier dates have
    /// been paid in full and there is no separate event cash.
    Scheduled {},
    /// Scheduled state with specific replacements and additional event cash.
    Confirmed {
        /// Close at which all supplied balances and event history are authoritative.
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        as_of: Date,
        /// Full list of adjustments. Other coupons and upfront settle as scheduled.
        rows: Vec<TrancheClaim>,
    },
}

impl TrancheClaim {
    fn remaining(&self, tranche: &CdsTranche) -> Result<Money> {
        let zero = Money::zero(tranche.notional.currency());
        if self.amount.currency() != zero.currency() {
            return Err(Error::Validation(
                "tranche claim currency differs from notional".into(),
            ));
        }
        match self.payment {
            TranchePayment::Unpaid {} => Ok(self.amount),
            TranchePayment::Settled {} => Ok(zero),
            TranchePayment::Partial { paid, unpaid } => {
                if paid == zero
                    || unpaid == zero
                    || paid.amount_decimal().is_sign_negative()
                        != unpaid.amount_decimal().is_sign_negative()
                    || zero.checked_sum_exact([paid, unpaid])? != self.amount
                {
                    return Err(Error::Validation(format!(
                        "unreconciled partial tranche claim {}",
                        self.id
                    )));
                }
                Ok(unpaid)
            }
        }
    }

    fn cash_kind(&self) -> CFKind {
        match self.kind {
            TrancheClaimKind::Earned { .. } => CFKind::Fixed,
            TrancheClaimKind::Upfront {} => CFKind::Fee,
            TrancheClaimKind::Protection { .. } => CFKind::ProtectionPayment,
            TrancheClaimKind::Rebate { .. } => CFKind::AccruedOnDefault,
            TrancheClaimKind::Net { .. } => CFKind::DerivativeSettlement,
        }
    }
}

type ConfirmedRow = (String, Date, Money, CFKind);

impl TrancheClaims {
    /// Declare all historical, earned and upfront amounts settled.
    pub fn none() -> Self {
        Self::Settled {}
    }

    /// Confirm settlement on contractual dates without additional event cash.
    pub fn scheduled() -> Self {
        Self::Scheduled {}
    }

    pub(super) fn scheduled_coupon(&self, start: Date) -> bool {
        match self {
            Self::Settled {} => false,
            Self::Scheduled {} => true,
            Self::Confirmed { rows, .. } => !rows.iter().any(|row| matches!(row.kind, TrancheClaimKind::Earned { period_start } if period_start == start)),
        }
    }

    pub(super) fn period_start(&self, id: &str) -> Option<Date> {
        let Self::Confirmed { rows, .. } = self else {
            return None;
        };
        match rows.iter().find(|r| r.id == id)?.kind {
            TrancheClaimKind::Earned { period_start }
            | TrancheClaimKind::Rebate { period_start, .. } => Some(period_start),
            _ => None,
        }
    }

    pub(super) fn scheduled_upfront(&self) -> bool {
        match self {
            Self::Settled {} => false,
            Self::Scheduled {} => true,
            Self::Confirmed { rows, .. } => !rows
                .iter()
                .any(|row| matches!(row.kind, TrancheClaimKind::Upfront {})),
        }
    }

    pub(super) fn validate(&self, tranche: &CdsTranche) -> Result<()> {
        if let Self::Confirmed { as_of, .. } = self {
            self.eligible(tranche, *as_of)?;
        }
        Ok(())
    }

    pub(super) fn eligible(&self, tranche: &CdsTranche, close: Date) -> Result<Vec<ConfirmedRow>> {
        let Self::Confirmed { as_of, rows } = self else {
            return Ok(Vec::new());
        };
        if *as_of != close
            || rows.is_empty()
            || tranche.credit_events.iter().any(|e| e.date > close)
        {
            return Err(Error::Validation(
                "confirmed tranche balances and events must match valuation close".into(),
            ));
        }
        let periods = tranche.coupon_periods()?;
        // The underlying pool can realize a loss before it reaches this
        // tranche. A protection confirmation must identify a loss in the band.
        let interval = tranche.erosion()?.interval;
        let mut recognized = BTreeMap::new();
        let (mut loss, mut recovered, mut prior) = (0., 0., 0.);
        let mut exhaustion = None;
        for event in &tranche.credit_events {
            loss += event.loss;
            recovered += event.recovered;
            let state = super::basis::Erosion::new(interval, loss, recovered)?;
            recognized.insert(event.date, state.prior_loss > prior);
            prior = state.prior_loss;
            if state.exhausted() && exhaustion.is_none() {
                exhaustion = Some(event.date);
            }
        }
        let mut balances = BTreeMap::new();
        let mut earned = BTreeSet::new();
        let mut upfront = false;
        for row in rows {
            if row.id.trim().is_empty()
                || row.id.trim() != row.id
                || row.id.starts_with("coupon/")
                || row.id.starts_with("loss/")
                || (row.id == "upfront" && self.scheduled_upfront())
                || balances
                    .insert(row.id.as_str(), (row, row.remaining(tranche)?))
                    .is_some()
            {
                return Err(Error::Validation(
                    "empty, reserved or duplicate tranche claim ID".into(),
                ));
            }
            match row.kind {
                TrancheClaimKind::Earned { period_start } => {
                    let Some(period) = periods
                        .iter()
                        .find(|p| p.get_accrual_start() == period_start)
                    else {
                        return Err(Error::Validation("unknown earned tranche period".into()));
                    };
                    let last = period
                        .get_accrual_end()
                        .previous_day()
                        .ok_or_else(|| Error::Validation("invalid coupon end".into()))?;
                    let earned_through = exhaustion.map_or(last, |day| last.min(day));
                    if !earned.insert(period_start)
                        || period_start > earned_through
                        || earned_through > close
                        || row.due < earned_through
                    {
                        return Err(Error::Validation(
                            "duplicate or overlapping earned tranche coupon".into(),
                        ));
                    }
                }
                TrancheClaimKind::Upfront {} => {
                    if upfront
                        || tranche.upfront.is_none_or(|(due, amount)| {
                            amount.checked_neg() != row.amount
                                || (due != row.due && (due >= close || row.due < close))
                        })
                    {
                        return Err(Error::Validation(
                            "duplicate or incompatible confirmed tranche upfront".into(),
                        ));
                    }
                    upfront = true;
                }
                TrancheClaimKind::Protection {
                    occurrence,
                    effective,
                }
                | TrancheClaimKind::Rebate {
                    occurrence,
                    effective,
                    ..
                } => {
                    let event = recognized.get(&effective);
                    let valid_source = match row.kind {
                        TrancheClaimKind::Rebate { period_start, .. } => {
                            period_start <= effective
                                && periods
                                    .iter()
                                    .any(|p| p.get_accrual_start() == period_start)
                        }
                        _ => {
                            event == Some(&true) && !row.amount.amount_decimal().is_sign_negative()
                        }
                    };
                    if occurrence < tranche.first_covered_day
                        || occurrence > tranche.maturity
                        || occurrence > effective
                        || event.is_none()
                        || effective > row.due
                        || !valid_source
                    {
                        return Err(Error::Validation(
                            "unresolved tranche claim event or coupon".into(),
                        ));
                    }
                }
                TrancheClaimKind::Net { .. } => {}
            }
        }

        // Resolve replacements before applying the due-date cutoff. A net
        // confirmation can replace overdue components with one current balance.
        let mut replaced = BTreeSet::new();
        for row in rows {
            let TrancheClaimKind::Net { components } = &row.kind else {
                continue;
            };
            if components.len() < 2 || components.len() >= rows.len() {
                return Err(Error::Validation(
                    "invalid tranche net component count".into(),
                ));
            }
            let mut amounts = Vec::with_capacity(components.len());
            for id in components {
                let Some(&(component, amount)) = balances.get(id.as_str()) else {
                    return Err(Error::Validation("unknown tranche net component".into()));
                };
                if matches!(component.kind, TrancheClaimKind::Net { .. })
                    || !replaced.insert(id.as_str())
                    || amount.amount_decimal().is_zero()
                {
                    return Err(Error::Validation(
                        "invalid or repeated tranche net component".into(),
                    ));
                }
                amounts.push(amount);
            }
            if Money::zero(tranche.notional.currency()).checked_sum_exact(amounts)? != row.amount {
                return Err(Error::Validation("unreconciled net tranche claim".into()));
            }
        }
        let mut projected = Vec::new();
        for row in rows {
            let (_, amount) = balances[row.id.as_str()];
            if replaced.contains(row.id.as_str()) || amount.amount_decimal().is_zero() {
                continue;
            }
            if row.due < close {
                return Err(Error::Validation(format!(
                    "unresolved overdue tranche claim {}",
                    row.id
                )));
            }
            if tranche.settlement.includes(row.due, close) {
                let signed = match tranche.side {
                    PayReceive::Pay => amount,
                    PayReceive::Receive => amount.checked_neg(),
                };
                projected.push((row.id.clone(), row.due, signed, row.cash_kind()));
            }
        }
        Ok(projected)
    }
}

impl CdsTranche {
    /// Period receipts use the authenticated payment election and dated
    /// balance history. Prospective loss probabilities are never transfers.
    pub(super) fn settled_cash(
        &self,
        market: &finstack_quant_core::market_data::context::MarketContext,
        start: Date,
        end: Date,
        currency: finstack_quant_core::currency::Currency,
    ) -> Result<finstack_quant_valuations_core::metrics::PeriodCash> {
        use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
        use finstack_quant_valuations_core::metrics::PeriodCash;
        self.validate_at(end)?;
        let mut cash = PeriodCash::zero(currency);
        let in_window =
            |date| self.settlement.includes(date, start) && !self.settlement.includes(date, end);
        let mut book = |due, amount: Money, income| -> Result<()> {
            if amount.amount_decimal().is_zero() {
                return Ok(());
            }
            let holder = match self.side {
                PayReceive::Pay => amount,
                PayReceive::Receive => amount.checked_neg(),
            };
            cash = cash.checked_add(PeriodCash::paid_on(holder, income, market, due, currency)?)?;
            Ok(())
        };
        let election = &self.settlement.claims;
        // Scheduled amounts settle on their contractual date unless an
        // explicit balance replaces them. Use actual recognized erosion,
        // including defaults during the coupon, through the last accrual day.
        for period in self.coupon_periods()? {
            let due = period.get_payment_date();
            if in_window(due) && election.scheduled_coupon(period.get_accrual_start()) {
                let basis = self.historical_accrual(&period, period.get_accrual_end())?;
                let buyer =
                    -self.notional.amount() * basis * (self.coupon_bp / BASIS_POINTS_PER_UNIT);
                book(
                    due,
                    Money::from_model_value(buyer, self.notional.currency())?,
                    true,
                )?;
            }
        }
        if let Some((due, upfront)) = self.upfront
            && in_window(due)
            && election.scheduled_upfront()
        {
            book(due, upfront.checked_neg(), true)?;
        }
        if let TrancheClaims::Confirmed { rows, .. } = election {
            for row in rows.iter().filter(|row| in_window(row.due)) {
                match row.payment {
                    TranchePayment::Unpaid {} => continue,
                    TranchePayment::Settled {} => {
                        let income = matches!(
                            row.kind,
                            TrancheClaimKind::Earned { .. }
                                | TrancheClaimKind::Upfront {}
                                | TrancheClaimKind::Rebate { .. }
                        );
                        book(row.due, row.amount, income)?;
                    }
                    TranchePayment::Partial { .. } => {
                        // The remaining due date does not establish the
                        // exchange date of the booked aggregate.
                        return Err(Error::Validation(format!(
                            "partial tranche claim {} needs a dated settlement for period cash",
                            row.id
                        )));
                    }
                }
            }
        }
        Ok(cash)
    }

    pub(crate) fn validate_at(&self, as_of: Date) -> Result<()> {
        self.validate()?;
        if self.credit_events.iter().any(|event| event.date > as_of) {
            return Err(Error::Validation(
                "recognized tranche credit event follows valuation close".into(),
            ));
        }
        if let TrancheClaims::Confirmed { as_of: close, .. } = &self.settlement.claims
            && *close != as_of
        {
            return Err(Error::Validation(
                "confirmed tranche balances must match valuation close".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cds_tranche::{CdsTranchePricer, TrancheCreditEvent, TrancheSchedule, TrancheSlice};
    use finstack_quant_core::{
        currency::Currency,
        dates::{DayCount, DayCountContextState},
        market_data::{context::MarketContext, term_structures::DiscountCurve},
        math::interp::{ExtrapolationPolicy, InterpStyle},
    };
    use time::macros::date;

    const CLOSE: Date = date!(2024 - 06 - 20);

    fn usd(value: &str) -> Money {
        Money::from_decimal_str(value, Currency::USD).expect("exact decimal cash")
    }

    fn confirmed() -> Result<CdsTranche> {
        let mut trade = CdsTranche::example()?;
        trade.maturity = CLOSE;
        trade.upfront = Some((CLOSE, usd("75.99")));
        trade.credit_events = vec![TrancheCreditEvent {
            date: CLOSE,
            exited_issuers: vec![],
            loss: 0.000003,
            recovered: 0.,
        }];
        trade.settlement.claims = TrancheClaims::Confirmed {
            as_of: CLOSE,
            rows: vec![
                TrancheClaim {
                    id: "coupon".into(),
                    kind: TrancheClaimKind::Earned {
                        period_start: date!(2024 - 03 - 20),
                    },
                    due: CLOSE,
                    amount: usd("-100.23"),
                    payment: TranchePayment::Unpaid {},
                },
                TrancheClaim {
                    id: "booking".into(),
                    kind: TrancheClaimKind::Upfront {},
                    due: CLOSE,
                    amount: usd("-75.99"),
                    payment: TranchePayment::Partial {
                        paid: usd("-20.00"),
                        unpaid: usd("-55.99"),
                    },
                },
                TrancheClaim {
                    id: "event".into(),
                    kind: TrancheClaimKind::Protection {
                        occurrence: date!(2024 - 06 - 19),
                        effective: CLOSE,
                    },
                    due: CLOSE,
                    amount: usd("1000"),
                    payment: TranchePayment::Unpaid {},
                },
                TrancheClaim {
                    id: "settlement".into(),
                    kind: TrancheClaimKind::Net {
                        components: vec!["event".into(), "booking".into(), "coupon".into()],
                    },
                    due: CLOSE,
                    amount: usd("843.78"),
                    payment: TranchePayment::Unpaid {},
                },
            ],
        };
        Ok(trade)
    }

    #[test]
    fn period_cash_uses_only_authenticated_receipts_and_the_contract_cutoff() -> Result<()> {
        use finstack_quant_valuations_core::metrics::collect_period_cash;
        let market = MarketContext::new();
        let trade = CdsTranche::example()?;
        let prior = date!(2024 - 06 - 19);
        // No loss settlement over this interval. The first coupon is still
        // included in the June 20 mark, hence no transfer before that close.
        let cash = collect_period_cash(&trade, &market, prior, CLOSE, Currency::USD)?;
        assert_eq!(cash.total, usd("0"));
        let paid =
            collect_period_cash(&trade, &market, CLOSE, date!(2024 - 06 - 21), Currency::USD)?;
        // USD 10m buyer, 100bp and 92 full ACT/360 days from March 20.
        assert!((paid.income.amount() + 25_555.555_555_555_555).abs() < 0.01);
        assert_eq!(paid.income, paid.total);

        let mut trade = confirmed()?;
        trade.settlement.include_today = false;
        assert!(collect_period_cash(&trade, &market, prior, CLOSE, Currency::USD).is_err());
        // Authenticated net receipt after the USD 75.99 upfront and USD
        // 100.23 earned premium are deducted from USD 1,000 of protection.
        if let TrancheClaims::Confirmed { rows, .. } = &mut trade.settlement.claims {
            rows[1].payment = TranchePayment::Unpaid {};
            rows[3].amount = usd("823.78");
            rows[3].payment = TranchePayment::Settled {};
        }
        let cash = collect_period_cash(&trade, &market, prior, CLOSE, Currency::USD)?;
        assert_eq!(cash.total, usd("823.78"));
        assert_eq!(cash.income, usd("0"));
        trade.side = PayReceive::Receive;
        assert_eq!(
            collect_period_cash(&trade, &market, prior, CLOSE, Currency::USD)?.total,
            usd("-823.78")
        );
        Ok(())
    }

    #[test]
    fn maturity_confirmation_replaces_earned_upfront_and_protection() -> Result<()> {
        // Independent settlement statement in USD, with credited upfront
        // payment of 20.00. All remaining balances clear on the same day.
        let mut trade = confirmed()?;
        let market = MarketContext::new();
        let pricer = CdsTranchePricer::gaussian();
        let rows = pricer.project_discountable_rows(&trade, &market, CLOSE)?;
        assert_eq!(rows.len(), 1);
        assert!(rows[0].confirmed);
        assert_eq!(rows[0].id, "settlement");
        assert_eq!(rows[0].cashflow.get_kind(), CFKind::DerivativeSettlement);
        assert_eq!(rows[0].cashflow.get_amount(), usd("843.78"));
        assert_eq!(pricer.price_tranche(&trade, &market, CLOSE)?, usd("843.78"));
        trade.side = PayReceive::Receive;
        assert_eq!(
            pricer.price_tranche(&trade, &market, CLOSE)?,
            usd("-843.78")
        );
        trade.settlement.include_today = false;
        assert_eq!(pricer.price_tranche(&trade, &market, CLOSE)?, usd("0"));
        Ok(())
    }

    #[test]
    fn wiped_layer_keeps_earned_premium_and_paid_event_state() -> Result<()> {
        let mut trade = confirmed()?;
        trade.credit_events[0].loss = 0.03;
        trade.maturity = date!(2024 - 09 - 20);
        // The event exhausts the tranche inside one six-month coupon.
        trade.schedule = TrancheSchedule::Bespoke {
            slices: vec![TrancheSlice {
                start: date!(2024 - 03 - 20),
                end: date!(2024 - 09 - 21),
                payment: date!(2024 - 09 - 20),
                day_count: DayCount::Act360,
                context: DayCountContextState::default(),
            }],
        };
        let TrancheClaims::Confirmed { rows, .. } = &mut trade.settlement.claims else {
            unreachable!()
        };
        rows.pop();
        rows[2].payment = TranchePayment::Settled {};
        let pricer = CdsTranchePricer::gaussian();
        let market = MarketContext::new();
        let cash = pricer.project_discountable_rows(&trade, &market, CLOSE)?;
        assert_eq!(cash.len(), 2);
        assert_eq!(cash[0].cashflow.get_amount(), usd("-100.23"));
        assert_eq!(cash[1].cashflow.get_amount(), usd("-55.99"));
        trade.settlement.claims = TrancheClaims::none();
        assert!(
            pricer
                .project_discountable_rows(&trade, &market, CLOSE)?
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn fully_eroded_layer_prices_each_dated_obligation_at_maturity() -> Result<()> {
        // CREDIT-18 worked maturity example. The 41–91% tranche loses 18%
        // of its face when the entire pool defaults with 50% recovery.
        let close = date!(2026 - 06 - 20);
        let start = date!(2026 - 06 - 15);
        let mut trade = CdsTranche::example()?;
        trade.notional = usd("1000000");
        trade.attach_pct = 41.0;
        trade.detach_pct = 91.0;
        trade.coupon_bp = 360.0;
        trade.upfront = Some((close, usd("20000")));
        trade.first_covered_day = start;
        trade.maturity = close;
        trade.schedule = TrancheSchedule::Quarterly {
            first_accrual_day: start,
            calendar_id: "weekends_only".into(),
        };
        trade.credit_events = vec![TrancheCreditEvent {
            date: close,
            exited_issuers: vec![],
            loss: 0.5,
            recovered: 0.5,
        }];
        trade.settlement.claims = TrancheClaims::Confirmed {
            as_of: close,
            rows: vec![
                TrancheClaim {
                    id: "auction".into(),
                    kind: TrancheClaimKind::Protection {
                        occurrence: close,
                        effective: close,
                    },
                    due: date!(2026 - 06 - 23),
                    amount: usd("180000"),
                    payment: TranchePayment::Partial {
                        paid: usd("50000"),
                        unpaid: usd("130000"),
                    },
                },
                TrancheClaim {
                    id: "rebate".into(),
                    kind: TrancheClaimKind::Rebate {
                        period_start: start,
                        occurrence: close,
                        effective: close,
                    },
                    due: date!(2026 - 06 - 24),
                    amount: usd("2000"),
                    payment: TranchePayment::Unpaid {},
                },
            ],
        };
        // ACT/365F knot times for June 22–24. No live credit curve.
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(close)
            .day_count(DayCount::Act365F)
            .knots([
                (0.0, 1.0),
                (0.005_479_452_054_794_521, 0.99),
                (0.008_219_178_082_191_78, 0.98),
                (0.010_958_904_109_589_041, 0.97),
            ])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()?;
        let market = MarketContext::new().insert(discount)?;
        let pricer = CdsTranchePricer::gaussian();
        let report = pricer.project(&trade, &market, close)?;
        assert!(report.closes.is_empty());
        assert_eq!(report.rows.len(), 4);
        assert!(report.rows.iter().all(|row| row.confirmed));
        assert_eq!(report.rows[0].cashflow.get_amount(), usd("-20000"));
        assert_eq!(report.rows[1].cashflow.get_date(), date!(2026 - 06 - 22));
        assert_eq!(report.rows[1].cashflow.get_amount(), usd("-600"));
        assert_eq!(report.rows[2].cashflow.get_amount(), usd("130000"));
        assert_eq!(report.rows[3].period, Some(0));
        assert_eq!(report.rows[3].cashflow.get_amount(), usd("2000"));
        // Less than 1e-14 relative error for binary64 discounting of four rows.
        assert!((report.raw_pv - 108_746.0).abs() < 1e-9);
        trade.settlement.include_today = false;
        let ex_today = pricer.project(&trade, &market, close)?;
        assert_eq!(ex_today.rows.len(), 3);
        assert!((ex_today.raw_pv - 128_746.0).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn overdue_rebate_needs_an_actual_replacement_due_date() -> Result<()> {
        let effective = date!(2024 - 09 - 20);
        let close = date!(2024 - 09 - 23);
        let mut trade = CdsTranche::example()?;
        trade.coupon_bp = 0.0;
        trade.maturity = effective;
        trade.credit_events = vec![TrancheCreditEvent {
            date: effective,
            exited_issuers: vec![],
            loss: 0.01,
            recovered: 0.005,
        }];
        // Signed credit memo for a June occurrence recognized in September.
        trade.settlement.claims = TrancheClaims::Confirmed {
            as_of: close,
            rows: vec![TrancheClaim {
                id: "june-adjustment".into(),
                kind: TrancheClaimKind::Rebate {
                    period_start: date!(2024 - 03 - 20),
                    occurrence: date!(2024 - 06 - 19),
                    effective,
                },
                due: effective,
                amount: usd("134.13"),
                payment: TranchePayment::Unpaid {},
            }],
        };
        let market = MarketContext::new();
        let pricer = CdsTranchePricer::gaussian();
        assert!(pricer.project(&trade, &market, close).is_err());
        let TrancheClaims::Confirmed { rows, .. } = &mut trade.settlement.claims else {
            unreachable!()
        };
        rows[0].due = close;
        let report = pricer.project(&trade, &market, close)?;
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.rows[0].period, Some(0));
        assert_eq!(report.rows[0].cashflow.get_date(), close);
        assert_eq!(report.pv, usd("134.13"));
        Ok(())
    }

    #[test]
    fn restored_tranche_requires_an_exact_confirmed_balance_and_payment_state() -> Result<()> {
        let trade = confirmed()?;
        let wire = serde_json::to_value(&trade).expect("serialize confirmed settlement");
        let restored: CdsTranche =
            serde_json::from_value(wire.clone()).expect("validated confirmed settlement");
        assert_eq!(restored.settlement.claims, trade.settlement.claims);
        let mut changed = wire.clone();
        changed["settlement"]["claims"]["rows"][3]["amount"]["amount"] =
            serde_json::json!("843.780000000000000001");
        assert!(serde_json::from_value::<CdsTranche>(changed).is_err());
        let mut changed = wire;
        changed["settlement"]["claims"]["rows"][1]["payment"]["status"] =
            serde_json::json!("settled");
        assert!(serde_json::from_value::<CdsTranche>(changed).is_err());
        Ok(())
    }

    #[test]
    fn excluded_cash_still_requires_reconciled_nonoverlapping_balances() -> Result<()> {
        let mut trade = confirmed()?;
        trade.settlement.include_today = false;
        assert!(trade.validate_at(date!(2024 - 06 - 21)).is_err());
        let TrancheClaims::Confirmed { rows, .. } = &mut trade.settlement.claims else {
            unreachable!()
        };
        rows[1].payment = TranchePayment::Partial {
            paid: usd("-20"),
            unpaid: usd("-55.990000000000000001"),
        };
        assert!(trade.validate_at(CLOSE).is_err());
        let mut trade = confirmed()?;
        let TrancheClaims::Confirmed { rows, .. } = &mut trade.settlement.claims else {
            unreachable!()
        };
        rows[3].kind = TrancheClaimKind::Net {
            components: vec!["event".into(), "event".into()],
        };
        rows[3].amount = usd("2000");
        assert!(trade.validate_at(CLOSE).is_err());
        let mut trade = confirmed()?;
        trade.credit_events[0].date = date!(2024 - 06 - 18);
        assert!(trade.validate_at(CLOSE).is_err());
        let mut trade = confirmed()?;
        trade.maturity = date!(2024 - 09 - 20);
        let TrancheClaims::Confirmed { rows, .. } = &mut trade.settlement.claims else {
            unreachable!()
        };
        rows[0].kind = TrancheClaimKind::Earned {
            period_start: CLOSE,
        };
        assert!(trade.validate_at(CLOSE).is_err());
        Ok(())
    }
}
