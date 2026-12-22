//! Solve one DCF input so the valuation meets a target.

use super::CorporateDcfRequest;
use super::dcf::{evaluate_dcf, evaluate_dcf_from_results};
use super::sensitivity::{outside_dcf_domain, set_terminal_level};
use super::types::CorporateValuationResult;
use crate::analysis::goal_seek::{GoalSeekSearch, accepts, check_target, checked_difference};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::solver::{BrentSolver, opposite_signs};
use finstack_quant_statements::types::{AmountOrScalar, FinancialModelSpec};
use finstack_quant_statements::{Error, Result};
use finstack_quant_valuations::instruments::equity::dcf_equity::TerminalValueSpec;
use serde::{Deserialize, Serialize};

/// Distance the default ranges keep between WACC and stable growth, and
/// between WACC and zero (10 bp). A growth terminal value has a pole where
/// the two rates meet.
const DEFAULT_RATE_MARGIN: f64 = 0.001;
/// Lowest stable growth rate of the default range.
const DEFAULT_MIN_GROWTH: f64 = -0.10;
/// Highest WACC of the default range.
const DEFAULT_MAX_WACC: f64 = 0.50;
/// Highest exit multiple of the default range, in turns.
const DEFAULT_MAX_MULTIPLE: f64 = 100.0;

/// DCF input that a sensitivity moves or [`dcf_goal_seek`] solves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DcfDriver {
    /// Discount rate, as an annual effective decimal.
    Wacc,
    /// Stable growth rate of a Gordon or H-model terminal value, as a decimal.
    TerminalGrowth,
    /// Multiple of an exit-multiple terminal value, in turns.
    ExitMultiple,
}

impl DcfDriver {
    /// Canonical identifier, equal to the serialized name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wacc => "wacc",
            Self::TerminalGrowth => "terminal_growth",
            Self::ExitMultiple => "exit_multiple",
        }
    }

    fn check_method(self, terminal_value: &TerminalValueSpec) -> Result<()> {
        let exit = matches!(terminal_value, TerminalValueSpec::ExitMultiple { .. });
        match self {
            Self::TerminalGrowth if exit => Err(Error::invalid_input(
                "DCF goal seek cannot solve terminal_growth: the request uses an exit multiple",
            )),
            Self::ExitMultiple if !exit => Err(Error::invalid_input(
                "DCF goal seek cannot solve exit_multiple: the request uses a growth terminal value",
            )),
            _ => Ok(()),
        }
    }

    /// The same request with this input at `level`.
    fn apply(self, request: &CorporateDcfRequest, level: f64) -> CorporateDcfRequest {
        let mut request = request.clone();
        match self {
            Self::Wacc => request.inputs.wacc = level,
            Self::TerminalGrowth | Self::ExitMultiple => {
                set_terminal_level(&mut request.inputs.terminal_value, level);
            }
        }
        request
    }

    fn default_search(self, request: &CorporateDcfRequest) -> GoalSeekSearch {
        let growth = match request.inputs.terminal_value {
            TerminalValueSpec::GordonGrowth { stable_growth_rate } => {
                Some((stable_growth_rate, f64::INFINITY))
            }
            TerminalValueSpec::HModel {
                stable_growth_rate,
                high_growth_rate,
                ..
            } => Some((stable_growth_rate, high_growth_rate)),
            TerminalValueSpec::ExitMultiple { .. } => None,
        };
        let (stable, high) = growth.unwrap_or((0.0, f64::INFINITY));
        let (lower, upper) = match self {
            Self::Wacc => (stable.max(0.0) + DEFAULT_RATE_MARGIN, DEFAULT_MAX_WACC),
            Self::TerminalGrowth => (
                DEFAULT_MIN_GROWTH,
                (request.inputs.wacc - DEFAULT_RATE_MARGIN).min(high).min(
                    request
                        .projection
                        .stable_growth_ceiling
                        .unwrap_or(f64::INFINITY),
                ),
            ),
            Self::ExitMultiple => (0.0, DEFAULT_MAX_MULTIPLE),
        };
        GoalSeekSearch::Bracket { lower, upper }
    }
}

/// DCF output matched by [`dcf_goal_seek`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DcfTarget {
    /// Enterprise value, an amount in the valuation currency.
    EnterpriseValue,
    /// Equity value after the bridge and valuation discounts, an amount in
    /// the valuation currency.
    EquityValue,
    /// Equity value per diluted share, a plain number in the valuation
    /// currency. The request must give `shares_outstanding`.
    EquityValuePerShare,
}

impl DcfTarget {
    /// Canonical identifier, equal to the serialized name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EnterpriseValue => "enterprise_value",
            Self::EquityValue => "equity_value",
            Self::EquityValuePerShare => "equity_value_per_share",
        }
    }

    fn read(self, valuation: &CorporateValuationResult) -> Option<AmountOrScalar> {
        match self {
            Self::EnterpriseValue => Some(valuation.enterprise_value.into()),
            Self::EquityValue => Some(valuation.equity_value.into()),
            Self::EquityValuePerShare => valuation.equity_value_per_share.map(Into::into),
        }
    }
}

/// Input, target and root-search controls of one [`dcf_goal_seek`] solve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DcfGoalSeekSpec {
    /// Input to solve. It must be one the request's terminal method uses.
    pub driver: DcfDriver,
    /// Output matched to `target_value`.
    pub target: DcfTarget,
    /// Desired output: an amount in the valuation currency, or a plain number
    /// for a per-share target.
    pub target_value: AmountOrScalar,
    /// Absolute residual tolerance in the type and units of `target_value`.
    pub target_tolerance: AmountOrScalar,
    /// Finite positive root tolerance in the driver's units (decimal rate or
    /// turns).
    pub driver_tolerance: f64,
    /// Budget for the Brent iterations following the bracket check or search.
    pub max_iterations: u32,
    /// Range of driver values to search. Omit for the default range:
    ///
    /// - `terminal_growth`: −10% up to the lowest of WACC less 10 bp, the
    ///   request's stable-growth ceiling and the H-model high growth;
    /// - `wacc`: 10 bp above the larger of zero and stable growth, up to 50%;
    /// - `exit_multiple`: 0 to 100 turns.
    #[serde(default)]
    pub search: Option<GoalSeekSearch>,
}

impl DcfGoalSeekSpec {
    /// Check the target, tolerances and any supplied search range.
    ///
    /// # Errors
    /// Rejects a target whose type does not fit the output, a negative
    /// per-share target, invalid tolerances or an invalid search range.
    pub fn validate(&self) -> Result<()> {
        check_target(self.target_value, self.target_tolerance)?;
        let per_share = self.target == DcfTarget::EquityValuePerShare;
        if self.target_value.is_amount() == per_share {
            return Err(Error::invalid_input(format!(
                "DCF goal seek target {} must be {}",
                self.target.as_str(),
                if per_share {
                    "a plain number, not an amount"
                } else {
                    "an amount with a currency"
                }
            )));
        }
        if per_share && self.target_value.value() < 0.0 {
            return Err(Error::invalid_input(
                "DCF goal seek equity_value_per_share target must be nonnegative",
            ));
        }
        BrentSolver::new(self.driver_tolerance, self.max_iterations as usize)?;
        self.search
            .as_ref()
            .map_or(Ok(()), GoalSeekSearch::validate)
    }
}

/// Solved DCF input and the full valuation at that input.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DcfGoalSeekResult {
    /// Input that was solved.
    pub driver: DcfDriver,
    /// Solved input: a decimal rate, or turns for an exit multiple.
    pub solved_value: f64,
    /// Output that was matched.
    pub target: DcfTarget,
    /// Requested output.
    pub target_value: AmountOrScalar,
    /// Output of `valuation`, the fresh valuation at `solved_value`.
    pub achieved_value: AmountOrScalar,
    /// Achieved less requested output.
    pub residual: AmountOrScalar,
    /// Elected absolute tolerance in target units.
    pub target_tolerance: AmountOrScalar,
    /// Root tolerance in driver units.
    pub driver_tolerance: f64,
    /// Range searched: the requested one, or the default used in its place.
    pub search: GoalSeekSearch,
    /// Number of DCF valuations, including the final fresh one.
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub evaluations: usize,
    /// Full valuation at the solved input.
    pub valuation: CorporateValuationResult,
}

/// Solve the WACC, terminal growth rate or exit multiple at which a DCF gives
/// a target enterprise value, equity value or equity value per share.
///
/// The statements are evaluated once for the search. The result comes from a
/// fresh [`evaluate_dcf`] at the solved input. The value that `request` gives
/// for the solved input is not used. Value is monotone in terminal growth and
/// in the exit multiple, so those roots are unique. A forecast whose cash
/// flows change sign can have several WACC roots: choose a range that holds
/// the one wanted.
///
/// # Arguments
/// * `model` - Statement model with a source snapshot and the forecast cash flow.
/// * `request` - Valuation cut, WACC, terminal method, bridge and share count,
///   all held fixed except the solved input.
/// * `spec` - Input to solve, target output, absolute tolerances and optional
///   search range. A range must lie inside the DCF domain: stable growth below
///   WACC and any elected ceiling, WACC above zero, multiple nonnegative.
/// * `market` - Market data for linked capital-structure instruments, or
///   `None` for an empty market.
///
/// # Errors
/// Rejects an input the terminal method does not use, a target in another
/// currency, a per-share target without shares, a range outside the domain,
/// and an invalid baseline. Fails when no value in the range gives the target,
/// naming the output at both ends, or when the fresh valuation misses the
/// target by more than the tolerance.
pub fn dcf_goal_seek(
    model: &FinancialModelSpec,
    request: &CorporateDcfRequest,
    spec: &DcfGoalSeekSpec,
    market: Option<&MarketContext>,
) -> Result<DcfGoalSeekResult> {
    spec.validate()?;
    let DcfGoalSeekSpec { driver, target, .. } = *spec;
    let (driver_id, target_id) = (driver.as_str(), target.as_str());
    driver.check_method(&request.inputs.terminal_value)?;
    if let Some(currency) = spec.target_value.currency()
        && currency != request.cut.currency
    {
        return Err(Error::invalid_input(format!(
            "DCF goal seek target is in {currency}, but the valuation is in {}",
            request.cut.currency
        )));
    }
    let shares = request.options.shares_outstanding;
    if target == DcfTarget::EquityValuePerShare
        && !shares.is_some_and(|count| count.is_finite() && count > 0.0)
    {
        return Err(Error::invalid_input(
            "DCF goal seek for equity_value_per_share needs positive shares_outstanding in the request options",
        ));
    }

    let search = spec
        .search
        .clone()
        .unwrap_or_else(|| driver.default_search(request));
    search.validate()?;
    let [lower, upper] = search.bounds();
    if driver == DcfDriver::Wacc && lower <= 0.0 {
        return Err(Error::invalid_input(
            "DCF goal seek wacc range must be above zero",
        ));
    }
    for level in [lower, upper] {
        let inputs = driver.apply(request, level).inputs;
        if let Some(reason) = outside_dcf_domain(
            inputs.wacc,
            &inputs.terminal_value,
            request.projection.stable_growth_ceiling,
        ) {
            return Err(Error::invalid_input(format!(
                "DCF goal seek {driver_id} range [{lower}, {upper}] is outside the valuation domain at {level}: {reason}"
            )));
        }
    }

    let results = request.cut.evaluate(model, market)?;
    let mut evaluations = 0_usize;
    let mut output = |level: f64| -> Result<AmountOrScalar> {
        evaluations += 1;
        let valuation = evaluate_dcf_from_results(model, &results, &driver.apply(request, level))?;
        // Negative equity has no reported per-share value. Dividing it by the
        // basic shares keeps the search function continuous through zero.
        target
            .read(&valuation)
            .or_else(|| shares.map(|count| (valuation.equity_value.amount() / count).into()))
            .ok_or_else(|| Error::eval(format!("DCF has no {target_id} at {driver_id} {level}")))
    };
    let solver = BrentSolver::new(spec.driver_tolerance, spec.max_iterations as usize)?;
    let solution = search.solve(&solver, |level| {
        Ok(checked_difference(output(level)?, spec.target_value)?.value())
    });
    let solved_value = match solution {
        Ok(level) => level,
        Err(cause) => {
            let (low, high) = (output(lower)?.value(), output(upper)?.value());
            let wanted = spec.target_value.value();
            // Two ends on the same side already explain a failed bracket.
            let explained = matches!(search, GoalSeekSearch::Bracket { .. })
                && !opposite_signs(low - wanted, high - wanted);
            let detail = if explained {
                String::new()
            } else {
                format!(" ({cause})")
            };
            return Err(Error::eval(format!(
                "DCF goal seek found no {driver_id} in [{lower}, {upper}] that gives {target_id} {wanted}: it is {low} at {lower} and {high} at {upper}{detail}"
            )));
        }
    };

    let valuation = evaluate_dcf(model, &driver.apply(request, solved_value), market)?;
    evaluations += 1;
    let achieved_value = target.read(&valuation).ok_or_else(|| {
        Error::eval(format!(
            "DCF has no {target_id} at the solved {driver_id} {solved_value}"
        ))
    })?;
    let residual = checked_difference(achieved_value, spec.target_value)?;
    if !accepts(residual, spec.target_tolerance) {
        return Err(Error::eval(format!(
            "DCF goal seek missed its target at {driver_id} {solved_value}: residual {} exceeds absolute tolerance {}",
            residual.value(),
            spec.target_tolerance.value()
        )));
    }
    Ok(DcfGoalSeekResult {
        driver,
        solved_value,
        target,
        target_value: spec.target_value,
        achieved_value,
        residual,
        target_tolerance: spec.target_tolerance,
        driver_tolerance: spec.driver_tolerance,
        search,
        evaluations,
        valuation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{
        DcfInputs, DcfOptions, DcfProjection, StatementValuationCut, TerminalFcffBasis,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::PeriodId;
    use finstack_quant_core::money::Money;
    use finstack_quant_statements::builder::ModelBuilder;
    use finstack_quant_valuations::instruments::equity::dcf_equity::ValuationDiscounts;
    use time::macros::date;

    // Worksheet: one flow C = USD 100 due 365 days after the valuation date,
    // terminal date 366 days after it, ACT/365.25, WACC w, debt USD 50:
    //   EV = C (1+w)^-(365/365.25) + TV (1+w)^-(366/365.25).
    // Gordon TV = C(1+g)/(w-g) inverts to g = (TV w - C)/(TV + C). The fixed
    // values below come from those formulas evaluated to 40 digits outside
    // this repository's code.
    fn model() -> FinancialModelSpec {
        let mut builder = ModelBuilder::new("dcf-goal-seek");
        builder.periods("2025..2025", None).unwrap();
        builder.value_money(
            "ufcf",
            &[(
                PeriodId::annual(2025).unwrap(),
                Money::from((100_i64, Currency::USD)),
            )],
        );
        builder.with_meta("currency", serde_json::json!("USD"));
        builder.source_snapshot("authored-forecast-2024-12-31");
        builder.build().unwrap()
    }

    fn request(terminal_value: TerminalValueSpec) -> CorporateDcfRequest {
        let growth = !matches!(terminal_value, TerminalValueSpec::ExitMultiple { .. });
        CorporateDcfRequest {
            cut: StatementValuationCut {
                as_of: date!(2024 - 12 - 31),
                observed_through: date!(2024 - 12 - 31),
                currency: Currency::USD,
            },
            inputs: DcfInputs {
                wacc: 0.10,
                terminal_value,
                ufcf_node: "ufcf".to_owned(),
                net_debt_override: Some(50.0),
            },
            projection: DcfProjection {
                terminal_date: date!(2026 - 01 - 01),
                normalized_annual_fcff: growth.then(|| TerminalFcffBasis::Authored {
                    amount: Money::from((100_i64, Currency::USD)),
                }),
                forward_remainder_node: None,
                stable_growth_ceiling: None,
            },
            options: DcfOptions {
                shares_outstanding: Some(10.0),
                ..DcfOptions::default()
            },
        }
    }

    fn gordon(stable_growth_rate: f64) -> CorporateDcfRequest {
        request(TerminalValueSpec::GordonGrowth { stable_growth_rate })
    }

    fn multiple(multiple: f64) -> CorporateDcfRequest {
        request(TerminalValueSpec::ExitMultiple {
            terminal_metric: Some(150.0),
            multiple,
        })
    }

    fn usd(amount: f64) -> AmountOrScalar {
        AmountOrScalar::amount(amount, Currency::USD).unwrap()
    }

    fn spec(driver: DcfDriver, target: DcfTarget, value: AmountOrScalar) -> DcfGoalSeekSpec {
        DcfGoalSeekSpec {
            driver,
            target,
            target_value: value,
            target_tolerance: match value.currency() {
                Some(_) => usd(1e-6),
                None => AmountOrScalar::Scalar(1e-7),
            },
            driver_tolerance: 1e-13,
            max_iterations: 100,
            search: None,
        }
    }

    fn solve(request: &CorporateDcfRequest, spec: &DcfGoalSeekSpec) -> DcfGoalSeekResult {
        dcf_goal_seek(&model(), request, spec, None).unwrap()
    }

    fn failure(request: &CorporateDcfRequest, spec: &DcfGoalSeekSpec) -> String {
        dcf_goal_seek(&model(), request, spec, None)
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn growth_inverts_the_gordon_formula_for_each_target() {
        use DcfTarget::{EnterpriseValue, EquityValue, EquityValuePerShare};
        let request = gordon(0.05);
        for (target, value, growth) in [
            // TV = 1,275: g = (127.5 - 100) / 1,375 = 2%.
            (EnterpriseValue, usd(1_249.779_108_681_931), 0.02),
            (EnterpriseValue, usd(1_500.0), 0.033_345_325_244_200_81),
            // Equity 1,200 plus debt 50, and 120 a share on 10 shares.
            (EquityValue, usd(1_200.0), 0.020_014_137_312_634_324),
            (EquityValuePerShare, 120.0.into(), 0.020_014_137_312_634_324),
        ] {
            let solved = solve(&request, &spec(DcfDriver::TerminalGrowth, target, value));
            assert!((solved.solved_value - growth).abs() < 1e-11, "{solved:?}");
            let [lower, upper] = solved.search.bounds();
            assert!((lower + 0.10).abs() < 1e-15 && (upper - 0.099).abs() < 1e-15);
            assert_eq!(target.read(&solved.valuation), Some(solved.achieved_value));
            assert!(accepts(solved.residual, solved.target_tolerance));
        }
        // A 20% DLOM leaves 1,000 of a 1,250 pool, so EV is 1,300.
        let mut discounted = gordon(0.02);
        discounted.options.valuation_discounts = Some(ValuationDiscounts {
            dlom: Some(0.20),
            ..ValuationDiscounts::default()
        });
        let solved = solve(
            &discounted,
            &spec(DcfDriver::TerminalGrowth, EquityValue, usd(1_000.0)),
        );
        assert!((solved.solved_value - 0.023_090_572_781_605_96).abs() < 1e-11);
        assert!((solved.valuation.enterprise_value.amount() - 1_300.0).abs() < 1e-5);
    }

    #[test]
    fn h_model_multiple_and_wacc_match_their_worksheets() {
        let ev = |driver, value| spec(driver, DcfTarget::EnterpriseValue, usd(value));
        // g = (TV w - C(1 + H g_h)) / (TV + C(1 - H)) with H = 2, g_h = 8%.
        let fade = request(TerminalValueSpec::HModel {
            high_growth_rate: 0.08,
            stable_growth_rate: 0.02,
            half_life_years: 2.0,
        });
        let solved = solve(&fade, &ev(DcfDriver::TerminalGrowth, 1_300.0));
        assert!((solved.solved_value - 0.013_838_916_328_256_858).abs() < 1e-11);
        assert_eq!(solved.search.bounds(), [-0.10, 0.08]);
        // The multiple is linear: TV / 150.
        let solved = solve(&multiple(3.0), &ev(DcfDriver::ExitMultiple, 1_000.0));
        assert!((solved.solved_value - 6.667_928_018_829_019).abs() < 1e-9);
        assert_eq!(solved.search.bounds(), [0.0, 100.0]);
        let solved = solve(&gordon(0.02), &ev(DcfDriver::Wacc, 1_500.0));
        assert!((solved.solved_value - 0.086_656_221_545_326_61).abs() < 1e-11);
        assert_eq!(solved.valuation.wacc, Some(solved.solved_value));
        let [lower, upper] = solved.search.bounds();
        assert!((lower - 0.021).abs() < 1e-15 && (upper - 0.50).abs() < 1e-15);
    }

    #[test]
    fn a_supplied_search_and_the_requests_own_level_do_not_change_the_root() {
        let mut solve_spec = spec(
            DcfDriver::TerminalGrowth,
            DcfTarget::EnterpriseValue,
            usd(1_500.0),
        );
        solve_spec.search = Some(GoalSeekSearch::Bounded {
            lower: 0.0,
            upper: 0.06,
            start: 0.01,
            initial_half_width: 0.005,
            max_expansions: 5,
        });
        // 12% growth is above the 10% WACC, but the solve replaces it.
        let solved = solve(&gordon(0.12), &solve_spec);
        assert!((solved.solved_value - 0.033_345_325_244_200_81).abs() < 1e-11);
        assert_eq!(Some(solved.search), solve_spec.search);
    }

    #[test]
    fn per_share_search_crosses_negative_equity() {
        // Net debt 1,150 plus 10 x 10 a share is EV 1,250. At the low end of
        // the range EV is 499.93, so equity there is negative.
        let mut levered = gordon(0.02);
        levered.inputs.net_debt_override = Some(1_150.0);
        let solved = solve(
            &levered,
            &spec(
                DcfDriver::TerminalGrowth,
                DcfTarget::EquityValuePerShare,
                10.0.into(),
            ),
        );
        assert!((solved.solved_value - 0.020_014_137_312_634_324).abs() < 1e-11);
    }

    #[test]
    fn an_unreachable_target_names_the_output_at_both_ends() {
        let mut solve_spec = spec(
            DcfDriver::TerminalGrowth,
            DcfTarget::EnterpriseValue,
            usd(5_000.0),
        );
        solve_spec.search = Some(GoalSeekSearch::Bracket {
            lower: -0.1,
            upper: 0.05,
        });
        let error = failure(&gordon(0.02), &solve_spec);
        // Worksheet EV: 499.9259 at -10% growth, 1,999.6323 at 5%.
        for part in [
            "no terminal_growth in [-0.1, 0.05] that gives enterprise_value 5000",
            "it is 499.92587",
            "at -0.1 and 1999.63234",
            "at 0.05",
        ] {
            assert!(error.contains(part), "{error}");
        }
    }

    #[test]
    fn inadmissible_requests_are_rejected() {
        use DcfDriver::{ExitMultiple, TerminalGrowth, Wacc};
        use DcfTarget::{EnterpriseValue, EquityValuePerShare};
        let ev = usd(1_300.0);
        let bracket = |driver, lower, upper| DcfGoalSeekSpec {
            search: Some(GoalSeekSearch::Bracket { lower, upper }),
            ..spec(driver, EnterpriseValue, ev)
        };
        let mut no_shares = gordon(0.02);
        no_shares.options.shares_outstanding = None;
        let mut capped = gordon(0.02);
        capped.projection.stable_growth_ceiling = Some(0.03);
        let eur = |value| AmountOrScalar::amount(value, Currency::EUR).unwrap();
        for (request, spec, reason) in [
            (
                multiple(8.0),
                spec(TerminalGrowth, EnterpriseValue, ev),
                "uses an exit multiple",
            ),
            (
                gordon(0.02),
                spec(ExitMultiple, EnterpriseValue, ev),
                "uses a growth terminal value",
            ),
            (
                gordon(0.02),
                DcfGoalSeekSpec {
                    target_tolerance: eur(0.01),
                    ..spec(Wacc, EnterpriseValue, eur(1_300.0))
                },
                "target is in EUR, but the valuation is in USD",
            ),
            (
                gordon(0.02),
                spec(Wacc, EnterpriseValue, 1_300.0.into()),
                "must be an amount with a currency",
            ),
            (
                gordon(0.02),
                spec(Wacc, EquityValuePerShare, ev),
                "must be a plain number",
            ),
            (
                gordon(0.02),
                spec(Wacc, EquityValuePerShare, (-1.0).into()),
                "must be nonnegative",
            ),
            (
                no_shares,
                spec(Wacc, EquityValuePerShare, 120.0.into()),
                "needs positive shares_outstanding",
            ),
            (
                gordon(0.02),
                bracket(TerminalGrowth, 0.0, 0.10),
                "at 0.1: Stable growth must be above -100% and below WACC",
            ),
            (
                capped,
                bracket(TerminalGrowth, 0.0, 0.05),
                "exceeds the elected ceiling",
            ),
            (
                gordon(0.02),
                bracket(Wacc, 0.01, 0.2),
                "at 0.01: Stable growth",
            ),
            (
                multiple(8.0),
                bracket(Wacc, 0.0, 0.2),
                "wacc range must be above zero",
            ),
            (
                multiple(8.0),
                bracket(ExitMultiple, -1.0, 9.0),
                "Exit multiple must be nonnegative",
            ),
        ] {
            let error = failure(&request, &spec);
            assert!(error.contains(reason), "expected {reason:?} in {error:?}");
        }
    }
}
