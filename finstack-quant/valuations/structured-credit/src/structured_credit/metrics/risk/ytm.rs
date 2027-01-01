//! YTM (Yield to Maturity) calculator for structured credit.

use crate::structured_credit::types::constants::YTM_SOLVER_TOLERANCE;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use serde::{Deserialize, Serialize};

/// Explicit nominal periodic yield inversion configuration (Record 20 items 6–7).
///
/// Requires an explicit positive integer compounding frequency `m`, day-count
/// convention, finite yield search bracket `(bracket_low, bracket_high)` with
/// `bracket_low > -m`, positive coordinate tolerance, and positive iteration
/// budget. No implicit frequency, 5% guess, or hidden bracket widening is used.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct YieldSolveConfig {
    /// Positive integer nominal compounding periods per year (`m`, e.g. `2`, `4`, `12`).
    pub frequency: u32,
    /// Day-count convention for settlement-relative elapsed time `t`.
    pub day_count: DayCount,
    /// Lower bound of the finite annual decimal yield bracket (must exceed `-frequency`).
    pub bracket_low: f64,
    /// Upper bound of the finite annual decimal yield bracket (must exceed `bracket_low`).
    pub bracket_high: f64,
    /// Positive coordinate tolerance on the annual decimal yield root.
    pub tolerance: f64,
    /// Maximum Brent solver iterations.
    pub max_iterations: usize,
}

impl YieldSolveConfig {
    /// Construct a validated yield solver configuration for an explicit
    /// nominal frequency and day-count convention with an explicit finite bracket.
    ///
    /// # Arguments
    ///
    /// * `frequency` - Positive integer nominal compounding periods per year (`m`).
    /// * `day_count` - Day-count convention measuring settlement-relative time `t`.
    /// * `bracket_low` - Lower annual decimal yield bound (must exceed `-frequency`).
    /// * `bracket_high` - Upper annual decimal yield bound (must exceed `bracket_low`).
    /// * `tolerance` - Positive root tolerance in annual decimal yield units.
    /// * `max_iterations` - Positive maximum Brent solver iteration count.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when any parameter violates its domain.
    pub fn new(
        frequency: u32,
        day_count: DayCount,
        bracket_low: f64,
        bracket_high: f64,
        tolerance: f64,
        max_iterations: usize,
    ) -> Result<Self> {
        let cfg = Self {
            frequency,
            day_count,
            bracket_low,
            bracket_high,
            tolerance,
            max_iterations,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    /// Construct a standard validated configuration for an explicit note
    /// compounding frequency and day count on the explicit finite bracket
    /// `[-(m * (1 - 1e-4)), 10.0]`.
    ///
    /// # Arguments
    ///
    /// * `frequency` - Positive integer nominal compounding periods per year (`m`).
    /// * `day_count` - Day-count convention measuring settlement-relative time `t`.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `frequency == 0`.
    pub fn standard(frequency: u32, day_count: DayCount) -> Result<Self> {
        if frequency == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "structured-credit yield requires positive integer frequency".into(),
            ));
        }
        let m = f64::from(frequency);
        Self::new(
            frequency,
            day_count,
            -(m * (1.0 - 1e-4)),
            10.0,
            YTM_SOLVER_TOLERANCE,
            100,
        )
    }

    /// Validate all fields of this yield solver configuration.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` if frequency is zero, bracket bounds are
    /// non-finite or inverted, `bracket_low <= -frequency`, tolerance is not
    /// positive, or `max_iterations == 0`.
    pub fn validate(&self) -> Result<()> {
        if self.frequency == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "structured-credit yield requires positive integer frequency".into(),
            ));
        }
        let m = f64::from(self.frequency);
        if !self.bracket_low.is_finite()
            || !self.bracket_high.is_finite()
            || self.bracket_low <= -m
            || self.bracket_low >= self.bracket_high
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "structured-credit yield bracket [{}, {}] must be finite with -{} < low < high",
                self.bracket_low, self.bracket_high, self.frequency
            )));
        }
        if !self.tolerance.is_finite() || self.tolerance <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "structured-credit yield tolerance must be finite and positive, got {}",
                self.tolerance
            )));
        }
        if self.max_iterations == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "structured-credit yield max_iterations must be positive".into(),
            ));
        }
        Ok(())
    }
}

/// Calculates YTM (Yield to Maturity) for structured credit.
///
/// Requires an explicit tranche scope (so nominal compounding frequency `m` and
/// day count are explicitly authored on the note) and an explicit external
/// quote target (`quoted_clean_price_pct` or `quoted_dirty_price_currency`).
pub(crate) struct YtmCalculator;

impl YtmCalculator {
    fn tranche_config(
        context: &MetricContext,
        deal: &crate::structured_credit::StructuredCredit,
    ) -> Result<YieldSolveConfig> {
        let tranche = context
            .ext::<crate::structured_credit::TrancheCashflows>()
            .and_then(|flows| {
                deal.tranches
                    .tranches
                    .iter()
                    .find(|t| t.id.as_str() == flows.tranche_id)
            })
            .or_else(|| (deal.tranches.tranches.len() == 1).then(|| &deal.tranches.tranches[0]))
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "structured-credit YTM requires an explicit tranche in scope to define \
                     nominal compounding frequency and day count (no deal-level annual default)"
                        .into(),
                )
            })?;
        let frequency = explicit_note_frequency(tranche)?;
        YieldSolveConfig::standard(frequency, tranche.day_count)
    }
}

impl MetricCalculator for YtmCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let quote = super::super::quote::SettlementQuote::from_context(context)?;
        let deal = super::super::metric_deal(context)?;
        let target_value = quote.external_target(deal)?.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "structured-credit YTM requires an explicit quoted_clean_price_pct or \
                 quoted_dirty_price_currency (no implicit model-price fallback)"
                    .into(),
            )
        })?;
        let config = Self::tranche_config(context, deal)?;
        let entitled = quote.entitled_flows(deal, context.require_cashflows()?);
        solve_yield(&entitled, quote.settlement, target_value, &config)
    }

    fn dependencies(&self) -> &[MetricId] {
        &[]
    }
}

/// Extract an explicit integer compounding frequency `m` dividing 12 months
/// from a tranche's payment tenor, returning an error if the tenor does not
/// identify a valid integer nominal frequency.
pub(crate) fn explicit_note_frequency(tranche: &crate::structured_credit::Tranche) -> Result<u32> {
    let months = tranche.frequency.months().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "tranche '{}' payment frequency must specify whole months for nominal periodic yield",
            tranche.id
        ))
    })?;
    if months == 0 || !12_u32.is_multiple_of(months) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "tranche '{}' payment frequency ({months} months) does not define an integer \
             annual compounding frequency",
            tranche.id
        )));
    }
    Ok(12 / months)
}

/// Solve nominal periodic yield `y > -m` on the entitled buyer cashflow strip
/// using `exp(-m * t * ln(1 + y/m))` and checked Brent within an explicit
/// finite bracket (no guess, no hidden widening, checked native-currency
/// residual gate).
///
/// Entitled same-day settlement cash (`date == settlement`) receives factor
/// `1.0` (`t = 0`). Flows strictly before `settlement` are ignored.
///
/// # Arguments
///
/// * `flows` - Dated entitled buyer cashflows in one currency.
/// * `settlement` - Buyer settlement date and origin for elapsed time `t`.
/// * `target_value` - Positive dirty settlement target in native currency.
/// * `config` - Explicit frequency, day count, finite bracket, tolerance, and
///   iteration budget.
///
/// # Errors
///
/// Returns `Error::Validation` when `config` is invalid, `target_value` is not
/// strictly above immediate settlement cash, any exposed cashflow is negative,
/// no positive future cashflow exists, the root is not bracketed in
/// `[bracket_low, bracket_high]`, or the post-solve native-currency residual
/// exceeds tolerance.
pub fn solve_yield(
    flows: &[(Date, Money)],
    settlement: Date,
    target_value: f64,
    config: &YieldSolveConfig,
) -> Result<f64> {
    config.validate()?;
    if !target_value.is_finite() || target_value <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "structured-credit yield requires a finite positive dirty settlement target".into(),
        ));
    }

    let mut immediate_cash = 0.0_f64;
    let mut exposed: Vec<(f64, f64)> = Vec::new();
    for &(date, amount) in flows {
        if date < settlement {
            continue;
        }
        let amt = amount.amount();
        if !amt.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "structured-credit yield cashflows must be finite".into(),
            ));
        }
        if date == settlement {
            immediate_cash += amt;
        } else {
            let t = config
                .day_count
                .year_fraction(settlement, date, DayCountContext::default())?;
            if t <= 0.0 {
                immediate_cash += amt;
            } else {
                if amt < 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "structured-credit yield inversion requires nonnegative exposed future cashflows".into(),
                    ));
                }
                exposed.push((t, amt));
            }
        }
    }

    let has_positive_exposed = exposed.iter().any(|&(_, amt)| amt > 0.0);
    if !has_positive_exposed {
        return Err(finstack_quant_core::Error::Validation(
            "structured-credit yield requires at least one positive cashflow after settlement"
                .into(),
        ));
    }
    if target_value <= immediate_cash {
        return Err(finstack_quant_core::Error::Validation(format!(
            "structured-credit yield target ({target_value}) must exceed immediate \
             settlement cash ({immediate_cash})"
        )));
    }

    let m = f64::from(config.frequency);
    let objective = |y: f64| -> Result<f64> {
        let ratio = y / m;
        if !ratio.is_finite() || ratio <= -1.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "structured-credit yield compounding base 1 + y/m must be positive, got {}",
                1.0 + ratio
            )));
        }
        let log_base = ratio.ln_1p();
        let mut pv = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        pv.add(immediate_cash)?;
        for &(t, amt) in &exposed {
            let df = (-m * t * log_base).exp();
            if !df.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "structured-credit yield discount factor overflowed".into(),
                ));
            }
            let term = amt * df;
            if !term.is_finite() {
                return Err(finstack_quant_core::Error::Validation(
                    "structured-credit yield discounted cashflow overflowed".into(),
                ));
            }
            pv.add(term)?;
        }
        Ok(pv.get_total()? - target_value)
    };

    // Every exposed cashflow is nonnegative (`amt >= 0`, `t > 0`), so PV(y) is
    // strictly decreasing on `(-m, +inf)`. On long-dated tranches (e.g. 30y/40y
    // monthly RMBS under `YieldSolveConfig::standard`), `config.bracket_low`
    // near `-m` makes `exp(-m * t_max * ln(1 + y/m))` overflow `f64`. Tighten
    // only the lower endpoint inside `[bracket_low, bracket_high]` to an
    // overflow-free floor `y_safe` where `PV(y_safe) >= target_value`, never
    // widening the caller's bracket.
    let mut t_max = 0.0_f64;
    let mut total_pos_amt = 0.0_f64;
    for &(t, amt) in &exposed {
        if amt > 0.0 {
            t_max = t_max.max(t);
            total_pos_amt += amt;
        }
    }
    if !total_pos_amt.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "structured-credit yield total future cashflows overflowed".into(),
        ));
    }
    const SAFE_LOG_PV: f64 = 300.0;
    let safe_log_df = (SAFE_LOG_PV - total_pos_amt.max(1.0).ln()).clamp(1.0, SAFE_LOG_PV);
    let y_safe = m * (-safe_log_df / (m * t_max)).exp_m1();
    let effective_low = if y_safe.is_finite()
        && y_safe > config.bracket_low
        && y_safe < config.bracket_high
        && objective(y_safe).is_ok_and(|val| val >= 0.0)
    {
        y_safe
    } else {
        config.bracket_low
    };

    let solver = BrentSolver::new(config.tolerance, config.max_iterations)?;
    let y = solver.solve_in_bracket(objective, effective_low, config.bracket_high)?;
    let residual = objective(y)?;
    let residual_tol = (target_value.abs() * 1e-6).max(1e-6);
    if !residual.is_finite() || residual.abs() > residual_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "structured-credit yield native-currency residual {residual} exceeds tolerance {residual_tol}"
        )));
    }
    Ok(y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    /// Record 20 Independent Check #3:
    /// Dirty target 95, settlement cash 4 and cash 100 at 1.5 quote years
    /// (547.5 days -> 548/365 or exact Act365F = 547.5; using 30/360 = exact 1.5y)
    /// give 6.3371% quarterly or 6.4892% annual nominal YTM.
    #[test]
    fn solve_yield_matches_record_20_independent_check() {
        let settlement = date!(2025 - 01 - 01);
        let pay_date = date!(2026 - 07 - 01); // exact 1.5 years on Thirty360
        let flows = vec![
            (settlement, Money::from((4_i64, Currency::USD))),
            (pay_date, Money::from((100_i64, Currency::USD))),
        ];

        let cfg_q = YieldSolveConfig::new(4, DayCount::Thirty360, -0.99, 2.0, 1e-12, 100)
            .expect("quarterly config");
        let y_q = solve_yield(&flows, settlement, 95.0, &cfg_q).expect("quarterly yield");
        // Offline 60-digit analytical: 4 * ((100/91)^(1/6) - 1) = 0.06337052467895790
        assert!(
            (y_q - 0.063_370_524_678_957_9).abs() < 1e-12,
            "quarterly ytm={y_q}"
        );

        let cfg_a = YieldSolveConfig::new(1, DayCount::Thirty360, -0.99, 2.0, 1e-12, 100)
            .expect("annual config");
        let y_a = solve_yield(&flows, settlement, 95.0, &cfg_a).expect("annual yield");
        // Offline 60-digit analytical: (100/91)^(2/3) - 1 = 0.06489242675093421
        assert!(
            (y_a - 0.064_892_426_750_934_2).abs() < 1e-12,
            "annual ytm={y_a}"
        );
    }

    #[test]
    fn solve_yield_standard_config_handles_long_dated_30y_and_40y_monthly_rmbs() {
        let settlement = date!(2025 - 01 - 01);
        let mut flows_30y = Vec::with_capacity(360);
        for k in 1..=360_i32 {
            let year = 2025 + k / 12;
            let month_idx = (k % 12) + 1;
            let month = time::Month::try_from(u8::try_from(month_idx).expect("month 1..=12"))
                .expect("valid month");
            let pay_date = Date::from_calendar_date(year, month, 1).expect("valid pay date");
            flows_30y.push((pay_date, Money::from((1_000_i64, Currency::USD))));
        }

        let std_monthly = YieldSolveConfig::standard(12, DayCount::Thirty360).expect("std monthly");
        // Offline 60-digit analytical PV of 360 monthly $1,000 flows at 6.5% nominal monthly:
        // 1000 * (1 - (1 + 0.065/12)^(-360)) / (0.065/12) = 158210.819537073470889658...
        let y_30y = solve_yield(&flows_30y, settlement, 158_210.819_537_073_47, &std_monthly)
            .expect("30y monthly RMBS yield must not overflow");
        assert!((y_30y - 0.065).abs() < 1e-10, "30y ytm={y_30y}");

        let mut flows_40y = flows_30y;
        for k in 361..=480_i32 {
            let year = 2025 + k / 12;
            let month_idx = (k % 12) + 1;
            let month = time::Month::try_from(u8::try_from(month_idx).expect("month 1..=12"))
                .expect("valid month");
            let pay_date = Date::from_calendar_date(year, month, 1).expect("valid pay date");
            flows_40y.push((pay_date, Money::from((1_000_i64, Currency::USD))));
        }
        // Offline 60-digit analytical PV of 480 monthly $1,000 flows at -2.0% nominal monthly:
        // 1000 * (1 - (1 - 0.02/12)^(-480)) / (-0.02/12) = 736216.061299817528346335...
        let y_40y_neg = solve_yield(&flows_40y, settlement, 736_216.061_299_817_5, &std_monthly)
            .expect("40y negative-yield RMBS must converge");
        assert!(
            (y_40y_neg - (-0.02)).abs() < 1e-10,
            "40y negative ytm={y_40y_neg}"
        );

        // Unbracketed custom interval still fails cleanly.
        let unbracketed = YieldSolveConfig::new(12, DayCount::Thirty360, 0.10, 0.20, 1e-10, 100)
            .expect("narrow bracket");
        assert!(
            solve_yield(&flows_40y, settlement, 736_216.061_299_817_5, &unbracketed).is_err(),
            "unbracketed target must still be rejected"
        );
    }
}
