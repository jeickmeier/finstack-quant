//! Column projections for margin agreements, calls and regulatory results.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use finstack_quant_core::{Error, Result};

use crate::calculators::{ImResult, VmResult};
use crate::metrics::{ExcessCollateral, Haircut01, MarginFundingCost, MarginUtilization};
use crate::regulatory::frtb::FrtbSbaResult;
use crate::regulatory::sa_ccr::{EadResult, SaCcrTrade};
use crate::types::{
    ConcentrationBreach, CsaSpec, EligibleCollateralSchedule, ImCollateralResult, MarginCall,
};
use crate::xva::mva::{ImProfile, MvaInterval, MvaPoint, MvaResult};
use crate::xva::types::{ExposureBasis, ExposureDiagnostics, ExposureProfile, XvaResult};

fn text(name: impl Into<String>, values: impl IntoIterator<Item = String>) -> TableColumn {
    TableColumn::new(name, TableColumnData::String(values.into_iter().collect()))
}

fn numbers(name: impl Into<String>, values: impl IntoIterator<Item = f64>) -> TableColumn {
    TableColumn::new(name, TableColumnData::Float64(values.into_iter().collect()))
}

fn bools(name: impl Into<String>, values: impl IntoIterator<Item = bool>) -> TableColumn {
    TableColumn::new(name, TableColumnData::Boolean(values.into_iter().collect()))
}

fn ints(name: impl Into<String>, values: impl IntoIterator<Item = i64>) -> TableColumn {
    TableColumn::new(name, TableColumnData::Int64(values.into_iter().collect()))
}

fn dates(name: impl Into<String>, values: impl IntoIterator<Item = Date>) -> TableColumn {
    TableColumn::new(name, TableColumnData::Date(values.into_iter().collect()))
}

fn opt_text(
    name: impl Into<String>,
    values: impl IntoIterator<Item = Option<String>>,
) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableString(values.into_iter().collect()),
    )
}

fn opt_numbers(
    name: impl Into<String>,
    values: impl IntoIterator<Item = Option<f64>>,
) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableFloat64(values.into_iter().collect()),
    )
}

fn opt_bools(
    name: impl Into<String>,
    values: impl IntoIterator<Item = Option<bool>>,
) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableBoolean(values.into_iter().collect()),
    )
}

fn opt_ints(name: impl Into<String>, values: impl IntoIterator<Item = Option<i64>>) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableInt64(values.into_iter().collect()),
    )
}

fn opt_dates(
    name: impl Into<String>,
    values: impl IntoIterator<Item = Option<Date>>,
) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableDate(values.into_iter().collect()),
    )
}

impl MarginCall {
    /// Export calls in their existing order, with civil `Date` columns and major currency units.
    ///
    /// # Arguments
    ///
    /// * `calls` - Issued calls to export. An empty slice yields the same columns
    ///   with no rows.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table column names or lengths are invalid.
    pub fn to_table(calls: &[Self]) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                dates("call_date", calls.iter().map(|c| c.call_date)),
                dates("settlement_date", calls.iter().map(|c| c.settlement_date)),
                text("call_type", calls.iter().map(|c| c.call_type.to_string())),
                numbers("amount", calls.iter().map(|c| c.amount.amount())),
                numbers("mtm_trigger", calls.iter().map(|c| c.mtm_trigger.amount())),
                numbers("threshold", calls.iter().map(|c| c.threshold.amount())),
                numbers("mta_applied", calls.iter().map(|c| c.mta_applied.amount())),
                text(
                    "currency",
                    calls.iter().map(|c| c.amount.currency().to_string()),
                ),
            ],
            Default::default(),
        )
    }
}

impl FrtbSbaResult {
    /// Export the aggregate capital charges and binding correlation scenario as one row.
    ///
    /// Charges use the sensitivity portfolio's reporting currency. The scenario
    /// uses its lowercase wire label.
    ///
    /// # Errors
    ///
    /// Returns an error if the scenario label or table cannot be represented.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                numbers("total", [self.total]),
                numbers("drc", [self.drc]),
                numbers("rrao", [self.rrao]),
                text("binding_scenario", [serde_label(&self.binding_scenario)?]),
            ],
            Default::default(),
        )
    }

    /// Export the binding scenario's charge by component and risk class.
    ///
    /// Rows are grouped by delta, vega, then curvature, in canonical risk-class
    /// order within each component. Charges use the reporting currency.
    ///
    /// # Errors
    ///
    /// Returns an error if a risk-class label or the table cannot be represented.
    pub fn to_breakdown_table(&self) -> Result<TableEnvelope> {
        let mut components = Vec::new();
        let mut risk_classes = Vec::new();
        let mut charges = Vec::new();
        for (component, map) in [
            ("delta", &self.delta_by_risk_class),
            ("vega", &self.vega_by_risk_class),
            ("curvature", &self.curvature_by_risk_class),
        ] {
            for (risk_class, &charge) in map {
                components.push(component.to_owned());
                risk_classes.push(serde_label(risk_class)?);
                charges.push(charge);
            }
        }
        TableEnvelope::new(
            vec![
                text("component", components),
                text("risk_class", risk_classes),
                numbers("charge", charges),
            ],
            Default::default(),
        )
    }

    /// Export scenario charges and identify the binding scenario.
    ///
    /// Rows follow canonical scenario order. Charges use the reporting currency.
    ///
    /// # Errors
    ///
    /// Returns an error if a scenario label or the table cannot be represented.
    pub fn to_scenario_table(&self) -> Result<TableEnvelope> {
        let scenarios = self
            .scenario_charges
            .keys()
            .map(serde_label)
            .collect::<Result<Vec<_>>>()?;
        TableEnvelope::new(
            vec![
                text("scenario", scenarios),
                numbers("charge", self.scenario_charges.values().copied()),
                bools(
                    "binding",
                    self.scenario_charges
                        .keys()
                        .map(|&scenario| scenario == self.binding_scenario),
                ),
            ],
            Default::default(),
        )
    }
}

impl SaCcrTrade {
    /// Export one trade in its regulatory wire vocabulary.
    ///
    /// Date fields are exported as civil `Date` columns, amounts use reporting
    /// currency, and optional option and supervisory fields are null when absent.
    ///
    /// # Errors
    ///
    /// Returns an error if a regulatory label or the table cannot be represented.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let option_type = self.option_type.as_ref().map(serde_label).transpose()?;
        let supervisory_category = self
            .supervisory_category
            .as_ref()
            .map(serde_label)
            .transpose()?;
        TableEnvelope::new(
            vec![
                text("trade_id", [self.trade_id.clone()]),
                text("asset_class", [serde_label(&self.asset_class)?]),
                numbers("notional", [self.notional]),
                dates("start_date", [self.start_date]),
                dates("end_date", [self.end_date]),
                text("underlier", [self.underlier.clone()]),
                text("hedging_set", [self.hedging_set.clone()]),
                numbers("direction", [self.direction]),
                numbers("supervisory_delta", [self.supervisory_delta]),
                numbers("mtm", [self.mtm]),
                bools("is_option", [self.is_option]),
                opt_text("option_type", [option_type]),
                opt_text("supervisory_category", [supervisory_category]),
                opt_dates("option_maturity_date", [self.option_maturity_date]),
            ],
            Default::default(),
        )
    }
}

impl EadResult {
    /// Export EAD, replacement cost, PFE, aggregate add-on, and cap diagnostics
    /// as one row.
    ///
    /// Columns are `ead`, `rc`, `pfe`, `multiplier`, `add_on_aggregate`,
    /// `alpha`, `maturity_factor`, `pre_cap_ead`, `unmargined_cap` (null for
    /// unmargined sets), and `is_capped`. Monetary values use reporting
    /// currency; alpha, multiplier, and the maturity factor are dimensionless.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let mut columns: Vec<TableColumn> = [
            ("ead", self.ead),
            ("rc", self.rc),
            ("pfe", self.pfe),
            ("multiplier", self.multiplier),
            ("add_on_aggregate", self.add_on_aggregate),
            ("alpha", self.alpha),
            ("maturity_factor", self.maturity_factor),
            ("pre_cap_ead", self.pre_cap_ead),
        ]
        .into_iter()
        .map(|(name, value)| numbers(name, [value]))
        .collect();
        columns.push(opt_numbers("unmargined_cap", [self.unmargined_cap]));
        columns.push(bools("is_capped", [self.is_capped]));
        TableEnvelope::new(columns, Default::default())
    }

    /// Export add-ons in reporting currency, in the regulatory asset-class order.
    ///
    /// # Errors
    ///
    /// Returns an error if an asset-class label or the table cannot be represented.
    pub fn to_add_on_table(&self) -> Result<TableEnvelope> {
        let asset_classes = self
            .add_on_by_asset_class
            .keys()
            .map(serde_label)
            .collect::<Result<Vec<_>>>()?;
        TableEnvelope::new(
            vec![
                text("asset_class", asset_classes),
                numbers("add_on", self.add_on_by_asset_class.values().copied()),
            ],
            Default::default(),
        )
    }
}

impl CsaSpec {
    /// Export the CSA's VM and optional IM terms as one row.
    ///
    /// Monetary terms use the agreement currency. VM settlement lag and IM
    /// margin period of risk are in business days. IM columns are null when
    /// the agreement has no IM terms.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let vm = &self.vm_params;
        let im = self.im_params.as_ref();
        TableEnvelope::new(
            vec![
                text("id", [self.id.clone()]),
                text("base_currency", [self.base_currency.to_string()]),
                text("calendar_id", [self.calendar_id.clone()]),
                text(
                    "collateral_curve_id",
                    [self.collateral_curve_id.as_str().to_owned()],
                ),
                numbers("vm_threshold", [vm.threshold.amount()]),
                numbers("vm_mta", [vm.mta.amount()]),
                numbers("vm_rounding", [vm.rounding.amount()]),
                numbers("vm_independent_amount", [vm.independent_amount.amount()]),
                text("vm_frequency", [vm.frequency.to_string()]),
                ints("vm_settlement_lag", [i64::from(vm.settlement_lag)]),
                bools("requires_im", [im.is_some()]),
                opt_text("im_methodology", [im.map(|p| p.methodology.to_string())]),
                opt_ints("im_mpor_days", [im.map(|p| i64::from(p.mpor_days))]),
                opt_numbers("im_threshold", [im.map(|p| p.threshold.amount())]),
                opt_numbers("im_mta", [im.map(|p| p.mta.amount())]),
                opt_bools("im_segregated", [im.map(|p| p.segregated)]),
            ],
            Default::default(),
        )
    }
}

impl EligibleCollateralSchedule {
    /// Export eligible collateral in agreement order.
    ///
    /// Haircuts and concentration limits are decimal fractions. Optional
    /// ratings, remaining maturities and limits are null when absent.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let entries = self.eligible.iter();
        TableEnvelope::new(
            vec![
                text(
                    "asset_class",
                    entries.clone().map(|e| e.asset_class.to_string()),
                ),
                opt_text("min_rating", entries.clone().map(|e| e.min_rating.clone())),
                opt_numbers(
                    "min_remaining_years",
                    entries.clone().map(|e| {
                        e.maturity_constraints
                            .as_ref()
                            .and_then(|m| m.min_remaining_years)
                    }),
                ),
                opt_numbers(
                    "max_remaining_years",
                    entries.clone().map(|e| {
                        e.maturity_constraints
                            .as_ref()
                            .and_then(|m| m.max_remaining_years)
                    }),
                ),
                numbers("haircut", entries.clone().map(|e| e.haircut)),
                numbers(
                    "fx_haircut_addon",
                    entries.clone().map(|e| e.fx_haircut_addon),
                ),
                opt_numbers(
                    "concentration_limit",
                    entries.map(|e| e.concentration_limit),
                ),
            ],
            Default::default(),
        )
    }
}

impl ConcentrationBreach {
    /// Export concentration breaches in their existing order.
    ///
    /// # Arguments
    ///
    /// * `breaches` - Breaches to export, with actual share, cap and excess
    ///   measured as decimal fractions of allocated collateral.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(breaches: &[Self]) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                text(
                    "asset_class",
                    breaches.iter().map(|b| b.asset_class.to_string()),
                ),
                numbers("fraction", breaches.iter().map(|b| b.fraction)),
                numbers("limit", breaches.iter().map(|b| b.limit)),
                numbers("excess", breaches.iter().map(|b| b.excess)),
            ],
            Default::default(),
        )
    }
}

impl XvaResult {
    /// Export stored headline valuation adjustments and exposure diagnostics.
    ///
    /// Amounts use reporting currency. An adjustment that was not computed is
    /// null, whereas present non-finite floats are preserved distinctly from
    /// null. The table reads the reported total and effective EPE directly.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                numbers("cva", [self.cva]),
                opt_numbers("dva", [self.dva]),
                opt_numbers("fva", [self.fva]),
                opt_numbers("mva", [self.mva]),
                numbers("total_xva", [self.total_xva]),
                numbers("max_epe", [self.max_epe]),
                numbers("effective_epe", [self.effective_epe]),
            ],
            Default::default(),
        )
    }

    /// Export the aligned EPE, ENE, and effective-EPE profiles as a columnar table.
    ///
    /// Times are year fractions from the valuation cut and exposure values are
    /// in reporting currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error if profile series lengths or time grids
    /// disagree, any timestamp is non-finite, or the table columns cannot be
    /// constructed.
    pub fn to_profiles_table(&self) -> Result<TableEnvelope> {
        let (times, epe_vals): (Vec<f64>, Vec<f64>) = self.epe_profile.iter().copied().unzip();
        let (ene_times, ene_vals): (Vec<f64>, Vec<f64>) = self.ene_profile.iter().copied().unzip();
        let (eff_times, eff_epe_vals): (Vec<f64>, Vec<f64>) =
            self.effective_epe_profile.iter().copied().unzip();

        for (name, other_times) in [("ene", &ene_times), ("effective_epe", &eff_times)] {
            if other_times.len() != times.len() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "XvaResult profiles length mismatch: column '{name}' has {} rows, expected {}",
                    other_times.len(),
                    times.len()
                )));
            }
            for (i, (&expected, &actual)) in times.iter().zip(other_times).enumerate() {
                if !expected.is_finite() || !actual.is_finite() || (expected - actual).abs() > 0.0 {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "XvaResult profiles time-axis mismatch at row {i} for column '{name}': \
                         expected {expected}, got {actual}"
                    )));
                }
            }
        }

        TableEnvelope::new(
            vec![
                numbers("times", times),
                numbers("epe", epe_vals),
                numbers("ene", ene_vals),
                numbers("effective_epe", eff_epe_vals),
            ],
            Default::default(),
        )
    }
}

impl VmResult {
    /// Export the variation-margin calculation summary as a single-row table.
    ///
    /// Date fields are exported as civil `Date` columns and monetary amounts
    /// use the exposure currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                dates("date", [self.date]),
                dates("settlement_date", [self.settlement_date]),
                numbers("gross_exposure", [self.gross_exposure.amount()]),
                numbers("threshold", [self.threshold.amount()]),
                numbers("independent_amount", [self.independent_amount.amount()]),
                numbers("net_exposure", [self.net_exposure.amount()]),
                numbers("collateral_balance", [self.collateral_balance.amount()]),
                numbers("unrounded_call", [self.unrounded_call.amount()]),
                numbers("mta", [self.mta.amount()]),
                numbers("rounding_increment", [self.rounding_increment.amount()]),
                numbers("post_amount", [self.post_amount.amount()]),
                numbers("collect_amount", [self.collect_amount.amount()]),
                numbers("net_margin", [self.net_margin().amount()]),
                bools("requires_call", [self.requires_call()]),
                text("currency", [self.gross_exposure.currency().to_string()]),
            ],
            Default::default(),
        )
    }
}

impl ImResult {
    /// Export the aggregate initial-margin result as a single-row table.
    ///
    /// `as_of` is exported as a civil `Date`, `mpor_days` is in business days,
    /// and `amount` uses the calculation currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                numbers("amount", [self.amount.amount()]),
                text("currency", [self.amount.currency().to_string()]),
                text("methodology", [self.methodology.to_string()]),
                ints("mpor_days", [i64::from(self.mpor_days)]),
                dates("as_of", [self.as_of]),
                bools("approximation", [self.approximation]),
            ],
            Default::default(),
        )
    }

    /// Export per-risk-class initial-margin components in deterministic key order.
    ///
    /// An empty breakdown produces a zero-row table retaining the full schema.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_breakdown_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                text("risk_class", self.breakdown.keys().cloned()),
                numbers("amount", self.breakdown.values().map(|m| m.amount())),
                text(
                    "currency",
                    self.breakdown.values().map(|m| m.currency().to_string()),
                ),
            ],
            Default::default(),
        )
    }
}

impl MarginUtilization {
    /// Export posted collateral, required margin, ratio, shortfall, and adequacy as one row.
    ///
    /// Monetary amounts use the posted-collateral currency and `ratio` is dimensionless.
    ///
    /// # Errors
    ///
    /// Propagates currency-mismatch errors from [`Self::shortfall`] or table validation errors.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let shortfall = self.shortfall()?.amount();
        TableEnvelope::new(
            vec![
                numbers("posted", [self.posted.amount()]),
                numbers("required", [self.required.amount()]),
                numbers("ratio", [self.ratio]),
                numbers("shortfall", [shortfall]),
                bools("is_adequate", [self.is_adequate()]),
                text("currency", [self.posted.currency().to_string()]),
            ],
            Default::default(),
        )
    }
}

impl ExcessCollateral {
    /// Export collateral value, requirement, excess, percentage, and flags as one row.
    ///
    /// Monetary amounts use the collateral currency and `excess_fraction` is a decimal ratio.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                numbers("collateral_value", [self.collateral_value.amount()]),
                numbers("required_value", [self.required_value.amount()]),
                numbers("excess", [self.excess.amount()]),
                numbers("excess_fraction", [self.excess_fraction()]),
                bools("has_excess", [self.has_excess()]),
                bools("has_shortfall", [self.has_shortfall()]),
                text("currency", [self.collateral_value.currency().to_string()]),
            ],
            Default::default(),
        )
    }
}

impl ImCollateralResult {
    /// Export one IM collateral account as one row.
    ///
    /// Columns `gross_initial_margin`, `required_collateral`,
    /// `current_collateral` and `transfer` (positive posts, negative returns
    /// excess) are amounts in `currency`; `segregated` says whether the
    /// account is held in separate custody.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                numbers("gross_initial_margin", [self.gross_initial_margin.amount()]),
                numbers("required_collateral", [self.required_collateral.amount()]),
                numbers("current_collateral", [self.current_collateral.amount()]),
                numbers("transfer", [self.transfer.amount()]),
                bools("segregated", [self.segregated]),
                text(
                    "currency",
                    [self.gross_initial_margin.currency().to_string()],
                ),
            ],
            Default::default(),
        )
    }
}

impl MarginFundingCost {
    /// Export posted margin, funding/collateral rates, spread, and annual cost as one row.
    ///
    /// Rates are decimal annualized fractions and monetary amounts use the posted currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                numbers("margin_posted", [self.margin_posted.amount()]),
                numbers("funding_rate", [self.funding_rate]),
                numbers("collateral_rate", [self.collateral_rate]),
                numbers("spread_rate", [self.spread_rate()]),
                numbers("annual_cost", [self.annual_cost.amount()]),
                text("currency", [self.margin_posted.currency().to_string()]),
            ],
            Default::default(),
        )
    }
}

impl Haircut01 {
    /// Export collateral value, haircut rate, basis-point haircut, and 1 bp PV sensitivity as one row.
    ///
    /// `current_haircut` is a decimal fraction, `haircut_bp` is in basis points,
    /// and monetary amounts use the collateral currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                numbers("collateral_value", [self.collateral_value.amount()]),
                numbers("current_haircut", [self.current_haircut]),
                numbers("haircut_bp", [self.haircut_bp()]),
                numbers("pv_change", [self.pv_change.amount()]),
                text("currency", [self.collateral_value.currency().to_string()]),
            ],
            Default::default(),
        )
    }
}

/// One row of an [`ExposureProfile`] tabular grid.
///
/// Used with [`ExposureProfile::from_rows`] to ingest row-oriented exposure
/// observations through canonical Rust validation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExposureRow {
    /// Year fraction from the valuation cut (`0.0` on the opening node).
    pub time: f64,
    /// Calendar observation date on the exposure grid.
    pub date: Date,
    /// Mark-to-market value in major units of the reporting currency.
    pub mtm: f64,
    /// Expected positive exposure in major units of the reporting currency (non-negative).
    pub epe: f64,
    /// Expected negative exposure in major units of the reporting currency (non-negative).
    pub ene: f64,
}

impl ExposureProfile {
    /// Export the exposure grid as a columnar table with canonical profile metadata.
    ///
    /// Columns are `times` (year fractions), `dates` (civil `Date`), `mtm_values`,
    /// `epe`, and `ene` (reporting currency). Table metadata carries `as_of`,
    /// `currency`, `basis`, and `diagnostics` so downstream table round-trips do
    /// not duplicate metadata keys in bindings.
    ///
    /// # Errors
    ///
    /// Returns a validation error if profile metadata cannot be serialized or if
    /// column lengths disagree.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let mut table = TableEnvelope::new(
            vec![
                numbers("times", self.times.iter().copied()),
                dates("dates", self.dates.iter().copied()),
                numbers("mtm_values", self.mtm_values.iter().copied()),
                numbers("epe", self.epe.iter().copied()),
                numbers("ene", self.ene.iter().copied()),
            ],
            Default::default(),
        )?;
        let encode_meta = |label: &str, value: serde_json::Result<serde_json::Value>| {
            value.map_err(|err| {
                Error::Validation(format!(
                    "ExposureProfile {label} metadata serialization: {err}"
                ))
            })
        };
        table.metadata.insert(
            "as_of".into(),
            encode_meta("as_of", serde_json::to_value(self.as_of))?,
        );
        table.metadata.insert(
            "currency".into(),
            encode_meta("currency", serde_json::to_value(self.currency))?,
        );
        table.metadata.insert(
            "basis".into(),
            encode_meta("basis", serde_json::to_value(&self.basis))?,
        );
        table.metadata.insert(
            "diagnostics".into(),
            encode_meta("diagnostics", serde_json::to_value(&self.diagnostics))?,
        );
        Ok(table)
    }

    /// Construct and validate an [`ExposureProfile`] from typed exposure grid rows.
    ///
    /// # Arguments
    ///
    /// * `as_of` - Valuation cut and required opening observation date.
    /// * `currency` - Reporting currency shared by all marks and exposures.
    /// * `basis` - Provenance of the exposure model and grid.
    /// * `diagnostics` - Grid completeness counters; must match `rows.len()` with zero failures.
    /// * `rows` - Ordered grid observations starting at `time = 0.0` on `as_of`.
    ///
    /// # Errors
    ///
    /// Propagates any [`Self::validate`] error for invalid provenance, non-increasing
    /// dates/times, mismatched diagnostic counts, negative EPE/ENE, or non-finite values.
    pub fn from_rows(
        as_of: Date,
        currency: Currency,
        basis: ExposureBasis,
        diagnostics: ExposureDiagnostics,
        rows: &[ExposureRow],
    ) -> Result<Self> {
        let mut dates = Vec::with_capacity(rows.len());
        let mut times = Vec::with_capacity(rows.len());
        let mut mtm_values = Vec::with_capacity(rows.len());
        let mut epe = Vec::with_capacity(rows.len());
        let mut ene = Vec::with_capacity(rows.len());
        for row in rows {
            times.push(row.time);
            dates.push(row.date);
            mtm_values.push(row.mtm);
            epe.push(row.epe);
            ene.push(row.ene);
        }
        let profile = Self {
            as_of,
            currency,
            basis,
            dates,
            times,
            mtm_values,
            epe,
            ene,
            diagnostics,
        };
        profile.validate()?;
        Ok(profile)
    }
}

impl ImProfile {
    /// Export the projected initial-margin curve as a columnar table.
    ///
    /// Columns are `times` (ACT/365F year fractions from `as_of`), `date`
    /// (civil `Date`), and `im` (expected posted IM in reporting currency).
    ///
    /// # Errors
    ///
    /// Returns a validation error if column lengths disagree.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                numbers("times", self.times()),
                dates("date", self.dates.iter().copied()),
                numbers("im", self.im_values.iter().copied()),
            ],
            Default::default(),
        )
    }
}

impl MvaResult {
    /// Export one row per merged funding interval in chronological order.
    ///
    /// Start and end factors export civil `Date` columns, IM in major currency
    /// units, funding spreads in basis points, and decimal discount and
    /// survival factors. Interval lengths use ACT/365 Fixed and contributions
    /// are in the IM profile currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        type PointFactor = (&'static str, fn(&MvaPoint) -> f64);
        type IntervalEndpoint = (&'static str, fn(&MvaInterval) -> &MvaPoint);

        let read_factors: [PointFactor; 5] = [
            ("expected_im", |point| point.expected_im),
            ("spread_bp", |point| point.spread_bp),
            ("discount_factor", |point| point.discount_factor),
            ("own_survival", |point| point.own_survival),
            ("counterparty_survival", |point| point.counterparty_survival),
        ];
        let select_endpoint: [IntervalEndpoint; 2] = [
            ("start", |interval| &interval.start),
            ("end", |interval| &interval.end),
        ];
        let mut columns = Vec::with_capacity(14);
        for (label, select) in select_endpoint {
            let points = self.intervals.iter().map(select);
            columns.push(dates(
                format!("{label}_date"),
                points.clone().map(|point| point.date),
            ));
            for (name, read) in read_factors {
                columns.push(numbers(format!("{label}_{name}"), points.clone().map(read)));
            }
        }
        columns.extend([
            numbers(
                "years",
                self.intervals.iter().map(|interval| interval.years),
            ),
            numbers(
                "contribution",
                self.intervals.iter().map(|interval| interval.contribution),
            ),
        ]);
        TableEnvelope::new(columns, Default::default())
    }
}
