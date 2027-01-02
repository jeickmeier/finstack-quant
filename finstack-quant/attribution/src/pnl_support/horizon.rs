//! The attribution window: T1 values with chosen inputs held at the opening,
//! and the cash the window paid.

use super::endpoints::{declares_level_series, rate_forwards};
use super::frozen_market_at_horizon;
use crate::AttributionRequest;
use crate::factors::{MarketRestoreFlags, price_fixing_ids, restore_rate_fixings};
use crate::{AttributionFactor, PnlAttribution};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::FIXING_PREFIX;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::{
    HorizonHold, Instrument, MarketDependencies, PricingOptions,
};
use finstack_quant_valuations::metrics::collect_period_cash;
use std::sync::Arc;

/// An attribution window and the market family its instrument observes.
///
/// A contract that resets, averages or exercises inside the window records a
/// market level. That level moves with one market family: the equity spot, the
/// price curve, the FX rate or the interest rate. A reprice that holds the
/// family at its opening state must hold the recorded level too, and a reprice
/// that has moved the family must read the level that was recorded.
#[derive(Clone, Copy)]
pub(crate) struct HorizonWindow<'a> {
    /// Market at the opening date, source of every held level.
    pub(crate) opening: &'a MarketContext,
    closing: &'a MarketContext,
    deps: &'a MarketDependencies,
    /// Opening date.
    pub(crate) as_of_t0: Date,
    /// Closing date every value is taken at.
    pub(crate) as_of_t1: Date,
    /// The closing market is a scenario without closing records, so the levels
    /// it observes stay at the opening in every reprice.
    simulated: bool,
    pre_shock: Option<&'a MarketContext>,
    model: Option<finstack_quant_valuations::pricer::ModelKey>,
    pricing: Option<&'a PricingOptions>,
    observed: MarketRestoreFlags,
}

impl<'a> HorizonWindow<'a> {
    /// Window of an instrument with dependencies `deps`.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument whose observations are held.
    /// * `deps` - Its declared market dependencies.
    /// * `(opening, closing)` - Markets at the two dates.
    /// * `(as_of_t0, as_of_t1)` - Opening and closing dates.
    /// * `simulated` - Whether `closing` is a scenario market that holds no
    ///   record of the levels observed inside the window.
    pub(crate) fn new(
        instrument: &dyn Instrument,
        deps: &'a MarketDependencies,
        (opening, closing): (&'a MarketContext, &'a MarketContext),
        (as_of_t0, as_of_t1): (Date, Date),
        simulated: bool,
    ) -> Self {
        let mut forwards = rate_forwards(deps, opening).peekable();
        let has_rate_forward = forwards.peek().is_some();
        let price_forward = deps.curves.forward_curves.len() > forwards.count();
        let vol_index = deps.volatility_dependencies.iter().any(|vol| {
            opening
                .get_vol_index_curve(vol.vol_surface_id.as_str())
                .is_ok()
        });
        let observed = if instrument.fx_exposure().is_some() && opening.fx().is_some() {
            MarketRestoreFlags::FX
        } else if !deps.market_scalar_ids.is_empty() || price_forward || declares_level_series(deps)
        {
            MarketRestoreFlags::SCALARS
        } else if vol_index {
            MarketRestoreFlags::VOL
        } else if !deps.fx_pairs.is_empty() {
            MarketRestoreFlags::FX
        } else if !deps.curves.inflation_curves.is_empty() {
            MarketRestoreFlags::INFLATION
        } else if has_rate_forward {
            MarketRestoreFlags::FORWARD
        } else {
            MarketRestoreFlags::DISCOUNT
        };
        Self {
            opening,
            closing,
            deps,
            as_of_t0,
            as_of_t1,
            simulated,
            pre_shock: None,
            model: None,
            pricing: None,
            observed,
        }
    }

    /// Window of a repricing request, for `instrument` with dependencies `deps`.
    pub(crate) fn for_request(
        request: &AttributionRequest<'a>,
        instrument: &dyn Instrument,
        deps: &'a MarketDependencies,
    ) -> Self {
        let mut window = Self::new(
            instrument,
            deps,
            (request.market_t0, request.market_t1),
            (request.as_of_t0, request.as_of_t1),
            request.simulated_closing,
        );
        window.pre_shock = request.pre_shock;
        if request.simulated_closing {
            window.model = request.pricing_options.and_then(|options| options.model);
            window.pricing = request.pricing_options;
        }
        window
    }

    /// The actual pre-shock market for a scenario roll. Recorded pairs
    /// prepare an independent frozen opening state at the closing date.
    pub(crate) fn frozen_market(&self, instrument: &dyn Instrument) -> Result<MarketContext> {
        match self.pre_shock {
            Some(state) => Ok(state.clone()),
            None => {
                frozen_market_at_horizon(instrument, self.opening, self.as_of_t0, self.as_of_t1)
            }
        }
    }

    /// This window with held levels read from `opening`.
    pub(crate) fn with_opening<'b>(self, opening: &'b MarketContext) -> HorizonWindow<'b>
    where
        'a: 'b,
    {
        HorizonWindow { opening, ..self }
    }

    /// The observed family when it is a rate, otherwise no family.
    pub(crate) fn observed_rates(&self) -> MarketRestoreFlags {
        if MarketRestoreFlags::RATES.contains(self.observed) {
            self.observed
        } else {
            MarketRestoreFlags::empty()
        }
    }

    fn observed_factor(&self) -> AttributionFactor {
        match self.observed {
            MarketRestoreFlags::SCALARS => AttributionFactor::MarketScalars,
            MarketRestoreFlags::VOL => AttributionFactor::Volatility,
            MarketRestoreFlags::FX => AttributionFactor::Fx,
            MarketRestoreFlags::INFLATION => AttributionFactor::InflationCurves,
            _ => AttributionFactor::RatesCurves,
        }
    }

    /// The instrument as it stands at the closing date, with the inputs of
    /// `opening_families` held at the opening.
    ///
    /// Returns `None` when neither the hold nor its dated record changes it.
    pub(crate) fn closing_state(
        &self,
        instrument: &dyn Instrument,
        opening_families: MarketRestoreFlags,
    ) -> Result<Option<Box<dyn Instrument>>> {
        let held = self.held(instrument, opening_families)?;
        if held.is_some() || self.simulated {
            return Ok(held);
        }
        Ok(instrument.recorded_at(self.as_of_t1))
    }

    fn hold(&self, opening_families: MarketRestoreFlags) -> HorizonHold {
        HorizonHold {
            observations: self.holds_observations(opening_families),
            // An admitted scenario already carries the elected clock on its
            // pre-shock surface. Holding a second quote at the opening expiry
            // would replace that election (and conceal stale clocks).
            volatility: self.pre_shock.is_none()
                && opening_families.contains(MarketRestoreFlags::VOL),
        }
    }

    /// The instrument with the inputs of `opening_families` held at the
    /// opening, or `None` when the window changes nothing it records.
    pub(crate) fn held(
        &self,
        instrument: &dyn Instrument,
        opening_families: MarketRestoreFlags,
    ) -> Result<Option<Box<dyn Instrument>>> {
        let hold = self.hold(opening_families);
        if self.as_of_t1 <= self.as_of_t0 || !(hold.observations || hold.volatility) {
            return Ok(None);
        }
        let restated = if hold.observations {
            instrument.recorded_at(self.as_of_t0)
        } else {
            None
        };
        let base = restated.as_deref().unwrap_or(instrument);
        base.horizon_observed_state(
            self.opening,
            self.as_of_t0,
            self.as_of_t1,
            self.model.unwrap_or_else(|| base.default_model()),
            hold,
        )
    }

    fn holds_observations(&self, opening_families: MarketRestoreFlags) -> bool {
        self.simulated || opening_families.contains(self.observed)
    }

    /// Value `instrument` at the closing date on `market`.
    ///
    /// # Arguments
    ///
    /// * `instrument` - Instrument as it stood at the opening date.
    /// * `market` - Market to price on.
    /// * `opening_families` - Families `market` carries in their opening state.
    ///   The levels and volatility quotes they imply are held with them.
    pub(crate) fn value(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        opening_families: MarketRestoreFlags,
    ) -> Result<Money> {
        let state = self.closing_state(instrument, opening_families)?;
        let instrument = state.as_deref().unwrap_or(instrument);
        if let Some(options) = self.pricing {
            return Ok(crate::price_horizon_endpoint(
                instrument,
                market,
                self.as_of_t1,
                &[],
                options.clone(),
            )?
            .value);
        }
        // An FX fixing series is stored with the scalars. While they are at the
        // opening and the FX rate is not, the rates it fixed are still known.
        if self.observed != MarketRestoreFlags::SCALARS
            && opening_families.contains(MarketRestoreFlags::SCALARS)
            && !self.holds_observations(opening_families)
            && declares_level_series(self.deps)
        {
            let mut market = market.clone();
            self.insert_closing_series(&mut market);
            return instrument.value(&market, self.as_of_t1);
        }
        instrument.value(market, self.as_of_t1)
    }

    fn insert_closing_series(&self, market: &mut MarketContext) {
        for id in &self.deps.series_ids {
            if let Ok(series) = self.closing.get_series(id) {
                market.insert_series_mut(series.clone());
            }
        }
    }

    /// The opening market with every level observed by the closing date.
    ///
    /// Curves and quotes stay at the opening. Fixings, declared series and
    /// published inflation indices come from the closing market.
    fn realized_market(&self) -> MarketContext {
        let mut market = self.opening.clone();
        self.closing.get_rate_fixings().restore(&mut market);
        self.insert_closing_series(&mut market);
        for (_, index) in self.closing.inflation_indices_iter() {
            market.insert_inflation_index_mut(Arc::clone(index));
        }
        market.with_fixings_known_through(self.as_of_t1)
    }

    /// Cash the window paid beyond the opening projection, by factor.
    ///
    /// The rates part is what changes when the rate fixings alone go back to
    /// their opening projections. The rest came from the observed family.
    fn cash_surprise(
        &self,
        instrument: &dyn Instrument,
        projected: Money,
    ) -> Result<Vec<(AttributionFactor, Money)>> {
        if self.simulated || self.as_of_t1 <= self.as_of_t0 {
            return Ok(Vec::new());
        }
        let collect = |market: &MarketContext| {
            collect_period_cash(
                instrument,
                market,
                self.as_of_t0,
                self.as_of_t1,
                projected.currency(),
            )
            .map(|cash| cash.total)
        };
        let mut market = self.realized_market();
        let realized = collect(&market)?;
        let surprise = realized.checked_sub(projected)?;
        if surprise.amount() == 0.0 {
            return Ok(Vec::new());
        }
        let price_fixings = price_fixing_ids(self.deps);
        let reads_rate_fixings = self.deps.series_ids.iter().any(|id| {
            id.starts_with(FIXING_PREFIX)
                && !price_fixings.iter().any(|fixing| fixing.as_str() == id)
        });
        let factor = self.observed_factor();
        if factor == AttributionFactor::RatesCurves || !reads_rate_fixings {
            return Ok(vec![(factor, surprise)]);
        }
        let frozen =
            frozen_market_at_horizon(instrument, self.opening, self.as_of_t0, self.as_of_t1)?;
        restore_rate_fixings(&mut market, &frozen.get_rate_fixings(), &price_fixings);
        let rates = realized.checked_sub(collect(&market)?)?;
        Ok(vec![
            (AttributionFactor::RatesCurves, rates),
            (factor, surprise.checked_sub(rates)?),
        ])
    }
}

/// Add the cash the window paid beyond the opening projection.
///
/// Carry holds the cash projected at the opening, already in `total_pnl`. A
/// coupon that reset inside the window, or an option that settled there, pays
/// what the closing market recorded. The difference belongs to the total, and
/// to the factor that moved the recorded level.
///
/// # Arguments
///
/// * `attribution` - Result whose total and factor buckets are adjusted.
/// * `instrument` - Instrument as it stood at the opening.
/// * `window` - Attribution window, whose closing market holds every level
///   published by the closing date.
/// * `projected` - Period cash already booked in carry and the total.
/// * `books` - Whether the method adds cash to a factor. A part it does not
///   book still enters the total.
///
/// # Errors
///
/// Propagates cash collection and currency errors, including a level the
/// closing market lacks.
pub(crate) fn book_realized_period_cash(
    attribution: &mut PnlAttribution,
    instrument: &dyn Instrument,
    window: &HorizonWindow<'_>,
    projected: Money,
    books: impl Fn(&AttributionFactor) -> bool,
) -> Result<()> {
    for (factor, amount) in window.cash_surprise(instrument, projected)? {
        if amount.amount() == 0.0 {
            continue;
        }
        attribution.total_pnl = attribution.total_pnl.checked_add(amount)?;
        let booked = books(&factor);
        if booked {
            let bucket = attribution.factor_pnl_mut(&factor);
            *bucket = bucket.checked_add(amount)?;
        }
        attribution.meta.notes.push(format!(
            "Period cash is {amount} from the opening projection {projected} because of \
             {factor:?} observations inside the window; the difference {}",
            if booked {
                "is booked to that factor"
            } else {
                "is in the total only"
            }
        ));
    }
    Ok(())
}
