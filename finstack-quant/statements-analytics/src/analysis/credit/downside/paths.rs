//! Compare three dated cash and leverage paths with a common credit perimeter.
//! Contractual modelling belongs to the statement runs. This comparison keeps
//! their cash test, physical expected loss and estate allocations separate.

use std::collections::HashSet;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::money::Money;
use finstack_quant_core::validation::{
    require_finite_f64, require_with, validate_f64_finite, validate_f64_non_negative,
    validate_f64_positive, validate_f64_unit_interval, validate_non_blank,
};
use finstack_quant_core::wire::{
    ClosedUnitIntervalF64Wire, DateWire, NonNegativeF64Wire, PositiveF64Wire,
};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::credit::entity_recovery::{
    ClaimObligor, EntityClaim, EntityRecovery, RecoveryEntity, RecoveryStructure, entity_recovery,
};
use finstack_quant_models::credit::lgd::{CreditConversionFactor, EadCalculator};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One non-overlapping tranche of a facility at the decision date.
/// Split a shared commitment across tranches before submitting it.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DownsideFacility {
    /// Parent facility identifier. Several distinct tranches may share it.
    pub facility_id: String,
    /// Unique claim identifier within the obligor, used to match recoveries.
    pub tranche_id: String,
    /// Absolute-priority class, lowest first. Ties share proceeds pro rata.
    pub rank: u32,
    /// Nonnegative funded balance in reporting-currency units.
    #[schemars(with = "NonNegativeF64Wire")]
    pub drawn: f64,
    /// Nonnegative remaining commitment in reporting-currency units.
    #[schemars(with = "NonNegativeF64Wire")]
    pub undrawn: f64,
    /// Decimal fraction of undrawn commitment included in the default claim.
    #[schemars(with = "ClosedUnitIntervalF64Wire")]
    pub ccf: f64,
    /// Approved decimal loss fraction at default. Omit when unavailable.
    #[schemars(with = "Option<ClosedUnitIntervalF64Wire>")]
    pub lgd: Option<f64>,
}

/// A single forecast observation from an evaluated borrower scenario.
/// All monetary inputs are in the reporting currency, without scaling.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DownsidePeriod {
    /// Forecast observation date, strictly after the decision date.
    #[schemars(with = "DateWire")]
    pub date: Date,
    /// Nonnegative contractual debt numerator at the test date.
    #[schemars(with = "NonNegativeF64Wire")]
    pub debt: f64,
    /// Contractual trailing EBITDA. Missing or nonpositive values make leverage unavailable.
    pub ebitda: Option<f64>,
    /// Signed resources above any operating cash reserve before this period's debt service.
    /// Include available operating cash and funded draws, excluding the refinancing below.
    pub cash_available: f64,
    /// Nonnegative cash uses before principal, including cash interest and excluding PIK.
    #[schemars(with = "NonNegativeF64Wire")]
    pub cash_due: f64,
    /// Nonnegative principal payable in this interval, including maturities.
    #[schemars(with = "NonNegativeF64Wire")]
    pub principal_due: f64,
    /// Explicit funding dedicated to retiring this principal, from zero through principal due.
    #[schemars(with = "NonNegativeF64Wire")]
    pub refinancing: f64,
}

/// A single named statement run and the default assumptions at the decision date.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DownsideScenario {
    /// Unique statement run identity, retained for replay.
    pub run_id: String,
    /// One-year physical obligor default probability as a decimal, if approved.
    #[schemars(with = "Option<ClosedUnitIntervalF64Wire>")]
    pub pd: Option<f64>,
    /// Net proceeds available to this claim perimeter after costs and outside claims.
    /// Zero denotes no recovery. Omission means the estate is unavailable.
    #[schemars(with = "Option<NonNegativeF64Wire>")]
    pub estate: Option<f64>,
    /// Nonempty, strictly increasing dates common to all three scenarios.
    pub periods: Vec<DownsidePeriod>,
}

/// One obligor with a common as-of claim perimeter and three comparable forecasts.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditDownsideSpec {
    /// Stable borrower key shared by every tranche and forecast.
    pub obligor_id: String,
    /// Decision date of the exposures and one-year default assumptions.
    #[schemars(with = "DateWire")]
    pub as_of: Date,
    /// Reporting currency of all monetary fields. No conversion is applied.
    pub currency: Currency,
    /// Inclusive positive maximum debt to EBITDA in turns, for example 5.0 for 5×.
    #[schemars(with = "PositiveF64Wire")]
    pub leverage_limit: f64,
    /// Nonempty disjoint tranche exposures under one obligor.
    pub facilities: Vec<DownsideFacility>,
    /// Reference statement path.
    pub base: DownsideScenario,
    /// Approved downside statement path.
    pub downside: DownsideScenario,
    /// Approved severe statement path.
    pub severe: DownsideScenario,
}

/// One facility tranche and its decision-date physical exposure.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DownsideExposure {
    /// Original identifiers, priority and exposure inputs.
    pub facility: DownsideFacility,
    /// Drawn plus undrawn in the reporting currency.
    pub committed: f64,
    /// Drawn plus the converted portion of undrawn, also the assumed default claim.
    pub ead: f64,
    /// Exposure multiplied by approved LGD, unavailable for missing LGD on a positive exposure.
    pub loss_at_default: Option<f64>,
}

/// Cash reconciliation and fixed-debt reverse leverage stress at a single test date.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DownsidePeriodResult {
    /// Original dated inputs, including explicit funding and contractual EBITDA.
    pub observation: DownsidePeriod,
    /// Debt to positive EBITDA, in turns. Missing if the denominator is unusable.
    /// At the precision limit, rounding preserves the side of the reported boundary.
    pub leverage: Option<f64>,
    /// True only above the inclusive limit. Missing if the covenant cannot be tested.
    pub breach: Option<bool>,
    /// Positive EBITDA at the fixed-debt leverage limit. Absent without a positive root.
    pub ebitda_boundary: Option<f64>,
    /// EBITDA minus the boundary in reporting currency. A negative value is a deficit.
    pub ebitda_headroom: Option<f64>,
    /// Principal not covered by available cash after senior cash uses, before refinancing.
    pub refinancing_need: f64,
    /// Unfunded principal after applying committed refinancing.
    pub maturity_gap: f64,
    /// Total cash deficit including the maturity gap, in reporting currency.
    pub cash_shortfall: f64,
    /// Available cash plus refinancing less cash uses and principal due, in
    /// reporting currency. A negative value is the shortfall.
    pub cash_headroom: f64,
}

/// Constraint that a downside path can reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DownsideConstraint {
    /// Leverage above the inclusive limit.
    CovenantBreach,
    /// Cash below all payments due. Every maturity gap is also a shortfall.
    CashShortfall,
    /// Principal left unpaid after dedicated refinancing.
    MaturityGap,
}

/// Which constraint a path reaches first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum FirstConstraint {
    /// Every test on every date passed.
    None,
    /// Leverage could not be tested on or before the first constraint, or at
    /// all on a path without one, so the order is unknown.
    LeverageUnavailable {
        /// First date without a usable leverage test.
        #[schemars(with = "DateWire")]
        date: Date,
    },
    /// At least one constraint was reached, and leverage was tested until then.
    Reached {
        /// Earliest date with a constraint.
        #[schemars(with = "DateWire")]
        date: Date,
        /// Every constraint reached on that date.
        constraints: Vec<DownsideConstraint>,
    },
}

/// One forecast path with the earliest observed constraints and default results.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DownsidePath {
    /// Statement run identity for this path.
    pub run_id: String,
    /// Physical one-year obligor PD, if supplied.
    pub pd: Option<f64>,
    /// Simple undiscounted one-year expected loss summed across the obligor's exposures.
    /// Absent when PD or a material LGD is unavailable.
    pub expected_loss: Option<f64>,
    /// Net proceeds supplied for the assumed default case, if available.
    pub estate: Option<f64>,
    /// Allocation of those proceeds to assumed EAD claims by tranche identifier.
    /// Independent of the LGD assumptions used in expected loss.
    /// One row per facility, in input order.
    pub recovery: Option<EntityRecovery>,
    /// Earliest positive cash shortfall, including unpaid maturities.
    #[schemars(with = "Option<DateWire>")]
    pub first_cash_shortfall: Option<Date>,
    /// Earliest principal shortfall even after dedicated refinancing.
    #[schemars(with = "Option<DateWire>")]
    pub first_maturity_gap: Option<Date>,
    /// Earliest observed breach. Check for untestable observations separately.
    #[schemars(with = "Option<DateWire>")]
    pub first_breach: Option<Date>,
    /// Earliest missing or nonpositive EBITDA. Absence of a breach alone cannot certify compliance.
    #[schemars(with = "Option<DateWire>")]
    pub first_unavailable_leverage: Option<Date>,
    /// Constraint reached first, with ties, or the reason the order is unknown.
    pub first_constraint: FirstConstraint,
    /// Reconciled results in ascending test-date order.
    pub periods: Vec<DownsidePeriodResult>,
}

/// Three scenario outcomes for one borrower, with exposure counted once per tranche.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditDownside {
    /// Borrower key, shared by the three cases.
    pub obligor_id: String,
    /// Decision date of the common exposure snapshot.
    #[schemars(with = "DateWire")]
    pub as_of: Date,
    /// Currency of all monetary inputs and results.
    pub currency: Currency,
    /// Inclusive debt to EBITDA limit in turns.
    pub leverage_limit: f64,
    /// Total drawn balance.
    pub funded: f64,
    /// Total drawn and undrawn commitments.
    pub committed: f64,
    /// Exposure at default summed over disjoint tranches.
    pub ead: f64,
    /// Original tranche order, with commitment and assumed default exposure.
    pub facilities: Vec<DownsideExposure>,
    /// Reference path and default outcomes.
    pub base: DownsidePath,
    /// Downside path and default outcomes.
    pub downside: DownsidePath,
    /// Severe path and default outcomes.
    pub severe: DownsidePath,
}

/// Compare approved, already evaluated borrower paths on identical test dates.
///
/// Fixed-debt reverse stress changes contractual EBITDA alone. For nonlinear
/// statement shocks, run [goal seek](crate::analysis::goal_seek()) and evaluate
/// the funded statement and effective terms before supplying each path.
/// This comparison does not project draws or assume automatic refinancing.
/// Cash deficits, conditional estate shortfalls and physical expected losses
/// are separate views and must not be added.
///
/// # Arguments
///
/// * `spec` - One obligor's dated exposure snapshot, positive leverage ceiling
///   and three statement runs in the same currency. Each period must reflect
///   the contractual hedge, floor, PIK, sweep and funding assumptions of that run.
///
/// # Errors
///
/// Returns an error for empty or duplicate identities, nonmatching or unordered
/// dates, nonfinite numbers, invalid funding or probability bounds, or arithmetic
/// outside the representable range.
pub fn credit_downside(spec: &CreditDownsideSpec) -> Result<CreditDownside> {
    validate_non_blank(&spec.obligor_id, "obligor_id")?;
    validate_f64_positive(spec.leverage_limit, "leverage_limit")?;
    require_with(!spec.facilities.is_empty(), || {
        "missing facility exposures".into()
    })?;
    require_with(!spec.base.periods.is_empty(), || {
        "missing forecast dates".into()
    })?;
    let mut runs = HashSet::new();
    for scenario in [&spec.base, &spec.downside, &spec.severe] {
        validate_non_blank(&scenario.run_id, "run_id")?;
        require_with(runs.insert(scenario.run_id.trim()), || {
            "duplicate statement run".into()
        })?;
        require_with(
            scenario
                .periods
                .iter()
                .map(|p| p.date)
                .eq(spec.base.periods.iter().map(|p| p.date)),
            || "forecast dates must match the base run".into(),
        )?;
    }

    let mut ids = HashSet::new();
    let mut facilities = Vec::with_capacity(spec.facilities.len());
    let mut claims = Vec::with_capacity(spec.facilities.len());
    for facility in &spec.facilities {
        validate_non_blank(&facility.facility_id, "facility_id")?;
        validate_non_blank(&facility.tranche_id, "tranche_id")?;
        require_with(ids.insert(facility.tranche_id.trim()), || {
            format!("duplicate tranche {}", facility.tranche_id)
        })?;
        let calculator = EadCalculator::new(
            facility.drawn,
            facility.undrawn,
            CreditConversionFactor::new(facility.ccf)?,
        )?;
        let ead = calculator.ead()?;
        if let Some(lgd) = facility.lgd {
            validate_f64_unit_interval(lgd, "lgd")?;
        }
        facilities.push(DownsideExposure {
            facility: facility.clone(),
            committed: calculator.total_commitment()?,
            ead,
            loss_at_default: if ead > 0.0 {
                facility.lgd.map(|lgd| scaled_loss(ead, lgd)).transpose()?
            } else {
                Some(0.0)
            },
        });
        claims.push(EntityClaim {
            id: facility.tranche_id.clone(),
            amount: Money::new(ead, spec.currency)?,
            liens: Vec::new(),
            obligors: vec![ClaimObligor {
                entity: spec.obligor_id.clone(),
                rank: facility.rank,
                cap: None,
            }],
        });
    }
    let loss_at_default = if facilities.iter().all(|f| f.loss_at_default.is_some()) {
        Some(neumaier_sum(
            facilities.iter().filter_map(|f| f.loss_at_default),
        )?)
    } else {
        None
    };
    let path = |scenario: &DownsideScenario| compare_path(spec, scenario, &claims, loss_at_default);
    Ok(CreditDownside {
        obligor_id: spec.obligor_id.clone(),
        as_of: spec.as_of,
        currency: spec.currency,
        leverage_limit: spec.leverage_limit,
        funded: neumaier_sum(facilities.iter().map(|f| f.facility.drawn))?,
        committed: neumaier_sum(facilities.iter().map(|f| f.committed))?,
        ead: neumaier_sum(facilities.iter().map(|f| f.ead))?,
        facilities,
        base: path(&spec.base)?,
        downside: path(&spec.downside)?,
        severe: path(&spec.severe)?,
    })
}

fn scaled_loss(amount: f64, fraction: f64) -> Result<f64> {
    let loss = amount * fraction;
    require_with(loss > 0.0 || amount == 0.0 || fraction == 0.0, || {
        "positive credit loss underflowed".into()
    })?;
    Ok(loss)
}

fn compare_path(
    spec: &CreditDownsideSpec,
    scenario: &DownsideScenario,
    claims: &[EntityClaim],
    loss_at_default: Option<f64>,
) -> Result<DownsidePath> {
    if let Some(pd) = scenario.pd {
        validate_f64_unit_interval(pd, "pd")?;
    }
    let recovery = scenario
        .estate
        .map(|estate| {
            entity_recovery(&RecoveryStructure {
                entities: vec![RecoveryEntity {
                    id: spec.obligor_id.clone(),
                    assets: Money::new(estate, spec.currency)?,
                    administrative_cost: None,
                    owner: None,
                }],
                pools: Vec::new(),
                claims: claims.to_vec(),
                intercompany: Vec::new(),
            })
        })
        .transpose()?;
    let mut previous = spec.as_of;
    let mut periods = Vec::with_capacity(scenario.periods.len());
    for observation in &scenario.periods {
        require_with(observation.date > previous, || {
            format!(
                "{} has an out-of-order date {}",
                scenario.run_id, observation.date
            )
        })?;
        periods.push(evaluate_period(
            observation,
            spec.leverage_limit,
            spec.currency,
        )?);
        previous = observation.date;
    }
    let first = |matches: fn(&DownsidePeriodResult) -> bool| {
        periods
            .iter()
            .find(|row| matches(row))
            .map(|row| row.observation.date)
    };
    let first_cash_shortfall = first(|row| row.cash_shortfall > 0.0);
    let first_maturity_gap = first(|row| row.maturity_gap > 0.0);
    let first_breach = first(|row| row.breach == Some(true));
    let first_unavailable_leverage = first(|row| row.breach.is_none());
    let reached = [
        (DownsideConstraint::CovenantBreach, first_breach),
        (DownsideConstraint::CashShortfall, first_cash_shortfall),
        (DownsideConstraint::MaturityGap, first_maturity_gap),
    ];
    let earliest = reached.iter().filter_map(|(_, date)| *date).min();
    let first_constraint = match (first_unavailable_leverage, earliest) {
        (Some(date), first) if first.is_none_or(|first| date <= first) => {
            FirstConstraint::LeverageUnavailable { date }
        }
        (_, None) => FirstConstraint::None,
        (_, Some(date)) => FirstConstraint::Reached {
            date,
            constraints: reached
                .into_iter()
                .filter(|(_, first)| *first == Some(date))
                .map(|(constraint, _)| constraint)
                .collect(),
        },
    };
    Ok(DownsidePath {
        run_id: scenario.run_id.clone(),
        pd: scenario.pd,
        expected_loss: scenario
            .pd
            .zip(loss_at_default)
            .map(|(pd, loss)| scaled_loss(loss, pd))
            .transpose()?,
        estate: scenario.estate,
        recovery,
        first_cash_shortfall,
        first_maturity_gap,
        first_breach,
        first_unavailable_leverage,
        first_constraint,
        periods,
    })
}

fn evaluate_period(
    row: &DownsidePeriod,
    limit: f64,
    currency: Currency,
) -> Result<DownsidePeriodResult> {
    validate_f64_non_negative(row.debt, "debt")?;
    if let Some(ebitda) = row.ebitda {
        validate_f64_finite(ebitda, "ebitda")?;
    }
    validate_f64_finite(row.cash_available, "cash_available")?;
    validate_f64_non_negative(row.cash_due, "cash_due")?;
    validate_f64_non_negative(row.principal_due, "principal_due")?;
    validate_f64_non_negative(row.refinancing, "refinancing")?;
    require_with(row.refinancing <= row.principal_due, || {
        "dedicated refinancing exceeds principal due".into()
    })?;

    // Use the published decimal boundary for both the test and its replay.
    // A second division in binary can round equality into a breach, or a
    // genuine shortfall into equality. Preserve the side of the boundary
    // even for adjacent representable EBITDA values.
    let ebitda_boundary = boundary(row.debt, limit, currency)?;
    let ebitda_headroom = match row.ebitda.zip(ebitda_boundary) {
        Some((e, b)) => Some(
            Money::new(e, currency)?
                .checked_sub(Money::new(b, currency)?)?
                .amount(),
        ),
        None => None,
    };
    let leverage = match row.ebitda.filter(|e| *e > 0.0) {
        Some(e) => {
            let ratio = require_finite_f64(row.debt / e, "leverage")?;
            Some(match ebitda_headroom {
                Some(0.0) => limit,
                Some(h) if h < 0.0 => ratio.max(limit.next_up()),
                Some(_) => ratio.min(limit.next_down()),
                None => ratio,
            })
        }
        None => None,
    };

    // A residual from binary subtraction must not trigger a false shortfall.
    // Cover interest first. Dedicated refinancing can only repay principal.
    let available = Money::new(row.cash_available, currency)?;
    let uses = Money::new(row.cash_due, currency)?;
    let principal = Money::new(row.principal_due, currency)?;
    let refinancing = Money::new(row.refinancing, currency)?;
    let deficit = principal.checked_sum_exact([uses, available.checked_neg()])?;
    let refinancing_need = deficit.amount().clamp(0.0, row.principal_due);
    // Subtract both ways rather than negating one side: an exact cover then
    // reads as +0.0 in each, never -0.0.
    let cash_shortfall = deficit.checked_sub(refinancing)?.amount().max(0.0);
    let cash_headroom = refinancing.checked_sub(deficit)?.amount();
    let maturity_gap = cash_shortfall.min(principal.checked_sub(refinancing)?.amount());
    Ok(DownsidePeriodResult {
        observation: row.clone(),
        leverage,
        breach: leverage.map(|ratio| ratio > limit),
        ebitda_boundary,
        ebitda_headroom,
        refinancing_need,
        maturity_gap,
        cash_shortfall,
        cash_headroom,
    })
}

// The single-driver root is exact in real arithmetic. Replay the original
// ratio on either side to reject roots lost to underflow or rounding.
fn boundary(debt: f64, limit: f64, currency: Currency) -> Result<Option<f64>> {
    if debt == 0.0 {
        return Ok(None);
    }
    let root = Money::new(debt, currency)?.checked_div_f64(limit)?.amount();
    let probe = f64::EPSILON.sqrt();
    let below = debt / (root * (1.0 - probe));
    let above = debt / (root * (1.0 + probe));
    if !root.is_finite() || !below.is_finite() || !(below > limit && above < limit && above > 0.0) {
        return Err(Error::Validation(
            "cannot bracket the fixed-debt leverage boundary".into(),
        ));
    }
    Ok(Some(root))
}

impl CreditDownside {
    /// Export one row per path and dated period, in `base`, `downside`,
    /// `severe` order and then date order.
    ///
    /// Columns: `path` (`base`, `downside` or `severe`), `run_id`, `date`
    /// (ISO), the path's `pd` (one-year decimal), `expected_loss`, `estate`
    /// and `recovery` (total distributed to the held facilities from the
    /// estate; null without an estate), the period's `debt`, `ebitda`,
    /// `cash_available`, `cash_due`, `principal_due` and `refinancing`
    /// inputs, and its tests `leverage` (turns), `breach`, `ebitda_boundary`,
    /// `ebitda_headroom`, `refinancing_need`, `maturity_gap`,
    /// `cash_shortfall` and `cash_headroom` (signed; negative is the
    /// shortfall). Amounts are in major units of
    /// [`currency`](Self::currency); unavailable measures are null.
    ///
    /// # Errors
    ///
    /// Returns an error if the columns fail table validation.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        type Row<'a> = (&'a str, &'a DownsidePath, &'a DownsidePeriodResult);
        let rows: Vec<Row<'_>> = [
            ("base", &self.base),
            ("downside", &self.downside),
            ("severe", &self.severe),
        ]
        .into_iter()
        .flat_map(|(label, path)| path.periods.iter().map(move |period| (label, path, period)))
        .collect();
        let text = |name: &str, read: fn(&Row<'_>) -> String| {
            TableColumn::new(
                name,
                TableColumnData::String(rows.iter().map(read).collect()),
            )
        };
        let number = |name: &str, read: fn(&Row<'_>) -> Option<f64>| {
            TableColumn::nullable_finite_f64(name, rows.iter().map(read))
        };
        TableEnvelope::new(
            vec![
                text("path", |(label, _, _)| (*label).to_owned()),
                text("run_id", |(_, path, _)| path.run_id.clone()),
                text("date", |(_, _, period)| period.observation.date.to_string()),
                number("pd", |(_, path, _)| path.pd),
                number("expected_loss", |(_, path, _)| path.expected_loss),
                number("estate", |(_, path, _)| path.estate),
                number("recovery", |(_, path, _)| {
                    path.recovery
                        .as_ref()
                        .map(|recovery| recovery.total_recovered.amount())
                }),
                number("debt", |(_, _, period)| Some(period.observation.debt)),
                number("ebitda", |(_, _, period)| period.observation.ebitda),
                number("cash_available", |(_, _, period)| {
                    Some(period.observation.cash_available)
                }),
                number("cash_due", |(_, _, period)| {
                    Some(period.observation.cash_due)
                }),
                number("principal_due", |(_, _, period)| {
                    Some(period.observation.principal_due)
                }),
                number("refinancing", |(_, _, period)| {
                    Some(period.observation.refinancing)
                }),
                number("leverage", |(_, _, period)| period.leverage),
                TableColumn::new(
                    "breach",
                    TableColumnData::NullableBoolean(
                        rows.iter().map(|(_, _, period)| period.breach).collect(),
                    ),
                ),
                number("ebitda_boundary", |(_, _, period)| period.ebitda_boundary),
                number("ebitda_headroom", |(_, _, period)| period.ebitda_headroom),
                number("refinancing_need", |(_, _, period)| {
                    Some(period.refinancing_need)
                }),
                number("maturity_gap", |(_, _, period)| Some(period.maturity_gap)),
                number("cash_shortfall", |(_, _, period)| {
                    Some(period.cash_shortfall)
                }),
                number("cash_headroom", |(_, _, period)| Some(period.cash_headroom)),
            ],
            Default::default(),
        )
    }
}
