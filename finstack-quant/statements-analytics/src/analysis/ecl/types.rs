//! Core types for ECL / IFRS 9 / CECL computation.
//!
//! This module defines the fundamental data structures used throughout the ECL
//! framework:
//!
//! - [`Stage`] -- IFRS 9 impairment stage classification
//! - [`Exposure`] -- a single credit exposure at a reporting date
//! - [`QualitativeFlags`] -- qualitative SICR triggers
//! - [`PdTermStructure`] -- concrete PD curve source enum (`RawPdCurve` or `RatingPdMap`)
//! - [`RawPdCurve`] -- user-supplied PD term structure with linear interpolation
//! - [`RatingPdMap`] -- rating-keyed map of [`RawPdCurve`] values

use finstack_quant_core::math::interp::{ExtrapolationPolicy, Interpolator, LinearStrategy};
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_models::credit::lgd::{CreditConversionFactor, EadCalculator};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Basel IRB standardized credit-conversion factor for revolving facilities
/// (75%). Default [`Exposure::ccf`].
pub const DEFAULT_REVOLVER_CCF: f64 = 0.75;

fn default_revolver_ccf() -> f64 {
    DEFAULT_REVOLVER_CCF
}

/// IFRS 9 impairment stage for a credit exposure.
///
/// Under IFRS 9, financial instruments are classified into three stages that
/// determine the ECL measurement horizon:
///
/// - **Stage 1**: 12-month ECL (no significant increase in credit risk)
/// - **Stage 2**: Lifetime ECL (significant increase in credit risk detected)
/// - **Stage 3**: Lifetime ECL (credit-impaired, objective evidence of default)
///
/// # References
///
/// IFRS 9 Financial Instruments, Section 5.5 -- Impairment. `docs/REFERENCES.md#ifrs-9-impairment`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Performing -- 12-month ECL. No significant increase in credit risk
    /// since initial recognition.
    Stage1,
    /// Underperforming -- lifetime ECL. Significant increase in credit risk
    /// (SICR) detected but not yet credit-impaired.
    Stage2,
    /// Non-performing -- lifetime ECL. Credit-impaired (objective evidence of
    /// default: DPD >= 90, restructuring, etc.).
    Stage3,
}

impl std::fmt::Display for Stage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Stage::Stage1 => write!(f, "Stage 1"),
            Stage::Stage2 => write!(f, "Stage 2"),
            Stage::Stage3 => write!(f, "Stage 3"),
        }
    }
}

/// Qualitative triggers for SICR detection (IFRS 9 B5.5.17) and
/// "unlikely-to-pay" evidence of default (IFRS 9 B5.5.37).
///
/// These flags represent non-quantitative indicators. SICR flags
/// (`watchlist`, `forbearance`, `adverse_conditions`, `custom`) may
/// trigger a Stage 2 classification. The `default_evidence` flags
/// (`bankruptcy`, `distressed_modification`, `cross_default`,
/// `other_default_evidence`) represent objective evidence of default
/// and should trigger Stage 3 independently of the 90-DPD backstop.
///
/// Every field may be omitted from the serde document: an omitted flag is
/// off and an omitted list is empty, so `{}` (the [`Default`]) carries no
/// flags. Unknown keys are rejected, so a misspelt flag is an error rather
/// than a silently dropped trigger.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(default, deny_unknown_fields)]
pub struct QualitativeFlags {
    /// On internal watchlist.
    pub watchlist: bool,
    /// Forbearance or concession granted. Under IFRS 9 forbearance is
    /// at minimum a SICR trigger; distressed modifications (deep
    /// concessions such as haircut, maturity extension with NPV loss)
    /// are tracked separately under `distressed_modification` and
    /// trigger Stage 3.
    pub forbearance: bool,
    /// Significant adverse change in business or financial conditions.
    pub adverse_conditions: bool,
    /// Custom user-defined SICR flags (e.g., sector-specific triggers).
    pub custom: Vec<String>,

    // --- Objective evidence of default / "unlikely to pay" (Stage 3) ---
    /// Obligor has filed or is subject to bankruptcy / insolvency
    /// proceedings. Non-rebuttable Stage 3 trigger.
    pub bankruptcy: bool,
    /// Distressed restructuring / modification with material NPV loss
    /// to the lender. IFRS 9 B5.5.37(e) / EBA GL on default.
    pub distressed_modification: bool,
    /// Cross-default has been triggered on another obligation of the
    /// same obligor.
    pub cross_default: bool,
    /// Custom user-defined Stage 3 default-evidence flags.
    pub other_default_evidence: Vec<String>,
}

impl QualitativeFlags {
    /// Returns `true` if any SICR (Stage 2) qualitative flag is active.
    ///
    /// Note: this does not include the default-evidence flags. Use
    /// [`QualitativeFlags::has_default_evidence`] for Stage 3 triggers.
    pub fn any_active(&self) -> bool {
        self.watchlist || self.forbearance || self.adverse_conditions || !self.custom.is_empty()
    }

    /// Returns the names of all active SICR flags (for audit trail).
    pub fn active_flags(&self) -> Vec<String> {
        let mut flags = Vec::new();
        if self.watchlist {
            flags.push("watchlist".to_string());
        }
        if self.forbearance {
            flags.push("forbearance".to_string());
        }
        if self.adverse_conditions {
            flags.push("adverse_conditions".to_string());
        }
        for c in &self.custom {
            flags.push(c.clone());
        }
        flags
    }

    /// Returns `true` if any objective evidence of default (Stage 3) is
    /// flagged. Corresponds to IFRS 9 B5.5.37 "unlikely-to-pay"
    /// indicators.
    pub fn has_default_evidence(&self) -> bool {
        self.bankruptcy
            || self.distressed_modification
            || self.cross_default
            || !self.other_default_evidence.is_empty()
    }

    /// Returns the names of all active default-evidence flags.
    pub fn active_default_evidence(&self) -> Vec<String> {
        let mut flags = Vec::new();
        if self.bankruptcy {
            flags.push("bankruptcy".to_string());
        }
        if self.distressed_modification {
            flags.push("distressed_modification".to_string());
        }
        if self.cross_default {
            flags.push("cross_default".to_string());
        }
        for c in &self.other_default_evidence {
            flags.push(c.clone());
        }
        flags
    }
}

/// Sanity bound on `remaining_maturity_years`.
///
/// The ECL engines allocate one bucket per `bucket_width_years` over the
/// remaining maturity, so an unbounded maturity translates directly into an
/// unbounded bucket allocation. 100 years comfortably covers any real
/// instrument (including perpetuals modelled with a behavioural maturity).
pub const MAX_REMAINING_MATURITY_YEARS: f64 = 100.0;

/// A single credit exposure for ECL computation.
///
/// Represents one instrument or facility at a reporting date. All monetary
/// amounts are in the exposure's base currency (currency conversion is the
/// caller's responsibility).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Exposure {
    /// Unique identifier for the exposure (instrument ID, facility ID, etc.).
    pub id: String,

    /// Segment keys for portfolio aggregation (product type, geography, rating
    /// bucket, etc.). Empty vec means "unclassified". Default empty.
    #[serde(default)]
    pub segments: Vec<String>,

    /// Outstanding balance (drawn amount) at the reporting date.
    pub ead: f64,

    /// Undrawn commitment at the reporting date, in the same currency as
    /// [`Self::ead`]. Constant across the horizon (no undrawn schedule).
    /// Default `0.0` (fully drawn term loan). EAD is
    /// `drawn + undrawn × ccf` via core `EadCalculator`.
    #[serde(default)]
    pub undrawn: f64,

    /// Credit-conversion factor applied to [`Self::undrawn`], as a decimal
    /// in `[0, 1]`. Default [`DEFAULT_REVOLVER_CCF`] (0.75, Basel IRB
    /// revolver). Unused when `undrawn` is zero.
    #[serde(default = "default_revolver_ccf")]
    pub ccf: f64,

    /// Effective interest rate (annualized, decimal). Used as the IFRS 9
    /// discount rate. Example: 0.05 = 5%.
    pub eir: f64,

    /// Remaining maturity in years from reporting date. For revolving
    /// facilities, use behavioural maturity.
    pub remaining_maturity_years: f64,

    /// Loss given default (decimal, 0..1). Can be point-in-time or
    /// downturn LGD depending on methodology. For credit-impaired exposures,
    /// this is the undiscounted fraction lost: recovery at the configured
    /// horizon is `(1 - lgd) * ead_at(0)`; the engine discounts recovery once.
    pub lgd: f64,

    /// Current days past due (DPD). Used for backstop staging triggers.
    /// Default `0` (performing, not past due).
    #[serde(default)]
    pub days_past_due: u32,

    /// Current rating label (must match the `PdTermStructure` scale).
    /// `None` if the exposure is unrated.
    pub current_rating: Option<String>,

    /// Rating at origination (initial recognition). Used for SICR delta PD
    /// comparison. `None` disables the PD delta trigger.
    pub origination_rating: Option<String>,

    /// Qualitative flags that can trigger Stage 2 classification.
    /// Default: no flags ([`QualitativeFlags::default`]).
    #[serde(default)]
    pub qualitative_flags: QualitativeFlags,

    /// Number of consecutive performing periods since last Stage 2/3
    /// classification. Used for curing logic. Default `0` (no cure history).
    #[serde(default)]
    pub consecutive_performing_periods: u32,

    /// Previous reporting period's stage (for migration tracking).
    pub previous_stage: Option<Stage>,

    /// Optional EAD amortization profile as `(time_years, ead)` knots.
    ///
    /// When present, the ECL engines evaluate EAD at each bucket midpoint by
    /// linear interpolation between knots with flat extrapolation at both
    /// ends. When `None`, the constant [`Exposure::ead`] is used for every
    /// bucket. Knot times must be strictly increasing, finite, and
    /// non-negative; EAD values must be finite and non-negative.
    pub ead_schedule: Option<Vec<(f64, f64)>>,
}

impl Exposure {
    /// Project the reporting exposure into one ordered table row.
    ///
    /// Drawn EAD and undrawn commitment are amounts in the exposure currency;
    /// CCF, LGD and EIR are decimal ratios. Remaining maturity is in years and
    /// past due is in days. Unknown ratings are null.
    ///
    /// # Errors
    ///
    /// Returns an error if the projected columns fail table-envelope validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let float = |name, value| TableColumn::new(name, TableColumnData::Float64(vec![value]));
        let columns = vec![
            TableColumn::new("id", TableColumnData::String(vec![self.id.clone()])),
            float("ead", self.ead),
            float("undrawn", self.undrawn),
            float("ccf", self.ccf),
            float("lgd", self.lgd),
            float("eir", self.eir),
            float("remaining_maturity_years", self.remaining_maturity_years),
            TableColumn::new(
                "days_past_due",
                TableColumnData::Int64(vec![i64::from(self.days_past_due)]),
            ),
            TableColumn::new(
                "current_rating",
                TableColumnData::NullableString(vec![self.current_rating.clone()]),
            ),
            TableColumn::new(
                "origination_rating",
                TableColumnData::NullableString(vec![self.origination_rating.clone()]),
            ),
        ];
        TableEnvelope::new(columns, Default::default())
    }

    /// Validate that the exposure's numeric invariants hold before it enters
    /// the ECL engine.
    ///
    /// The ECL engine assumes:
    ///
    /// - `ead >= 0` (signed EAD is not a modelled concept here)
    /// - `undrawn >= 0` and finite
    /// - `ccf` ∈ \[0, 1\] and finite
    /// - `eir` is finite and non-negative (discount factors must be well-defined)
    /// - `lgd` ∈ \[0, 1\]
    /// - `remaining_maturity_years >= 0` and finite
    ///
    /// Running ECL on violating inputs would either produce silently wrong
    /// numbers (negative EAD flips the sign of the ECL, out-of-range LGD
    /// distorts severity) or NaN/Inf via the discounting step.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` with a descriptive message if any invariant
    /// is violated.
    pub fn validate(&self) -> Result<()> {
        if !self.ead.is_finite() || self.ead < 0.0 {
            return Err(Error::Validation(format!(
                "Exposure '{}': EAD must be finite and non-negative (got {})",
                self.id, self.ead
            )));
        }
        if !self.undrawn.is_finite() || self.undrawn < 0.0 {
            return Err(Error::Validation(format!(
                "Exposure '{}': undrawn must be finite and non-negative (got {})",
                self.id, self.undrawn
            )));
        }
        if !self.ccf.is_finite() || !(0.0..=1.0).contains(&self.ccf) {
            return Err(Error::Validation(format!(
                "Exposure '{}': CCF must be finite and in [0, 1] (got {})",
                self.id, self.ccf
            )));
        }
        if !self.eir.is_finite() || self.eir < 0.0 {
            return Err(Error::Validation(format!(
                "Exposure '{}': EIR must be finite and non-negative (got {})",
                self.id, self.eir
            )));
        }
        if !self.lgd.is_finite() || !(0.0..=1.0).contains(&self.lgd) {
            return Err(Error::Validation(format!(
                "Exposure '{}': LGD must be finite and in [0, 1] (got {})",
                self.id, self.lgd
            )));
        }
        if !self.remaining_maturity_years.is_finite() || self.remaining_maturity_years < 0.0 {
            return Err(Error::Validation(format!(
                "Exposure '{}': remaining maturity must be finite and non-negative (got {})",
                self.id, self.remaining_maturity_years
            )));
        }
        if self.remaining_maturity_years > MAX_REMAINING_MATURITY_YEARS {
            return Err(Error::Validation(format!(
                "Exposure '{}': remaining maturity must be <= {MAX_REMAINING_MATURITY_YEARS} \
                 years (got {})",
                self.id, self.remaining_maturity_years
            )));
        }
        if let Some(schedule) = &self.ead_schedule {
            if schedule.is_empty() {
                return Err(Error::Validation(format!(
                    "Exposure '{}': ead_schedule must not be empty when present",
                    self.id
                )));
            }
            let mut prev_t = f64::NEG_INFINITY;
            for &(t, ead) in schedule {
                if !t.is_finite() || t < 0.0 {
                    return Err(Error::Validation(format!(
                        "Exposure '{}': ead_schedule times must be finite and non-negative \
                         (got {t})",
                        self.id
                    )));
                }
                if t <= prev_t {
                    return Err(Error::Validation(format!(
                        "Exposure '{}': ead_schedule times must be strictly increasing \
                         (got {t} after {prev_t})",
                        self.id
                    )));
                }
                if !ead.is_finite() || ead < 0.0 {
                    return Err(Error::Validation(format!(
                        "Exposure '{}': ead_schedule EAD values must be finite and \
                         non-negative (got {ead} at t={t})",
                        self.id
                    )));
                }
                prev_t = t;
            }
            if schedule.len() >= 2 {
                let (times, eads): (Vec<f64>, Vec<f64>) = schedule.iter().copied().unzip();
                Interpolator::<LinearStrategy>::new(
                    times.into_boxed_slice(),
                    eads.into_boxed_slice(),
                    ExtrapolationPolicy::Flat,
                )?;
            }
        }
        Ok(())
    }

    /// EAD at time `t` (years from the reporting date).
    ///
    /// Drawn amount is interpolated over [`Exposure::ead_schedule`] with
    /// flat extrapolation when a schedule is present; otherwise the
    /// constant [`Exposure::ead`] is used. The priced EAD is
    /// `EadCalculator::new` from models: term loans with
    /// `undrawn = 0` keep EAD equal to drawn.
    ///
    /// # Arguments
    ///
    /// * `t` - Time in years from the reporting date at which the drawn
    ///   balance is interpolated from [`Self::ead_schedule`], or at which
    ///   the constant [`Self::ead`] is used when no schedule is present.
    ///
    /// # Errors
    ///
    /// Returns an error when `drawn`, [`Self::undrawn`], or [`Self::ccf`]
    /// violate the core `EadCalculator` invariants (non-finite or negative
    /// amounts, CCF outside `[0, 1]`).
    pub(crate) fn ead_at(&self, t: f64) -> Result<f64> {
        let drawn = match &self.ead_schedule {
            Some(schedule) if !schedule.is_empty() => {
                if schedule.len() == 1 {
                    schedule[0].1
                } else {
                    let (times, eads): (Vec<f64>, Vec<f64>) = schedule.iter().copied().unzip();
                    let interp = Interpolator::<LinearStrategy>::new(
                        times.into_boxed_slice(),
                        eads.into_boxed_slice(),
                        ExtrapolationPolicy::Flat,
                    )?;
                    interp.interp(t)?
                }
            }
            _ => self.ead,
        };
        Ok(EadCalculator::new(drawn, self.undrawn, CreditConversionFactor::new(self.ccf)?)?.ead())
    }
}

/// Concrete PD term structure source for IFRS 9 and CECL calculations.
///
/// Wraps either a single rating-labelled [`RawPdCurve`] or a rating-keyed
/// [`RatingPdMap`].
///
/// # Contract
///
/// - `cumulative_pd` returns values in \[0, 1\], monotonically non-decreasing in `t`.
/// - `marginal_pd` returns values in \[0, 1\].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum PdTermStructure {
    /// Single rating-labelled cumulative PD curve.
    Curve(RawPdCurve),
    /// Rating-keyed map of cumulative PD curves.
    ByRating(RatingPdMap),
}

impl From<RawPdCurve> for PdTermStructure {
    fn from(curve: RawPdCurve) -> Self {
        Self::Curve(curve)
    }
}

impl From<RatingPdMap> for PdTermStructure {
    fn from(map: RatingPdMap) -> Self {
        Self::ByRating(map)
    }
}

impl PdTermStructure {
    /// Cumulative probability of default by time `t` (in years) for the
    /// given rating state. Returns a value in \[0, 1\].
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating label on this source's scale. Must match a
    ///   curve this source can resolve.
    /// * `t` - Horizon in years from this source's snapshot date; must be finite
    ///   and non-negative. Current-risk curves are anchored at reporting,
    ///   while retained origination curves are anchored at initial recognition.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `rating` is unknown or `t` is non-finite.
    pub fn cumulative_pd(&self, rating: &str, t: f64) -> Result<f64> {
        match self {
            Self::Curve(curve) => curve.cumulative_pd(rating, t),
            Self::ByRating(map) => map.cumulative_pd(rating, t),
        }
    }

    /// Returns `true` when this source has a curve for `rating`.
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating label to test for membership on this source.
    #[must_use]
    pub fn contains_rating(&self, rating: &str) -> bool {
        match self {
            Self::Curve(curve) => curve.contains_rating(rating),
            Self::ByRating(map) => map.contains_rating(rating),
        }
    }

    /// Return published curve knots used to split the loss integration grid.
    ///
    /// # Arguments
    ///
    /// * `rating` - Label on the declared credit scale for the reporting-date cumulative curve.
    #[must_use]
    pub fn knots(&self, rating: &str) -> Option<&[(f64, f64)]> {
        match self {
            Self::Curve(curve) => curve.knots(rating),
            Self::ByRating(map) => map.knots(rating),
        }
    }

    /// Marginal (forward) PD for the interval `(t1, t2]`, conditional on
    /// survival to `t1`.
    ///
    /// When `S(t1) <= 0` (already in the absorbing default state at `t1`),
    /// the conditional probability of *additional* default in `(t1, t2]` is
    /// **0**, not 1.
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating label on this source's scale.
    /// * `t1` - Interval start time in years; must be finite and non-negative.
    /// * `t2` - Interval end time in years; must be finite and `>= t1`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if the lookup fails or cumulative PDs are
    /// outside `[0, 1]` or decreasing.
    pub fn marginal_pd(&self, rating: &str, t1: f64, t2: f64) -> Result<f64> {
        marginal_pd_from_cumulative(
            self.cumulative_pd(rating, t1)?,
            self.cumulative_pd(rating, t2)?,
        )
    }
}

fn marginal_pd_from_cumulative(pd1: f64, pd2: f64) -> Result<f64> {
    let s1 = 1.0 - pd1;
    let s2 = 1.0 - pd2;
    if !(0.0..=1.0).contains(&s1) || !(0.0..=s1).contains(&s2) {
        return Err(Error::Validation(
            "PD source must return finite non-decreasing probabilities in [0, 1]".into(),
        ));
    }
    if s1 <= 0.0 {
        return Ok(0.0);
    }
    Ok(1.0 - s2 / s1)
}

/// Raw user-supplied PD term structure with linear interpolation.
///
/// Use this when you have a discrete set of cumulative PD observations
/// (e.g., from internal rating model output) rather than a parametric
/// hazard curve or transition matrix.
///
/// # Interpolation
///
/// - Knots must be sorted by time and monotonically increasing in PD.
/// - For `t` before the first knot, cumulative PD is 0.
/// - For `t` after the last knot, cumulative PD is flat-extrapolated.
/// - Between knots, linear interpolation is applied.
///
/// # Deserialization
///
/// Deserialization is validating: JSON inputs go through the same invariant
/// checks as [`RawPdCurve::new`] (first knot at `(0.0, 0.0)`, strictly
/// increasing times, monotone PDs in `[0, 1]`) and unknown fields are
/// rejected.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "RawPdCurveData")]
pub struct RawPdCurve {
    /// Rating label this curve applies to.
    pub(super) rating: String,
    /// (time_years, cumulative_pd) knots, sorted by time, monotonically increasing.
    pub(super) knots: Vec<(f64, f64)>,
    /// Pre-validated flat-extrapolated linear interpolator over `knots`.
    #[serde(skip)]
    #[cfg_attr(feature = "json-schema", schemars(skip))]
    interp: Interpolator<LinearStrategy>,
}

/// Serde shadow type that routes `RawPdCurve` deserialization through
/// [`RawPdCurve::new`] so JSON inputs cannot bypass the curve invariants.
#[derive(Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct RawPdCurveData {
    rating: String,
    knots: Vec<(f64, f64)>,
}

impl TryFrom<RawPdCurveData> for RawPdCurve {
    type Error = Error;

    fn try_from(data: RawPdCurveData) -> Result<Self> {
        RawPdCurve::new(data.rating, data.knots)
    }
}

impl RawPdCurve {
    /// Create a new `RawPdCurve`, validating the `PdTermStructure` contract:
    ///
    /// 1. First knot anchored at `(0.0, 0.0)` so cumulative PD is 0 at t=0
    ///    (matches the module-level contract and the "PD is 0 before first
    ///    knot" guarantee).
    /// 2. Knot times strictly increasing.
    /// 3. Cumulative PDs monotonically non-decreasing and in `[0, 1]`.
    ///
    /// # Errors
    ///
    /// Returns an error for fewer than two knots, an unanchored first knot,
    /// non-increasing times, non-finite values, or cumulative probabilities
    /// that decrease or fall outside `[0, 1]`.
    ///
    /// # Arguments
    ///
    /// * `rating` - Credit-rating label resolved against the active rating scale.
    /// * `knots` - Knots used by the algorithm, subject to the enclosing type invariants and documented units.
    pub fn new(rating: impl Into<String>, knots: Vec<(f64, f64)>) -> Result<Self> {
        if knots.len() < 2 {
            return Err(InputError::TooFewPoints.into());
        }
        let (t0, pd0) = knots[0];
        if t0 != 0.0 || pd0 != 0.0 {
            return Err(Error::Validation(format!(
                "RawPdCurve: first knot must be (0.0, 0.0), got ({t0}, {pd0})"
            )));
        }
        for window in knots.windows(2) {
            let (t_prev, pd_prev) = window[0];
            let (t_curr, pd_curr) = window[1];
            if !t_curr.is_finite() || t_curr <= t_prev {
                return Err(InputError::NonMonotonicKnots.into());
            }
            if pd_curr < pd_prev {
                return Err(Error::Validation(format!(
                    "RawPdCurve: cumulative PD must be non-decreasing, \
                     got ({t_prev}, {pd_prev}) -> ({t_curr}, {pd_curr})"
                )));
            }
            if !(0.0..=1.0).contains(&pd_curr) {
                return Err(Error::Validation(format!(
                    "RawPdCurve: cumulative PD must be in [0, 1], got {pd_curr} at t={t_curr}"
                )));
            }
        }
        let (times, pds): (Vec<f64>, Vec<f64>) = knots.iter().copied().unzip();
        let interp = Interpolator::<LinearStrategy>::new(
            times.into_boxed_slice(),
            pds.into_boxed_slice(),
            ExtrapolationPolicy::Flat,
        )?;
        Ok(Self {
            rating: rating.into(),
            knots,
            interp,
        })
    }

    /// Anchor a cumulative-PD knot vector at `(0.0, 0.0)`.
    ///
    /// Prepends the `(0.0, 0.0)` knot required by [`RawPdCurve::new`] when the
    /// caller-supplied schedule starts after `t = 0`; schedules that already
    /// include a `t = 0` knot are returned unchanged. This is the canonical
    /// convenience for host bindings that accept user PD schedules without
    /// forcing callers to spell out the zero anchor.
    #[must_use]
    pub fn anchor_knots(knots: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
        match knots.first() {
            Some(&(t0, _)) if t0 > 0.0 => {
                let mut anchored = Vec::with_capacity(knots.len() + 1);
                anchored.push((0.0, 0.0));
                anchored.extend(knots);
                anchored
            }
            _ => knots,
        }
    }
    /// Cumulative probability of default by horizon `t` (in years) for `rating`.
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating label expected to match this curve's rating.
    /// * `t` - Horizon in years from the curve's snapshot date; must be finite.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `rating` does not match or `t` is non-finite.
    pub fn cumulative_pd(&self, rating: &str, t: f64) -> Result<f64> {
        if rating != self.rating {
            return Err(Error::Validation(format!(
                "RawPdCurve is for rating '{}', got '{}'",
                self.rating, rating
            )));
        }
        if !t.is_finite() {
            return Err(Error::Validation(format!(
                "RawPdCurve: horizon t must be finite (got {t})"
            )));
        }
        self.interp.interp(t)
    }

    /// Return published curve knots when `rating` matches this curve.
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating label to match against this curve.
    #[must_use]
    pub fn knots(&self, rating: &str) -> Option<&[(f64, f64)]> {
        (rating == self.rating).then_some(&self.knots)
    }

    /// Returns `true` when `rating` matches this curve's rating label.
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating label to test.
    #[must_use]
    pub fn contains_rating(&self, rating: &str) -> bool {
        rating == self.rating
    }

    /// Marginal (forward) PD for `(t1, t2]` conditional on survival to `t1`.
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating label expected to match this curve's rating.
    /// * `t1` - Interval start time in years.
    /// * `t2` - Interval end time in years.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `rating` does not match or times are non-finite.
    pub fn marginal_pd(&self, rating: &str, t1: f64, t2: f64) -> Result<f64> {
        marginal_pd_from_cumulative(
            self.cumulative_pd(rating, t1)?,
            self.cumulative_pd(rating, t2)?,
        )
    }
}

/// Rating-keyed map of cumulative PD curves.
///
/// Wrappable in [`PdTermStructure::ByRating`] to look up [`Self::curves`] with
/// the requested rating label. Use this when SICR and ECL need distinct
/// origination and current rating curves. A supplied rating absent from the
/// map is an error for both staging and ECL lookup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RatingPdMap {
    /// Cumulative PD curves keyed by the rating label
    /// [`PdTermStructure::cumulative_pd`] looks up. Lookup uses the map
    /// key; the curve's own rating label need not match the key.
    pub curves: IndexMap<String, RawPdCurve>,
}

impl RatingPdMap {
    /// Create a rating-keyed PD map.
    ///
    /// # Arguments
    ///
    /// * `curves` - Cumulative PD curves keyed by rating label. Each key
    ///   is the rating used by [`PdTermStructure::cumulative_pd`]. An
    ///   empty map is valid; every lookup then reports a missing rating.
    #[must_use]
    pub fn new(curves: IndexMap<String, RawPdCurve>) -> Self {
        Self { curves }
    }

    /// Cumulative probability of default by horizon `t` (in years) for `rating`.
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating key to look up in [`Self::curves`].
    /// * `t` - Horizon in years; must be finite.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `rating` is missing or `t` is non-finite.
    pub fn cumulative_pd(&self, rating: &str, t: f64) -> Result<f64> {
        let curve = self.curves.get(rating).ok_or_else(|| {
            Error::Validation(format!("RatingPdMap has no curve for rating '{rating}'"))
        })?;
        if !t.is_finite() {
            return Err(Error::Validation(format!(
                "RatingPdMap: horizon t must be finite (got {t})"
            )));
        }
        curve.interp.interp(t)
    }

    /// Return published curve knots for `rating`, if present in [`Self::curves`].
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating key to look up.
    #[must_use]
    pub fn knots(&self, rating: &str) -> Option<&[(f64, f64)]> {
        self.curves.get(rating).map(|curve| curve.knots.as_slice())
    }

    /// Returns `true` when [`Self::curves`] contains `rating`.
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating key to test.
    #[must_use]
    pub fn contains_rating(&self, rating: &str) -> bool {
        self.curves.contains_key(rating)
    }

    /// Marginal (forward) PD for `(t1, t2]` conditional on survival to `t1`.
    ///
    /// # Arguments
    ///
    /// * `rating` - Rating key to look up in [`Self::curves`].
    /// * `t1` - Interval start time in years.
    /// * `t2` - Interval end time in years.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `rating` is missing or times are non-finite.
    pub fn marginal_pd(&self, rating: &str, t1: f64, t2: f64) -> Result<f64> {
        marginal_pd_from_cumulative(
            self.cumulative_pd(rating, t1)?,
            self.cumulative_pd(rating, t2)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposure_counters_default_to_performing_when_omitted() {
        let exposure: Exposure = serde_json::from_value(serde_json::json!({
            "id": "loan",
            "segments": [],
            "ead": 100.0,
            "eir": 0.05,
            "remaining_maturity_years": 1.0,
            "lgd": 0.4,
            "current_rating": null,
            "origination_rating": null,
            "qualitative_flags": serde_json::to_value(QualitativeFlags::default()).unwrap(),
            "previous_stage": null,
            "ead_schedule": null
        }))
        .unwrap();
        assert_eq!(exposure.days_past_due, 0);
        assert_eq!(exposure.consecutive_performing_periods, 0);
    }

    #[test]
    fn test_stage_display() {
        assert_eq!(format!("{}", Stage::Stage1), "Stage 1");
        assert_eq!(format!("{}", Stage::Stage2), "Stage 2");
        assert_eq!(format!("{}", Stage::Stage3), "Stage 3");
    }

    #[test]
    fn test_qualitative_flags_none_active() {
        let flags = QualitativeFlags::default();
        assert!(!flags.any_active());
        assert!(flags.active_flags().is_empty());
    }

    #[test]
    fn test_qualitative_flags_some_active() {
        let flags = QualitativeFlags {
            watchlist: true,
            custom: vec!["sector_stress".to_string()],
            ..QualitativeFlags::default()
        };
        assert!(flags.any_active());
        let active = flags.active_flags();
        assert_eq!(active.len(), 2);
        assert!(active.contains(&"watchlist".to_string()));
        assert!(active.contains(&"sector_stress".to_string()));
    }

    #[test]
    fn test_raw_pd_curve_validates_knots() {
        // Too few points
        assert!(RawPdCurve::new("BBB", vec![(0.0, 0.0)]).is_err());
        // First knot must be (0, 0)
        assert!(RawPdCurve::new("BBB", vec![(1.0, 0.02), (2.0, 0.04)]).is_err());
        assert!(RawPdCurve::new("BBB", vec![(0.0, 0.01), (1.0, 0.02)]).is_err());
        // Non-monotonic times
        assert!(RawPdCurve::new("BBB", vec![(0.0, 0.0), (2.0, 0.02), (1.0, 0.04)]).is_err());
        // Non-monotonic cumulative PD
        assert!(RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.05), (2.0, 0.03)]).is_err());
        // Out-of-range PD
        assert!(RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 1.5)]).is_err());
        assert!(RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.02), (2.0, 0.04)]).is_ok());
    }

    #[test]
    fn test_raw_pd_curve_deserialization_validates() {
        // Valid JSON round-trips through RawPdCurve::new.
        let ok: std::result::Result<RawPdCurve, _> =
            serde_json::from_str(r#"{"rating":"BBB","knots":[[0.0,0.0],[1.0,0.02]]}"#);
        assert!(ok.is_ok());

        // Invalid knots cannot bypass new() via JSON.
        let bad: std::result::Result<RawPdCurve, _> =
            serde_json::from_str(r#"{"rating":"BBB","knots":[[0.0,0.0],[1.0,1.5]]}"#);
        assert!(bad.is_err());

        // Unknown fields are rejected.
        let unknown: std::result::Result<RawPdCurve, _> =
            serde_json::from_str(r#"{"rating":"BBB","knots":[[0.0,0.0],[1.0,0.02]],"extra":1}"#);
        assert!(unknown.is_err());
    }

    #[test]
    fn test_exposure_deserialization_strict_and_defaults() {
        let json = r#"{
            "id": "E1", "segments": [], "ead": 100.0, "eir": 0.05,
            "remaining_maturity_years": 2.0, "lgd": 0.4, "days_past_due": 0,
            "current_rating": null, "origination_rating": null,
            "qualitative_flags": {
                "watchlist": false, "forbearance": false, "adverse_conditions": false,
                "custom": [], "bankruptcy": false, "distressed_modification": false,
                "cross_default": false, "other_default_evidence": []
            },
            "consecutive_performing_periods": 0, "previous_stage": null
        }"#;
        // ead_schedule is an optional part of the canonical exposure shape.
        let exposure: Exposure = serde_json::from_str(json).unwrap();
        assert!(exposure.ead_schedule.is_none());
        assert_eq!(exposure.undrawn, 0.0);
        assert!((exposure.ccf - DEFAULT_REVOLVER_CCF).abs() < 1e-12);

        // Unknown fields are rejected.
        let unknown = json.replacen("\"id\": \"E1\",", "\"id\": \"E1\", \"bogus\": 1,", 1);
        let result: std::result::Result<Exposure, _> = serde_json::from_str(&unknown);
        assert!(result.is_err());
    }

    #[test]
    fn test_exposure_validate_maturity_bound_and_ead_schedule() {
        let mut exposure: Exposure = Exposure {
            id: "E1".to_string(),
            segments: vec![],
            ead: 100.0,
            eir: 0.05,
            remaining_maturity_years: 2.0,
            lgd: 0.4,
            days_past_due: 0,
            current_rating: None,
            origination_rating: None,
            qualitative_flags: QualitativeFlags::default(),
            consecutive_performing_periods: 0,
            previous_stage: None,
            ead_schedule: None,
            undrawn: 0.0,
            ccf: DEFAULT_REVOLVER_CCF,
        };
        assert!(exposure.validate().is_ok());

        exposure.remaining_maturity_years = MAX_REMAINING_MATURITY_YEARS + 1.0;
        assert!(exposure.validate().is_err());
        exposure.remaining_maturity_years = 2.0;

        // Valid schedule + interpolation behaviour.
        exposure.ead_schedule = Some(vec![(0.0, 100.0), (2.0, 0.0)]);
        assert!(exposure.validate().is_ok());
        assert!((exposure.ead_at(1.0).unwrap() - 50.0).abs() < 1e-12);
        assert!((exposure.ead_at(5.0).unwrap() - 0.0).abs() < 1e-12); // flat extrapolation

        // Non-increasing times rejected.
        exposure.ead_schedule = Some(vec![(1.0, 100.0), (1.0, 50.0)]);
        assert!(exposure.validate().is_err());

        // Negative EAD rejected.
        exposure.ead_schedule = Some(vec![(0.0, -1.0)]);
        assert!(exposure.validate().is_err());

        // Empty schedule rejected.
        exposure.ead_schedule = Some(vec![]);
        assert!(exposure.validate().is_err());
        exposure.ead_schedule = None;

        exposure.undrawn = -1.0;
        assert!(exposure.validate().is_err());
        exposure.undrawn = 400_000.0;
        exposure.ccf = 1.5;
        assert!(exposure.validate().is_err());
        exposure.ccf = 0.75;
        assert!(exposure.validate().is_ok());
    }

    #[test]
    fn test_ead_revolver_adds_undrawn_times_ccf() {
        let exposure = Exposure {
            id: "R1".to_string(),
            segments: vec![],
            ead: 1_000_000.0,
            undrawn: 400_000.0,
            ccf: 0.75,
            eir: 0.0,
            remaining_maturity_years: 1.0,
            lgd: 0.4,
            days_past_due: 0,
            current_rating: None,
            origination_rating: None,
            qualitative_flags: QualitativeFlags::default(),
            consecutive_performing_periods: 0,
            previous_stage: None,
            ead_schedule: None,
        };
        // 1_000_000 + 400_000 × 0.75 = 1_300_000
        assert!((exposure.ead_at(0.0).unwrap() - 1_300_000.0).abs() < 1e-12);
    }

    #[test]
    fn test_rating_pd_map_lookup() {
        let map = RatingPdMap::new(IndexMap::from([(
            "BBB".to_string(),
            RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.02)]).unwrap(),
        )]));
        assert!(map.contains_rating("BBB"));
        assert!(!map.contains_rating("A"));
        assert!((map.cumulative_pd("BBB", 1.0).unwrap() - 0.02).abs() < 1e-12);
        assert!(map.cumulative_pd("A", 1.0).is_err());
    }

    #[test]
    fn test_ead_schedule_flat_extrapolation_matches_expected_curve() {
        let exposure = Exposure {
            id: "EAD-SCHED".to_string(),
            segments: vec![],
            ead: 1.0,
            undrawn: 0.0,
            ccf: DEFAULT_REVOLVER_CCF,
            eir: 0.0,
            remaining_maturity_years: 10.0,
            lgd: 0.4,
            days_past_due: 0,
            current_rating: None,
            origination_rating: None,
            qualitative_flags: QualitativeFlags::default(),
            consecutive_performing_periods: 0,
            previous_stage: None,
            ead_schedule: Some(vec![(1.0, 0.02), (2.0, 0.05), (5.0, 0.12)]),
        };
        assert!((exposure.ead_at(0.5).unwrap() - 0.02).abs() < 1e-10);
        assert!((exposure.ead_at(1.0).unwrap() - 0.02).abs() < 1e-10);
        assert!((exposure.ead_at(1.5).unwrap() - 0.035).abs() < 1e-10);
        assert!((exposure.ead_at(2.0).unwrap() - 0.05).abs() < 1e-10);
        assert!((exposure.ead_at(10.0).unwrap() - 0.12).abs() < 1e-10);
    }

    #[test]
    fn test_raw_pd_curve_cumulative_pd() {
        let curve = RawPdCurve::new(
            "BBB",
            vec![(0.0, 0.0), (1.0, 0.02), (2.0, 0.05), (5.0, 0.12)],
        )
        .ok();
        let curve = curve.as_ref().unwrap(); // ok in test
        assert!((curve.cumulative_pd("BBB", 1.5).unwrap() - 0.035).abs() < 1e-10);
        // Wrong rating
        assert!(curve.cumulative_pd("AA", 1.0).is_err());
    }

    #[test]
    fn test_raw_pd_curve_marginal_pd() {
        let curve = RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.02), (2.0, 0.05)]).ok();
        let curve = curve.as_ref().unwrap();
        // Marginal PD from 0 to 1: cumulative goes from 0 to 0.02
        // survival(0) = 1.0, survival(1) = 0.98
        // marginal = 1 - 0.98/1.0 = 0.02
        let mpd = curve.marginal_pd("BBB", 0.0, 1.0).unwrap();
        assert!((mpd - 0.02).abs() < 1e-10);

        // Marginal PD from 1 to 2: survival(1) = 0.98, survival(2) = 0.95
        // marginal = 1 - 0.95/0.98 = 0.030612...
        let mpd = curve.marginal_pd("BBB", 1.0, 2.0).unwrap();
        let expected = 1.0 - 0.95 / 0.98;
        assert!((mpd - expected).abs() < 1e-10);
    }

    #[test]
    fn test_marginal_pd_absorbing_state() {
        // Curve hits full default at t=1. Marginal PD for any subsequent
        // interval must be 0 (already defaulted), not 1 (double-counting).
        let curve = RawPdCurve::new("DEFAULT", vec![(0.0, 0.0), (1.0, 1.0), (2.0, 1.0)]).unwrap();
        assert_eq!(curve.marginal_pd("DEFAULT", 1.0, 2.0).unwrap(), 0.0);
        assert_eq!(curve.marginal_pd("DEFAULT", 1.5, 2.0).unwrap(), 0.0);
    }
}
