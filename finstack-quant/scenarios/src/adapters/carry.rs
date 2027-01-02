//! Inventory carry on the opening and admitted rolled market, before later shocks.

use crate::{CarryCoverage, CarryPosition, CarryRow, CarryStage, CarryStatus};
use finstack_quant_attribution::price_horizon_endpoint;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::collect_period_cash;
use finstack_quant_valuations::pricer::InstrumentType;
use indexmap::IndexMap;

pub(super) struct RollMarkets<'a> {
    pub(super) policy: &'a crate::TimeRollPolicy,
    pub(super) extra_fixing_instrument: Option<&'a dyn Instrument>,
    pub(super) opening: &'a MarketContext,
    pub(super) rolled: &'a MarketContext,
    pub(super) closing_options: &'a dyn Fn() -> PricingOptions,
    pub(super) pricing_options: &'a PricingOptions,
    pub(super) positions: Option<&'a [CarryPosition]>,
}

struct ClosingState {
    market: MarketContext,
    options: PricingOptions,
}

impl RollMarkets<'_> {
    fn capped(
        &self,
        instruments: &[Box<dyn Instrument>],
        start: Date,
        end: Date,
    ) -> crate::Result<ClosingState> {
        let mut market = super::time_roll::condition_market(
            self.opening,
            instruments,
            self.extra_fixing_instrument,
            start,
            end,
            self.policy,
        )?;
        let options = (self.closing_options)();
        if !self.policy.hazard_rolls.is_empty() {
            let provider = options.recalibration_provider.as_deref().ok_or_else(|| {
                crate::Error::Validation(
                    "capped hazard replay requires a recalibration provider".into(),
                )
            })?;
            super::time_roll::replay_hazard_rolls(
                provider,
                self.opening,
                &mut market,
                end,
                &self.policy.hazard_rolls,
            )?;
        }
        Ok(ClosingState { market, options })
    }
}

type InstrumentPnlResult = (
    Vec<(String, Money)>,
    IndexMap<Currency, Money>,
    Vec<(String, String)>,
    CarryCoverage,
);

fn add_by_currency(
    totals: &mut IndexMap<Currency, Money>,
    money: Money,
) -> finstack_quant_core::Result<()> {
    let value = totals
        .entry(money.currency())
        .or_insert_with(|| Money::zero(money.currency()));
    *value = value.checked_add(money)?;
    Ok(())
}

impl CarryStage {
    fn label(self) -> &'static str {
        match self {
            Self::OpeningPrice => "t0 valuation",
            Self::ClosingPrice => "t1 valuation",
            Self::Settlement => "period cash",
            Self::Measurement => "carry measurement",
            Self::Aggregation => "carry aggregation",
        }
    }
}

fn measure(
    row: &mut CarryRow,
    instruments: &[Box<dyn Instrument>],
    markets: &RollMarkets<'_>,
    capped: &mut std::collections::HashMap<Date, ClosingState>,
    closing_options: &PricingOptions,
    start: Date,
    horizon: Date,
) -> crate::Result<()> {
    let instrument = instruments[row.slot].as_ref();
    let position = row.position.as_ref();
    let scale = |amount: Money| position.map_or(Ok(amount), |lot| amount.checked_mul(lot.scale.0));
    let pricing = markets.pricing_options;
    row.failure = Some(CarryStage::OpeningPrice);
    let stated = instrument.recorded_at(start);
    let instrument = stated.as_deref().unwrap_or(instrument);
    let opening = scale(
        price_horizon_endpoint(instrument, markets.opening, start, &[], pricing.clone())?.value,
    )?;
    row.opening = Some(opening);
    row.failure = Some(CarryStage::Settlement);
    // The existing product owner limits its carry window to the last
    // payment. Use that same date for the market, held state and cash.
    let end = instrument
        .last_payment_date(markets.opening, start)?
        .filter(|date| *date > start && *date < horizon)
        .unwrap_or(horizon);
    let (rolled, options) = if end < horizon {
        let state = match capped.entry(end) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(markets.capped(instruments, start, end)?)
            }
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
        };
        (&state.market, &state.options)
    } else {
        (markets.rolled, closing_options)
    };
    let model = pricing.model.unwrap_or_else(|| instrument.default_model());
    let held = instrument
        .horizon_observed_state(
            markets.opening,
            start,
            end,
            model,
            finstack_quant_valuations::instruments::HorizonHold {
                observations: true,
                volatility: markets.policy.volatility == crate::RollVolatility::Preserve,
            },
        )?
        .or_else(|| instrument.recorded_at(end));
    let mut cash = IndexMap::new();
    if matches!(
        instrument.key(),
        InstrumentType::FxForward | InstrumentType::FxSwap
    ) {
        // These deliverable FX schedules are complete principal exchanges.
        // Preserve both native legs over the product's own payment cuts.
        let include_start = instrument.includes_cashflows_on(start)?;
        let include_end = !instrument.includes_cashflows_on(end)?;
        for (due, payment) in
            instrument.get_settlements(markets.opening, start, start, include_start)?
        {
            if due < end || (due == end && include_end) {
                add_by_currency(&mut cash, scale(payment)?)?;
            }
        }
    } else {
        let paid =
            collect_period_cash(instrument, markets.opening, start, end, opening.currency())?.total;
        if !paid.amount_decimal().is_zero() {
            add_by_currency(&mut cash, scale(paid)?)?;
        }
    }
    row.cash = cash;

    row.failure = Some(CarryStage::ClosingPrice);
    let closing_mark = price_horizon_endpoint(
        held.as_deref().unwrap_or(instrument),
        rolled,
        end,
        &[],
        options.clone(),
    )?
    .value;
    let closing = scale(closing_mark)?;
    row.closing = Some(closing);

    row.failure = Some(CarryStage::Measurement);
    row.carry = contributions(opening, closing, &row.cash)?;
    row.failure = None;
    Ok(())
}

fn contributions(
    opening: Money,
    closing: Money,
    cash: &IndexMap<Currency, Money>,
) -> finstack_quant_core::Result<IndexMap<Currency, Money>> {
    let mut carry = IndexMap::new();
    add_by_currency(&mut carry, closing.checked_sub(opening)?)?;
    for amount in cash.values() {
        add_by_currency(&mut carry, *amount)?;
    }
    Ok(carry)
}

fn admit(
    totals: &mut IndexMap<Currency, Money>,
    contributions: &IndexMap<Currency, Money>,
) -> finstack_quant_core::Result<()> {
    let mut candidate = totals.clone();
    for value in contributions.values() {
        add_by_currency(&mut candidate, *value)?;
    }
    *totals = candidate;
    Ok(())
}

/// Execute in inventory order. The enclosing portfolio may be scheduling states,
/// so this fold must never create a second axis of parallel work.
pub(super) fn calculate_instrument_pnl(
    instruments: &[Box<dyn Instrument>],
    markets: &RollMarkets<'_>,
    start: Date,
    end: Date,
) -> InstrumentPnlResult {
    let mut instrument_carry = Vec::new();
    let mut total_carry = IndexMap::new();
    let mut failed_instruments = Vec::new();
    let mut rows = Vec::with_capacity(instruments.len());
    let closing_options = (markets.closing_options)();
    let mut capped = std::collections::HashMap::new();
    for (slot, instrument) in instruments.iter().enumerate() {
        let mut row = CarryRow {
            slot,
            instrument_id: instrument.id().to_owned(),
            position: markets.positions.map(|positions| positions[slot].clone()),
            opening: None,
            closing: None,
            cash: IndexMap::new(),
            carry: IndexMap::new(),
            failure: None,
        };
        if let Err(err) = measure(
            &mut row,
            instruments,
            markets,
            &mut capped,
            &closing_options,
            start,
            end,
        ) {
            let label = row.failure.unwrap_or(CarryStage::Measurement).label();
            failed_instruments.push((row.instrument_id.clone(), format!("{label} failed: {err}")));
        } else if let Err(err) = admit(&mut total_carry, &row.carry) {
            row.carry.clear();
            row.failure = Some(CarryStage::Aggregation);
            failed_instruments.push((
                row.instrument_id.clone(),
                format!("carry aggregation failed: {err}"),
            ));
        } else {
            instrument_carry.extend(
                row.carry
                    .values()
                    .map(|amount| (row.instrument_id.clone(), *amount)),
            );
        }
        rows.push(row);
    }
    let failed = failed_instruments.len();
    let coverage = CarryCoverage {
        requested: rows.len(),
        successful: rows.len() - failed,
        failed,
        status: if failed == 0 {
            CarryStatus::Complete
        } else {
            CarryStatus::Incomplete
        },
        rows,
    };
    (instrument_carry, total_carry, failed_instruments, coverage)
}

impl crate::RollForwardReport {
    /// Corroborate every measured slot, including failed attempts, against
    /// the captured owned inventory and pre-shock market transition.
    pub(crate) fn verify_carry(
        &self,
        instruments: &[Box<dyn Instrument>],
        opening: &MarketContext,
        rolled: &MarketContext,
        policy: &crate::TimeRollPolicy,
        config: &finstack_quant_core::config::FinstackConfig,
    ) -> crate::Result<()> {
        use finstack_quant_core::canonical::content_hash;
        let engine = crate::ScenarioEngine::with_config(config.clone());
        let markets = RollMarkets {
            opening,
            rolled,
            policy,
            pricing_options: &engine.pricing_options(),
            closing_options: &|| engine.pricing_options(),
            extra_fixing_instrument: None,
            positions: None,
        };
        let measured =
            calculate_instrument_pnl(instruments, &markets, self.old_date, self.new_date);
        let reported = (
            &self.instrument_carry,
            &self.total_carry,
            &self.failed_instruments,
            &self.coverage,
        );
        if content_hash(&measured)? != content_hash(&reported)? {
            return Err(crate::Error::Validation(
                "carry measurement disagrees with captured opening inputs".into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn validate_carry(&self, elected: bool) -> crate::Result<()> {
        let invalid = || crate::Error::Validation("inconsistent scenario carry evidence".into());
        let coverage = &self.coverage;
        let status = if self.old_date == self.new_date {
            CarryStatus::Identity
        } else if !elected {
            CarryStatus::Skipped
        } else if self.failed_instruments.is_empty() {
            CarryStatus::Complete
        } else {
            CarryStatus::Incomplete
        };
        if coverage.status != status
            || coverage.requested != coverage.rows.len()
            || coverage.failed != self.failed_instruments.len()
            || coverage.successful.checked_add(coverage.failed) != Some(coverage.requested)
            || (matches!(status, CarryStatus::Identity | CarryStatus::Skipped)
                && coverage.requested != 0)
        {
            return Err(invalid());
        }
        let mut totals = IndexMap::new();
        let mut successes = self.instrument_carry.iter();
        let mut failures = self.failed_instruments.iter();
        let mut ids = std::collections::HashSet::new();
        let sized = coverage
            .rows
            .first()
            .is_some_and(|row| row.position.is_some());
        for (slot, row) in coverage.rows.iter().enumerate() {
            if row.slot != slot
                || row.position.is_some() != sized
                || row.position.as_ref().is_some_and(|position| {
                    position.instrument_id != row.instrument_id
                        || position.position_id.trim().is_empty()
                        || !ids.insert(&position.position_id)
                })
                || row.cash.iter().any(|(ccy, money)| money.currency() != *ccy)
            {
                return Err(invalid());
            }
            if let Some(stage) = row.failure {
                let (id, reason) = failures.next().ok_or_else(invalid)?;
                let has_both = matches!(stage, CarryStage::Measurement | CarryStage::Aggregation);
                if id != &row.instrument_id
                    || !reason.starts_with(&format!("{} failed: ", stage.label()))
                    || !row.carry.is_empty()
                    || (stage == CarryStage::OpeningPrice) != row.opening.is_none()
                    || has_both != row.closing.is_some()
                    || (matches!(stage, CarryStage::OpeningPrice | CarryStage::Settlement)
                        && !row.cash.is_empty())
                {
                    return Err(invalid());
                }
                if let (Some(opening), Some(closing)) = (row.opening, row.closing) {
                    let amounts = contributions(opening, closing, &row.cash);
                    if stage == CarryStage::Measurement {
                        if amounts.is_ok() {
                            return Err(invalid());
                        }
                    } else if admit(&mut totals.clone(), &amounts?).is_ok() {
                        return Err(invalid());
                    }
                }
                continue;
            }
            let opening = row.opening.ok_or_else(invalid)?;
            let closing = row.closing.ok_or_else(invalid)?;
            let mut expected = contributions(opening, closing, &row.cash)?;
            if expected != row.carry {
                return Err(invalid());
            }
            // Inventory occurrences are ordered. Object keys can be sorted
            // by a canonical JSON encoder without affecting that sequence.
            for index in 0..row.carry.len() {
                let (id, amount) = successes.next().ok_or_else(invalid)?;
                if id != &row.instrument_id
                    || (index == 0 && amount.currency() != opening.currency())
                    || expected.swap_remove(&amount.currency()) != Some(*amount)
                {
                    return Err(invalid());
                }
            }
            admit(&mut totals, &row.carry)?;
        }
        if successes.next().is_some() || failures.next().is_some() || totals != self.total_carry {
            return Err(invalid());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn carry_discards_every_currency_when_adding_one_cent_is_not_representable() {
        // SCENARIOS-014. EUR 10^28 + EUR 0.01 requires 31 significant
        // digits. The USD leg, processed first, must also be discarded.
        let prior_eur = Money::from_decimal_str("10000000000000000000000000000", Currency::EUR)
            .expect("exact prior balance");
        let mut totals = IndexMap::from([
            (Currency::USD, Money::from((100_i64, Currency::USD))),
            (Currency::EUR, prior_eur),
        ]);
        let contributions = IndexMap::from([
            (Currency::USD, Money::from((2_i64, Currency::USD))),
            (
                Currency::EUR,
                Money::from_decimal_str("0.01", Currency::EUR).expect("one cent"),
            ),
        ]);
        assert!(admit(&mut totals, &contributions).is_err());
        assert_eq!(
            totals[&Currency::USD],
            Money::from((100_i64, Currency::USD))
        );
        assert_eq!(totals[&Currency::EUR], prior_eur);
    }
}
