//! Geometric Brownian Motion with discrete dividends.
//!
//! Extends the standard GBM process to handle discrete dividend payments,
//! which are critical for pricing equity derivatives (especially American options
//! near ex-dividend dates).
//!
//! # Dividend Types
//!
//! - **Cash Dividends**: Fixed dollar amount per share
//! - **Proportional Dividends**: Percentage of spot price
//!
//! # Implementation
//!
//! At ex-dividend times, the spot price jumps down by the dividend amount:
//! - Cash: S → S - min(S, ex-value)
//! - Proportional: S → S * (1 - d)
//!
//! Between dividends, evolution follows standard GBM.

use super::super::paths::ProcessParams;
use super::super::traits::StochasticProcess;
use super::gbm::GbmParams;
use crate::monte_carlo::traits::ProcessMetadata;

/// Dividend payment specification.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Dividend {
    /// Cash dividend: requested ex-value per share in spot quote units.
    Cash(f64),
    /// Proportional dividend: percentage of spot (e.g., 0.02 for 2%)
    Proportional(f64),
}

impl Dividend {
    /// Evaluate a capped drop and the post-ex quote together.
    ///
    /// # Arguments
    ///
    /// * `spot` - Nonnegative finite pre-ex price in the cash claim unit.
    pub fn jump(&self, spot: f64) -> finstack_quant_core::Result<(f64, f64)> {
        use finstack_quant_core::Error;
        if !spot.is_finite() || spot < 0. {
            return Err(Error::Validation("invalid pre-ex spot".into()));
        }
        match *self {
            Self::Cash(value) if value.is_finite() && value >= 0. => {
                let drop = value.min(spot);
                Ok((drop, spot - drop))
            }
            Self::Proportional(p) if (0.0..=1.0).contains(&p) => {
                let after = (-p).mul_add(spot, spot);
                if after == 0. && p < 1. && spot > 0. {
                    return Err(Error::Validation("positive post-ex spot underflow".into()));
                }
                Ok((spot * p, after))
            }
            _ => Err(Error::Validation(
                "invalid ex-value or proportional fraction".into(),
            )),
        }
    }
}

/// GBM process with discrete dividends.
#[derive(Debug, Clone)]
pub struct GbmWithDividends {
    /// Base GBM parameters (note: q should typically be 0 since dividends are explicit)
    params: GbmParams,
    /// Dividend schedule: (time, dividend)
    /// Must be sorted by time in ascending order
    dividends: Vec<(f64, Dividend)>,
    source: Option<std::sync::Arc<finstack_quant_core::market_data::dividends::DividendSchedule>>,
}

/// Supplied share, curve currency and time basis for a qualified ordinary cash schedule.
/// The caller owns snapshot selection, ex-phase entitlement and event eligibility.
#[derive(Debug, Clone)]
pub struct CashDividendBasis<'a> {
    /// Security identifier in the source schedule.
    pub underlying: &'a str,
    /// Per-share quote basis matching the initial spot.
    pub share_basis: &'a str,
    /// Common spot, distribution and discount currency certified by the caller.
    pub currency: finstack_quant_core::currency::Currency,
    /// Valuation date after any same-day ex events.
    pub as_of: finstack_quant_core::dates::Date,
    /// Last eligible ex date, inclusive.
    pub horizon: finstack_quant_core::dates::Date,
    /// Model-year convention for ex times, requiring no additional context.
    pub clock: finstack_quant_core::dates::DayCount,
}

impl GbmWithDividends {
    /// Prepare capped jumps for qualified ordinary cash distributions.
    /// Retains the original schedule, including past and out-of-horizon events.
    ///
    /// # Arguments
    ///
    /// * `params` - Flat full-spot dynamics excluding discrete yield from carry.
    /// * `basis` - Exact security, share, currency, horizon and model clock.
    /// * `schedule` - Owner-qualified source snapshot in gross cash per share.
    /// * `discount` - Same-currency deterministic curve, queried from ex to pay date.
    pub fn from_cash_schedule(
        params: GbmParams,
        basis: CashDividendBasis<'_>,
        schedule: std::sync::Arc<finstack_quant_core::market_data::dividends::DividendSchedule>,
        discount: &dyn finstack_quant_core::market_data::traits::Discounting,
    ) -> finstack_quant_core::Result<Self> {
        use finstack_quant_core::{Error, money::Money};
        if schedule.get_underlying().as_str() != basis.underlying
            || schedule.get_share_basis() != basis.share_basis
            || schedule.get_currency() != basis.currency
            || basis.as_of > basis.horizon
        {
            return Err(Error::Validation(
                "dividend basis or horizon mismatch".into(),
            ));
        }
        let mut events = Vec::new();
        for group in schedule
            .get_events()
            .chunk_by(|a, b| a.get_ex_date() == b.get_ex_date())
        {
            let ex = group[0].get_ex_date();
            if ex <= basis.as_of || ex > basis.horizon {
                continue;
            }
            let t = basis
                .clock
                .year_fraction(basis.as_of, ex, Default::default())?;
            let mut claim = Money::zero(basis.currency);
            for event in group {
                let cash = event.get_amount();
                if event.get_pay_date() < ex {
                    return Err(Error::Validation(format!(
                        "unsupported payment before ex for {}",
                        event.get_event_id()
                    )));
                }
                let factor = discount.df_between_dates(ex, event.get_pay_date())?;
                if !(factor.is_finite() && factor > 0.)
                    || (ex == event.get_pay_date() && !factor.eq(&1.))
                {
                    return Err(Error::Validation("invalid ex-to-payment discount".into()));
                }
                let amount = cash.checked_mul_f64(factor)?;
                if cash.amount() > 0. && amount.amount() == 0. {
                    return Err(Error::Validation(
                        "positive dividend ex-value underflow".into(),
                    ));
                }
                claim = claim.checked_add(amount)?;
            }
            events.push((t, Dividend::Cash(claim.amount())));
        }
        let mut process = Self::new(params, events)?;
        process.source = Some(schedule);
        Ok(process)
    }

    /// Original event IDs, amounts and dates for dated inputs, absent on numeric paths.
    pub fn get_source(
        &self,
    ) -> Option<&finstack_quant_core::market_data::dividends::DividendSchedule> {
        self.source.as_deref()
    }
}

impl GbmWithDividends {
    /// Create a new GBM process with discrete dividends.
    ///
    /// # Arguments
    ///
    /// * `params` - Base GBM parameters (set q=0 if all dividends are discrete)
    /// * `dividends` - Distinct positive ex-dividend times in model years,
    ///   paired with cash amounts in spot units or proportional decimal
    ///   fractions in `[0,1]`. The schedule must be strictly increasing.
    ///
    /// # Errors
    ///
    /// Returns an error if any dividend time is non-finite or non-positive, any
    /// cash dividend is non-finite or negative, any proportional dividend is
    /// outside `[0, 1]`, or two dividends share the same time or arrive out of order.
    pub fn new(
        params: GbmParams,
        dividends: Vec<(f64, Dividend)>,
    ) -> finstack_quant_core::Result<Self> {
        for (i, (t, div)) in dividends.iter().enumerate() {
            if !t.is_finite() || *t <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Dividend time at index {i} must be finite and strictly positive, got {t}"
                )));
            }
            match div {
                Dividend::Cash(amount) => {
                    if !amount.is_finite() || *amount < 0.0 {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "Cash dividend at index {i} must be finite and non-negative, got {amount}"
                        )));
                    }
                }
                Dividend::Proportional(pct) => {
                    if !pct.is_finite() || !(0.0..=1.0).contains(pct) {
                        return Err(finstack_quant_core::Error::Validation(format!(
                            "Proportional dividend at index {i} must be in [0, 1], got {pct}"
                        )));
                    }
                }
            }
        }

        // Validate strictly increasing order
        for i in 1..dividends.len() {
            if dividends[i].0 <= dividends[i - 1].0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Dividend times must be strictly increasing; \
                     dividend[{}].time = {} <= dividend[{}].time = {}",
                    i,
                    dividends[i].0,
                    i - 1,
                    dividends[i - 1].0
                )));
            }
        }

        Ok(Self {
            params,
            dividends,
            source: None,
        })
    }

    /// Get the base GBM parameters.
    pub fn params(&self) -> &GbmParams {
        &self.params
    }

    /// Get the dividend schedule.
    pub fn dividends(&self) -> &[(f64, Dividend)] {
        &self.dividends
    }

    /// Find dividends that occur in the time interval (t, t+dt].
    ///
    /// Compare offsets for standalone steps so a dividend exactly at the
    /// supplied duration is included without moving a later event forward.
    ///
    /// # Arguments
    ///
    /// * `t` - Open left endpoint in years from valuation.
    /// * `dt` - Positive interval length in the same model years.
    /// * `end` - Right endpoint on the caller's grid, used in place of `t + dt`.
    pub(crate) fn interval_events(&self, t: f64, dt: f64, end: Option<f64>) -> &[(f64, Dividend)] {
        let start = self.dividends.partition_point(|(date, _)| *date <= t);
        let remaining = &self.dividends[start..];
        let count = remaining.partition_point(|(date, _)| match end {
            Some(boundary) => *date <= boundary,
            None => *date - t <= dt,
        });
        &remaining[..count]
    }
}

impl StochasticProcess for GbmWithDividends {
    fn populate_path_state(
        &self,
        x: &[f64],
        state: &mut crate::monte_carlo::traits::PathState,
    ) -> finstack_quant_core::Result<()> {
        use crate::monte_carlo::traits::StateKey;
        state.set(StateKey::Spot, x[0]);
        Ok(())
    }
    fn validate_initial_domain(&self, initial_state: &[f64]) -> finstack_quant_core::Result<()> {
        super::validate_initial_spots(initial_state)
    }

    fn dim(&self) -> usize {
        1
    }

    fn num_factors(&self) -> usize {
        1
    }

    fn validate_time_grid(
        &self,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) -> finstack_quant_core::Result<()> {
        for (date, _) in &self.dividends {
            if grid
                .get_times()
                .binary_search_by(|t| t.total_cmp(date))
                .is_err()
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "missing exact dividend knot {date}"
                )));
            }
        }
        Ok(())
    }

    fn drift(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        if x[0] < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "dividend spot must be nonnegative".into(),
            ));
        }
        // Drift is same as standard GBM between dividend dates
        // μ(S) = (r - q) S
        out[0] = super::scaled_difference(self.params.r, self.params.q, x[0])?;
        Ok(())
    }

    fn diffusion(&self, t: f64, x: &[f64], out: &mut [f64]) -> finstack_quant_core::Result<()> {
        super::validate_query(self.dim(), t, x, out)?;
        if x[0] < 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "dividend spot must be nonnegative".into(),
            ));
        }
        // Diffusion is same as standard GBM
        // σ(S) = σ S
        out[0] = super::scaled_difference(self.params.sigma, 0.0, x[0])?;
        Ok(())
    }

    /// Only [`ExactGbmWithDividends`](crate::monte_carlo::discretization::exact_gbm_dividends::ExactGbmWithDividends)
    /// applies the discrete dividend jumps; any generic scheme would silently
    /// simulate plain GBM and bias the spot high by the PV of the dividend
    /// stream.
    fn dedicated_scheme(&self) -> Option<&'static str> {
        Some("exact_gbm_with_dividends")
    }
}

impl ProcessMetadata for GbmWithDividends {
    fn metadata(&self) -> ProcessParams {
        let mut params = ProcessParams::new("GBMWithDividends");
        params.add_param("r", self.params.r);
        params.add_param("q", self.params.q);
        params.add_param("sigma", self.params.sigma);
        for (i, (time, event)) in self.dividends.iter().enumerate() {
            params.add_param(format!("ex_time_{i}"), *time);
            match event {
                Dividend::Cash(v) => params.add_param(format!("cash_ex_value_{i}"), *v),
                Dividend::Proportional(p) => params.add_param(format!("proportional_{i}"), *p),
            }
        }
        params.with_factors(vec!["spot".to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::traits::StochasticProcess;

    #[test]
    fn test_num_factors_one_per_gbm_subinterval_budget() {
        let empty = GbmWithDividends::new(GbmParams::new(0.05, 0.0, 0.2).unwrap(), vec![]).unwrap();
        assert_eq!(empty.num_factors(), 1);

        let one_div = GbmWithDividends::new(
            GbmParams::new(0.05, 0.0, 0.2).unwrap(),
            vec![(0.5, Dividend::Cash(1.0))],
        )
        .unwrap();
        assert_eq!(one_div.num_factors(), 1);

        let two_div = GbmWithDividends::new(
            GbmParams::new(0.05, 0.0, 0.2).unwrap(),
            vec![(0.25, Dividend::Cash(0.5)), (0.75, Dividend::Cash(0.5))],
        )
        .unwrap();
        assert_eq!(two_div.num_factors(), 1);
    }

    #[test]
    fn test_cash_dividend() {
        let div = Dividend::Cash(1.0);
        assert_eq!(div.jump(100.).unwrap(), (1., 99.));
        assert_eq!(div.jump(50.).unwrap(), (1., 49.));
        let fraction = Dividend::Proportional(0.02);
        assert_eq!(fraction.jump(100.).unwrap(), (2., 98.));
        assert_eq!(fraction.jump(50.).unwrap(), (1., 49.));
        assert_eq!(Dividend::Cash(150.).jump(100.).unwrap(), (100., 0.));
        assert!(Dividend::Proportional(1.5).jump(100.).is_err());
        assert!(
            Dividend::Proportional(0.75)
                .jump(f64::from_bits(1))
                .is_err()
        );
    }

    #[test]
    fn test_gbm_with_dividends_creation() {
        let dividends = vec![(0.25, Dividend::Cash(0.50)), (0.50, Dividend::Cash(0.50))];

        let gbm_div =
            GbmWithDividends::new(GbmParams::new(0.05, 0.0, 0.2).unwrap(), dividends).unwrap();

        assert_eq!(gbm_div.dividends().len(), 2);
        assert_eq!(gbm_div.dim(), 1);
    }

    #[test]
    fn interval_events_open_left_and_closed_right() {
        let dividends = vec![
            (0.25, Dividend::Cash(0.50)),
            (0.50, Dividend::Cash(0.75)),
            (0.75, Dividend::Cash(1.00)),
        ];

        let gbm_div =
            GbmWithDividends::new(GbmParams::new(0.05, 0.0, 0.2).unwrap(), dividends).unwrap();

        // Interval (0.2, 0.6] should capture dividends at 0.25 and 0.50
        let divs = gbm_div.interval_events(0.2, 0.4, None);
        assert_eq!(divs.len(), 2);
        assert_eq!(divs[0].0, 0.25);
        assert_eq!(divs[1].0, 0.50);

        // Interval (0.5, 0.8] should capture dividend at 0.75
        let divs = gbm_div.interval_events(0.5, 0.3, None);
        assert_eq!(divs.len(), 1);
        assert_eq!(divs[0].0, 0.75);

        // Interval (0.8, 1.0] should be empty
        let divs = gbm_div.interval_events(0.8, 0.2, None);
        assert_eq!(divs.len(), 0);
    }

    #[test]
    fn test_dividend_sorting() {
        // Provide unsorted dividends
        let dividends = vec![
            (0.75, Dividend::Cash(1.0)),
            (0.25, Dividend::Cash(0.5)),
            (0.50, Dividend::Cash(0.75)),
        ];

        assert!(GbmWithDividends::new(GbmParams::new(0.05, 0., 0.2).unwrap(), dividends).is_err());
    }

    #[test]
    fn test_duplicate_dividend_times_returns_error() {
        let dividends = vec![
            (0.25, Dividend::Cash(0.5)),
            (0.25, Dividend::Cash(0.5)), // Duplicate time
        ];

        let result = GbmWithDividends::new(GbmParams::new(0.05, 0.0, 0.2).unwrap(), dividends);
        assert!(result.is_err());
        let msg = result.err().unwrap().to_string();
        assert!(msg.contains("strictly increasing"));
    }

    #[test]
    fn test_non_finite_dividend_time_returns_error() {
        let dividends = vec![(f64::NAN, Dividend::Cash(0.5))];
        let result = GbmWithDividends::new(GbmParams::new(0.05, 0.0, 0.2).unwrap(), dividends);
        assert!(result.is_err());
    }

    #[test]
    fn reject_zero_time_dividend_excluded_by_every_interval() {
        let params = GbmParams::new(0.0, 0.0, 0.0).unwrap();
        assert!(GbmWithDividends::new(params, vec![(0.0, Dividend::Cash(1.0))]).is_err());
    }
    #[test]
    fn capped_cash_depletion_and_forward_match_truncated_lognormal_law() {
        use crate::monte_carlo::simulate::{
            PathSimulationSpec, ProcessSpec, SchemeSpec, TimeGridSpec, simulate_paths,
        };
        let paths = simulate_paths(&PathSimulationSpec {
            process: ProcessSpec::GbmWithDividends {
                params: GbmParams::new(0., 0., 0.2).unwrap(),
                dividends: vec![(1., Dividend::Cash(100.))],
            },
            initial_state: vec![100.],
            scheme: SchemeSpec::Exact,
            time_grid: TimeGridSpec::Uniform {
                expiry: 1.,
                num_steps: 1,
            },
            num_paths: 100_000,
            seed: 103,
            antithetic: false,
            use_parallel: false,
        })
        .unwrap();
        let terminal = paths.terminal_values(0).unwrap().unwrap();
        // MC-06, independent atom 0.53982784 and first moment 7.96556746.
        // Fixed counts and spot-unit bounds cover five sampling errors.
        let depleted = terminal.iter().filter(|s| **s == 0.).count();
        assert!((53190..=54776).contains(&depleted));
        let mean = finstack_quant_core::math::stats::mean(&terminal)
            .unwrap()
            .unwrap();
        assert!((mean - 7.96556746).abs() < 0.21);
    }

    #[test]
    fn delayed_cash_is_valued_before_grouping_and_capping() {
        use finstack_quant_core::{
            currency::Currency,
            dates::DayCount,
            market_data::{
                dividends::{DividendEvent, DividendSchedule},
                term_structures::DiscountCurve,
            },
            money::Money,
        };
        use time::macros::date;
        let as_of = date!(2025 - 01 - 01);
        let ex = date!(2026 - 01 - 01);
        let schedule = DividendSchedule::new(
            "DIV",
            "ABC",
            "share",
            Currency::USD,
            vec![
                DividendEvent::new(
                    "A",
                    ex,
                    date!(2027 - 01 - 01),
                    Money::new(3., Currency::USD).unwrap(),
                )
                .unwrap(),
                DividendEvent::new(
                    "B",
                    ex,
                    date!(2028 - 01 - 01),
                    Money::new(2., Currency::USD).unwrap(),
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let discount = DiscountCurve::builder("USD")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0., 1.), (1., 0.98), (2., 0.95), (3., 0.91)])
            .build()
            .unwrap();
        let basis = CashDividendBasis {
            underlying: "ABC",
            share_basis: "share",
            currency: Currency::USD,
            as_of,
            horizon: ex,
            clock: DayCount::Act365F,
        };
        let process = GbmWithDividends::from_cash_schedule(
            GbmParams::new(0., 0., 0.).unwrap(),
            basis,
            schedule.into(),
            &discount,
        )
        .unwrap();
        assert_eq!(process.get_source().unwrap().get_events().len(), 2);
        assert_eq!(process.dividends().len(), 1);
        let (t, jump) = &process.dividends()[0];
        assert_eq!(*t, 1.);
        // MC-06 worked example: ex-value 467/98, surviving quote 121/98.
        assert_eq!(jump.jump(4.).unwrap(), (4., 0.));
        let (drop, post) = jump.jump(6.).unwrap();
        assert!((drop - 4.76530612244898).abs() < 1e-14);
        assert!((post - 1.2346938775510203).abs() < 1e-14);
    }
}
