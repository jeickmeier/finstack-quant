use super::{ExercisePolicy, LsmcResult, LsmcSettings, types::reserve};
use crate::types::OptionMarketParams;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};

/// A unit cash-settled GBM option on exact contractual exercise dates.
#[derive(Debug, Clone)]
pub struct LsmcPricer {
    pub(super) settings: LsmcSettings,
    pub(super) capture: Option<crate::capture::PathRequest>,
    pub(super) grid: TimeGrid,
    pub(super) dates: Vec<usize>,
}

impl LsmcPricer {
    /// Exercise at every positive knot, and optionally at inception.
    ///
    /// # Arguments
    ///
    /// * `settings` - Explicit exercise grid, currency, simulation counts and fit controls.
    ///   Each stage admits at most 64 million retained spot values, with a
    ///   512 million byte ceiling on the live workspace including regression.
    pub fn new(settings: LsmcSettings) -> Result<Self> {
        settings.validate()?;
        let steps = settings.time_grid.get_num_steps();
        let mut dates = reserve(steps + 1)?;
        dates.extend(usize::from(!settings.exercise_at_start)..=steps);
        Self::with_exercise_dates(settings, dates)
    }

    /// Price a Bermudan schedule on an explicitly selected subset of the simulation grid.
    ///
    /// # Arguments
    ///
    /// * `settings` - GBM grid, inception eligibility, currency and numerical controls.
    /// * `dates` - Strictly increasing exact grid indices including maturity.
    ///   Include zero exactly when inception exercise is enabled.
    pub fn with_exercise_dates(settings: LsmcSettings, dates: Vec<usize>) -> Result<Self> {
        settings.validate()?;
        if dates.last() != Some(&settings.time_grid.get_num_steps())
            || dates.windows(2).any(|w| w[0] >= w[1])
            || (dates.first() == Some(&0)) != settings.exercise_at_start
        {
            return Err(Error::Validation("LSMC exercise dates must be strictly increasing, match origin eligibility and include maturity".into()));
        }
        settings.check_workspace(dates.len() - 1 - usize::from(settings.exercise_at_start))?;
        let grid = settings.time_grid.build()?;
        Ok(Self {
            settings,
            capture: None,
            grid,
            dates,
        })
    }

    /// Retain selected physical paths from each valuation.
    ///
    /// # Arguments
    ///
    /// * `request` - Selection and payload settings, independent of the pricing seed.
    #[must_use]
    pub fn with_capture(mut self, request: crate::capture::PathRequest) -> Self {
        self.capture = Some(request);
        self
    }

    /// Borrow the immutable training, pricing and regression controls.
    pub fn settings(&self) -> &LsmcSettings {
        &self.settings
    }

    /// Train one immutable exercise policy for replay on disjoint pricing groups.
    ///
    /// # Arguments
    ///
    /// * `market` - Unit call or put with positive spot and strike, continuous
    ///   decimal rate and yield, nonnegative annual volatility and grid expiry in years.
    pub fn fit_exercise_policy(&self, market: &OptionMarketParams) -> Result<ExercisePolicy<'_>> {
        ExercisePolicy::train(self, market)
    }

    /// Train and value the policy using the next disjoint Philox group range.
    ///
    /// # Arguments
    ///
    /// * `market` - Flat GBM market in the configured currency. Expiry in
    ///   years must equal the final grid time. Literal zero volatility is deterministic.
    pub fn price_american(&self, market: &OptionMarketParams) -> Result<LsmcResult> {
        let policy = self.fit_exercise_policy(market)?;
        policy.price(policy.training_groups as u64)
    }

    /// Evaluate the trained policy on a specified disjoint range of pricing streams.
    ///
    /// Only the value conditional on this fixed policy is estimated without
    /// in-sample bias. It can be below the optimal Bermudan value.
    ///
    /// # Arguments
    ///
    /// * `market` - Flat GBM option with positive spot and strike, decimal
    ///   rates and volatility, and expiry in model years matching the grid.
    /// * `pricing_start` - First pricing stream ID under the configured seed.
    ///   The pricing range must fit in u64 and exclude every training group.
    pub fn price_american_unbiased(
        &self,
        market: &OptionMarketParams,
        pricing_start: u64,
    ) -> Result<LsmcResult> {
        self.validate_interval(market, pricing_start)?;
        self.fit_exercise_policy(market)?.price(pricing_start)
    }

    pub(super) fn training_groups(&self, market: &OptionMarketParams) -> usize {
        if market.volatility == 0. || self.dates.len() == 1 {
            0
        } else {
            self.settings.training_paths
        }
    }

    pub(super) fn validate_interval(&self, market: &OptionMarketParams, start: u64) -> Result<()> {
        if start < self.training_groups(market) as u64
            || start
                .checked_add(self.settings.num_paths as u64 - 1)
                .is_none()
        {
            return Err(Error::Validation(
                "LSMC pricing_start must specify a disjoint non-overflowing pricing interval"
                    .into(),
            ));
        }
        Ok(())
    }
}
