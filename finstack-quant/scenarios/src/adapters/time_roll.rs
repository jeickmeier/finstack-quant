//! Time roll-forward adapter with carry/theta calculations.
//!
//! Implements the `OperationSpec::TimeRollForward` variant by advancing the
//! valuation date, recomputing time-dependent instrument metrics, and returning
//! a structured report of the resulting P&L decomposition.

use super::carry::{RollMarkets, calculate_instrument_pnl};
use crate::TimeRollMode;
use crate::context::ExecutionContext;
use crate::error::Result;
use crate::report::application::RollForwardReport;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, HolidayCalendar, Tenor, WEEKENDS_ONLY,
};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use indexmap::IndexMap;
use std::sync::Arc;

use crate::{CarryCoverage, Error, HazardRoll, HazardRollEvidence, RollFixings, TimeRollPolicy};
use finstack_quant_valuations::recalibration::RecalibrationProvider;

pub(crate) struct RollInputs<'a> {
    pub(crate) period: &'a str,
    pub(crate) mode: TimeRollMode,
    pub(crate) policy: &'a TimeRollPolicy,
    pub(crate) provider: &'a dyn RecalibrationProvider,
    pub(crate) closing_options: &'a dyn Fn() -> PricingOptions,
    pub(crate) pricing_options: &'a PricingOptions,
    pub(crate) extra_fixing_instrument: Option<&'a dyn Instrument>,
    pub(crate) positions: Option<&'a [crate::CarryPosition]>,
}

fn roll_calendar_id(
    mode: TimeRollMode,
    calendar: Option<&dyn HolidayCalendar>,
) -> Result<Option<String>> {
    match mode {
        TimeRollMode::ExactDate
        | TimeRollMode::CalendarDays
        | TimeRollMode::WeekendsOnlyModifiedFollowing => Ok(None),
        _ => {
            let id = calendar
                .and_then(HolidayCalendar::calendar_id)
                .ok_or_else(|| {
                    Error::Validation(
                        "adjusted scenario roll requires a calendar with a registered identifier"
                            .into(),
                    )
                })?;
            Ok(Some(finstack_quant_core::dates::canonical_calendar_id(
                &id,
            )?))
        }
    }
}

/// Resolve a single endpoint. Always measure the actual span after any adjustment.
fn resolve_roll_dates(
    old_date: Date,
    period: &str,
    mode: TimeRollMode,
    calendar: Option<&dyn HolidayCalendar>,
) -> Result<(Date, i64)> {
    let tenor = |calendar: Option<&dyn HolidayCalendar>, convention| {
        Tenor::parse(period)?.add_to_date(old_date, calendar, convention)
    };
    let new_date = match mode {
        TimeRollMode::ExactDate => finstack_quant_core::dates::parse_iso_date(period)?,
        TimeRollMode::CalendarDays => tenor(None, BusinessDayConvention::Unadjusted)?,
        TimeRollMode::WeekendsOnlyModifiedFollowing => tenor(
            Some(&WEEKENDS_ONLY),
            BusinessDayConvention::ModifiedFollowing,
        )?,
        TimeRollMode::Following => tenor(calendar, BusinessDayConvention::Following)?,
        TimeRollMode::ModifiedFollowing => {
            tenor(calendar, BusinessDayConvention::ModifiedFollowing)?
        }
        TimeRollMode::Preceding => tenor(calendar, BusinessDayConvention::Preceding)?,
        TimeRollMode::ModifiedPreceding => {
            tenor(calendar, BusinessDayConvention::ModifiedPreceding)?
        }
    };
    if new_date < old_date {
        return Err(Error::InvalidPeriod(format!(
            "TimeRollForward period '{period}' produced a backward shift to {new_date} from {old_date}"
        )));
    }
    Ok((new_date, (new_date - old_date).whole_days()))
}

/// Use the same quote-backed opening information set for dependency discovery,
/// horizon conditioning, any elected requotes and both carry marks.
pub(crate) fn apply_time_roll_forward(
    ctx: &mut ExecutionContext,
    inputs: RollInputs<'_>,
) -> Result<RollForwardReport> {
    let RollInputs {
        period,
        mode,
        policy,
        provider,
        pricing_options,
        closing_options,
        extra_fixing_instrument,
        positions,
    } = inputs;
    let old_date = ctx.as_of;
    let calendar_id = roll_calendar_id(mode, ctx.calendar)?;
    let (new_date, days) = resolve_roll_dates(old_date, period, mode, ctx.calendar)?;
    if days == 0 {
        if !policy.hazard_rolls.is_empty() || policy.fixings != RollFixings::Preserve {
            return Err(Error::Validation(
                "identity roll requires preserved information and no hazard replay".into(),
            ));
        }
        return Ok(RollForwardReport {
            old_date,
            new_date,
            days,
            calendar_id,
            hazard_replays: Vec::new(),
            instrument_carry: Vec::new(),
            total_carry: IndexMap::new(),
            failed_instruments: Vec::new(),
            coverage: CarryCoverage::identity(),
        });
    }
    let opening = match ctx.market.fx() {
        Some(fx) => {
            ctx.market
                .clone()
                .insert_fx(finstack_quant_core::money::fx::FxMatrix::from_state(
                    &fx.get_serializable_state()?,
                )?)
        }
        None => ctx.market.clone(),
    };
    let mut rolled_market = condition_market(
        &opening,
        ctx.instruments
            .as_ref()
            .map_or(&[][..], |items| items.as_slice()),
        extra_fixing_instrument,
        old_date,
        new_date,
        policy,
    )?;
    let hazard_replays = replay_hazard_rolls(
        provider,
        &opening,
        &mut rolled_market,
        new_date,
        &policy.hazard_rolls,
    )?;
    let (instrument_carry, total_carry, failed_instruments, coverage) = if policy.carry {
        let instruments = ctx.instruments.as_ref().ok_or_else(|| {
            Error::Validation("elected time roll carry requires inventory".into())
        })?;
        let markets = RollMarkets {
            opening: &opening,
            policy,
            rolled: &rolled_market,
            pricing_options,
            closing_options,
            extra_fixing_instrument,
            positions,
        };
        calculate_instrument_pnl(instruments, &markets, old_date, new_date)
    } else {
        (
            Vec::new(),
            IndexMap::new(),
            Vec::new(),
            CarryCoverage::skipped(),
        )
    };
    *ctx.market = rolled_market;
    ctx.as_of = new_date;
    Ok(RollForwardReport {
        old_date,
        new_date,
        days,
        calendar_id,
        hazard_replays,
        instrument_carry,
        total_carry,
        failed_instruments,
        coverage,
    })
}

/// Apply information policy and conditioning to an already frozen market.
/// Validation can reconstruct the same horizon without pricing either carry leg.
pub(crate) fn condition_market(
    opening: &MarketContext,
    instruments: &[Box<dyn Instrument>],
    extra_fixing_instrument: Option<&dyn Instrument>,
    old_date: Date,
    new_date: Date,
    policy: &TimeRollPolicy,
) -> Result<MarketContext> {
    let mut rolled_market = match policy.fixings {
        RollFixings::Preserve => opening
            .condition_from(old_date, new_date)?
            .with_fixing_cutoff(opening.get_information_date(old_date)),
        RollFixings::Project => {
            let mut observations = Vec::new();
            for instrument in extra_fixing_instrument
                .into_iter()
                .chain(instruments.iter().map(Box::as_ref))
            {
                observations
                    .extend(instrument.projected_fixing_observations(opening, old_date, new_date)?);
            }
            finstack_quant_cashflows::fixings::roll_fixings(
                opening,
                &observations,
                old_date,
                new_date,
            )?
            .condition_from(old_date, new_date)?
            .with_fixing_cutoff(new_date)
        }
    };
    if policy.volatility == crate::RollVolatility::ConstantTenor {
        rolled_market.roll_volatility_clocks(old_date, new_date)?;
    }
    Ok(rolled_market)
}

/// Only explicit horizon elections may replace conditional intensities.
pub(super) fn replay_hazard_rolls(
    provider: &dyn RecalibrationProvider,
    opening: &MarketContext,
    target_market: &mut MarketContext,
    horizon: Date,
    elections: &[HazardRoll],
) -> Result<Vec<HazardRollEvidence>> {
    use finstack_quant_valuations::recalibration::{
        HazardRecalibrationAction, HazardRecalibrationRequest,
    };
    if elections.is_empty() {
        return Ok(Vec::new());
    }
    let source_market = Arc::new(opening.clone());
    let mut evidence = Vec::with_capacity(elections.len());
    for election in elections {
        let hazard = opening.get_hazard(&election.hazard_id)?;
        let recipe = hazard.hazard_calibration().ok_or_else(|| {
            Error::Validation(format!(
                "horizon replay requires a calibration recipe for '{}'",
                election.hazard_id
            ))
        })?;
        let mut expired_indices = Vec::new();
        for (index, input) in recipe.spread_risk_inputs().iter().enumerate() {
            if input.pillar_date <= horizon {
                expired_indices.push(u32::try_from(index).map_err(|_| {
                    Error::Validation("horizon replay exceeds the supported recipe size".into())
                })?);
            } else if input.pillar_date > election.end_date {
                return Err(Error::Validation(format!(
                    "horizon replay end_date {} excludes pillar {}",
                    election.end_date, input.pillar_date
                )));
            }
        }
        let live_count = recipe.spread_risk_inputs().len() - expired_indices.len();
        if live_count == 0
            || (election.end_date - horizon).whole_days() >= i64::from(election.max_days)
        {
            return Err(Error::Validation(format!(
                "horizon replay for '{}' requires live contracts and full civil-date coverage",
                election.hazard_id
            )));
        }
        finstack_quant_calibration::recalibration::verify_hazard_source(
            &hazard,
            &election.discount_curve_id,
            &source_market,
        )?;
        let rebuilt = provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
            hazard: Arc::clone(&hazard),
            source_market: Arc::clone(&source_market),
            target_market: Arc::new(target_market.clone()),
            discount_curve_id: election.discount_curve_id.clone(),
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::TimeRollReplay,
        })?;
        if rebuilt.id() != hazard.id() || rebuilt.base_date() != horizon {
            return Err(Error::Validation(
                "horizon replay returned a mismatched curve or date".into(),
            ));
        }
        finstack_quant_calibration::recalibration::verify_hazard_refit(
            &hazard,
            &rebuilt,
            &election.discount_curve_id,
            target_market,
            &HazardRecalibrationAction::TimeRollReplay,
        )?;
        let (max_abs_error, worst_date) =
            finstack_quant_calibration::recalibration::qualify_horizon_replay(
                &hazard,
                &rebuilt,
                horizon,
                election.end_date,
                election.max_abs_error,
                election.max_days,
            )?;
        target_market.insert_mut(rebuilt.as_ref().clone())?;
        evidence.push(HazardRollEvidence {
            election: election.clone(),
            source: hazard.as_ref().clone(),
            replayed: rebuilt.as_ref().clone(),
            expired_indices,
            live_count,
            max_abs_error,
            worst_date,
        });
    }
    Ok(evidence)
}

impl RollForwardReport {
    pub(crate) fn validate_fixing_cutoff(
        &self,
        spec: &crate::ScenarioSpec,
        closing: &MarketContextState,
        opening: Option<&MarketContextState>,
    ) -> Result<()> {
        let invalid = || Error::Validation("inconsistent scenario fixing cutoff".into());
        let fixings = spec
            .operations
            .iter()
            .find_map(|op| {
                if let crate::OperationSpec::TimeRollForward { policy, .. } = op {
                    Some(policy.fixings)
                } else {
                    None
                }
            })
            .ok_or_else(invalid)?;
        if let Some(source) = opening
            && (source.fixings_known_through != closing.fixings_known_through
                || (fixings == RollFixings::Preserve
                    && (source.published_fixings != closing.published_fixings
                        || (self.days == 0 && source.fixing_cutoff != closing.fixing_cutoff))))
        {
            return Err(invalid());
        }
        if self.days == 0 {
            return Ok(());
        }
        let date = closing.fixing_cutoff.ok_or_else(invalid)?.0;
        match fixings {
            RollFixings::Project if date != self.new_date => Err(invalid()),
            RollFixings::Preserve => {
                let bound = opening
                    .and_then(|state| state.fixing_cutoff)
                    .map_or(self.old_date, |cutoff| self.old_date.min(cutoff.0));
                let selected = closing
                    .fixings_known_through
                    .map_or(bound, |complete| complete.0.max(bound));
                if date > selected
                    || (opening.is_some() && date != selected)
                    || closing
                        .fixings_known_through
                        .is_some_and(|complete| date < complete.0)
                {
                    return Err(invalid());
                }
                Ok(())
            }
            RollFixings::Project => Ok(()),
        }
    }

    pub(crate) fn validate_roll(
        &self,
        period: &str,
        mode: TimeRollMode,
        policy: &TimeRollPolicy,
    ) -> Result<()> {
        let invalid = || Error::Validation("inconsistent scenario roll evidence".into());
        let calendar = self
            .calendar_id
            .as_deref()
            .map(finstack_quant_core::dates::calendar_by_id_strict)
            .transpose()?;
        if roll_calendar_id(mode, calendar)? != self.calendar_id
            || resolve_roll_dates(self.old_date, period, mode, calendar)?
                != (self.new_date, self.days)
            || (self.days == 0
                && (policy.fixings != RollFixings::Preserve || !policy.hazard_rolls.is_empty()))
            || self.hazard_replays.len() != policy.hazard_rolls.len()
        {
            return Err(invalid());
        }
        for (evidence, request) in self.hazard_replays.iter().zip(&policy.hazard_rolls) {
            if evidence.election != *request {
                return Err(invalid());
            }
        }
        Ok(())
    }

    pub(crate) fn validate_roll_rows(&self) -> Result<()> {
        if let Some(id) = &self.calendar_id
            && finstack_quant_core::dates::canonical_calendar_id(id)? != *id
        {
            return Err(Error::Validation("noncanonical time roll calendar".into()));
        }
        let mut seen = finstack_quant_core::FxHashSet::default();
        for evidence in &self.hazard_replays {
            if self.days == 0 || !seen.insert(&evidence.election.hazard_id) {
                return Err(Error::Validation("invalid hazard replay selection".into()));
            }
            evidence.validate_lineage(self.new_date)?;
        }
        Ok(())
    }
}

impl HazardRollEvidence {
    fn validate_lineage(&self, horizon: Date) -> Result<()> {
        let invalid = || Error::Validation("inconsistent hazard replay lineage".into());
        let request = &self.election;
        let opening = self.source.hazard_calibration().ok_or_else(invalid)?;
        let derived = self.replayed.hazard_calibration().ok_or_else(invalid)?;
        if self.source.id() != &request.hazard_id
            || self.replayed.id() != &request.hazard_id
            || self.replayed.base_date() != horizon
            || self.source.recovery_rate().to_bits() != self.replayed.recovery_rate().to_bits()
            || self.source.fx_policy() != self.replayed.fx_policy()
            || [opening, derived].iter().any(|recipe| {
                recipe.hazard_params()["discount_curve_id"].as_str()
                    != Some(request.discount_curve_id.as_str())
            })
            || self.live_count == 0
            || self.live_count != derived.spread_risk_inputs().len()
        {
            return Err(invalid());
        }
        let mut expired = self.expired_indices.iter();
        let mut live = derived.spread_risk_inputs().iter();
        for (index, original) in opening.spread_risk_inputs().iter().enumerate() {
            if original.pillar_date <= horizon {
                if expired.next().copied() != Some(u32::try_from(index).map_err(|_| invalid())?) {
                    return Err(invalid());
                }
            } else {
                let quote = live.next().ok_or_else(invalid)?;
                if original.pillar_date != quote.pillar_date
                    || original.quote["id"] != quote.quote["id"]
                {
                    return Err(invalid());
                }
            }
        }
        if expired.next().is_some() || live.next().is_some() {
            return Err(invalid());
        }
        // The calibration owner verifies the complete policy under exact
        // JSON number semantics, including JavaScript's 10 versus 10.0.
        finstack_quant_calibration::recalibration::verify_hazard_transition(
            &self.source,
            &self.replayed,
            &request.discount_curve_id,
            &finstack_quant_valuations::recalibration::HazardRecalibrationAction::TimeRollReplay,
        )?;
        let (error, date) = finstack_quant_calibration::recalibration::qualify_horizon_replay(
            &self.source,
            &self.replayed,
            horizon,
            request.end_date,
            request.max_abs_error,
            request.max_days,
        )?;
        if error.to_bits() != self.max_abs_error.to_bits() || date != self.worst_date {
            return Err(invalid());
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/time_roll.rs"]
mod tests;
