//! Column projections for margin agreements, calls and regulatory results.

use finstack_quant_core::Result;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;

use crate::regulatory::frtb::FrtbSbaResult;
use crate::regulatory::sa_ccr::{EadResult, SaCcrTrade};
use crate::types::{ConcentrationBreach, CsaSpec, EligibleCollateralSchedule, MarginCall};
use crate::xva::types::XvaResult;

fn text(name: &str, values: impl IntoIterator<Item = String>) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableString(values.into_iter().map(Some).collect()),
    )
}

fn numbers(name: &str, values: impl IntoIterator<Item = f64>) -> TableColumn {
    optional_numbers(name, values.into_iter().map(Some))
}

fn optional_numbers(name: &str, values: impl IntoIterator<Item = Option<f64>>) -> TableColumn {
    TableColumn::new(
        name,
        TableColumnData::NullableFloat64(
            values
                .into_iter()
                .map(|value| value.filter(|v| v.is_finite()))
                .collect(),
        ),
    )
}

impl MarginCall {
    /// Export calls in their existing order, with ISO dates and major currency units.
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
                text("call_date", calls.iter().map(|c| c.call_date.to_string())),
                text(
                    "settlement_date",
                    calls.iter().map(|c| c.settlement_date.to_string()),
                ),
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
                TableColumn::new(
                    "binding",
                    TableColumnData::NullableBoolean(
                        self.scenario_charges
                            .keys()
                            .map(|&scenario| Some(scenario == self.binding_scenario))
                            .collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

impl SaCcrTrade {
    /// Export one trade in its regulatory wire vocabulary.
    ///
    /// Dates are ISO strings, amounts use reporting currency and optional
    /// option and supervisory fields are null when absent.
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
                text("start_date", [self.start_date.to_string()]),
                text("end_date", [self.end_date.to_string()]),
                text("underlier", [self.underlier.clone()]),
                text("hedging_set", [self.hedging_set.clone()]),
                numbers("direction", [self.direction]),
                numbers("supervisory_delta", [self.supervisory_delta]),
                numbers("mtm", [self.mtm]),
                TableColumn::new(
                    "is_option",
                    TableColumnData::NullableBoolean(vec![Some(self.is_option)]),
                ),
                TableColumn::new(
                    "option_type",
                    TableColumnData::NullableString(vec![option_type]),
                ),
                TableColumn::new(
                    "supervisory_category",
                    TableColumnData::NullableString(vec![supervisory_category]),
                ),
                TableColumn::new(
                    "option_maturity_date",
                    TableColumnData::NullableString(vec![
                        self.option_maturity_date.map(|date| date.to_string()),
                    ]),
                ),
            ],
            Default::default(),
        )
    }
}

impl EadResult {
    /// Export EAD, replacement cost, PFE and the aggregate add-on as one row.
    ///
    /// Monetary values use reporting currency. Alpha, multiplier and the
    /// maturity factor are dimensionless.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let columns = [
            ("ead", self.ead),
            ("rc", self.rc),
            ("pfe", self.pfe),
            ("multiplier", self.multiplier),
            ("add_on_aggregate", self.add_on_aggregate),
            ("alpha", self.alpha),
            ("maturity_factor", self.maturity_factor),
        ]
        .into_iter()
        .map(|(name, value)| numbers(name, [value]))
        .collect();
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
                TableColumn::new(
                    "vm_settlement_lag",
                    TableColumnData::NullableInt64(vec![Some(i64::from(vm.settlement_lag))]),
                ),
                TableColumn::new(
                    "requires_im",
                    TableColumnData::NullableBoolean(vec![Some(im.is_some())]),
                ),
                TableColumn::new(
                    "im_methodology",
                    TableColumnData::NullableString(vec![im.map(|p| p.methodology.to_string())]),
                ),
                TableColumn::new(
                    "im_mpor_days",
                    TableColumnData::NullableInt64(vec![im.map(|p| i64::from(p.mpor_days))]),
                ),
                optional_numbers("im_threshold", [im.map(|p| p.threshold.amount())]),
                optional_numbers("im_mta", [im.map(|p| p.mta.amount())]),
                TableColumn::new(
                    "im_segregated",
                    TableColumnData::NullableBoolean(vec![im.map(|p| p.segregated)]),
                ),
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
                TableColumn::new(
                    "min_rating",
                    TableColumnData::NullableString(
                        entries.clone().map(|e| e.min_rating.clone()).collect(),
                    ),
                ),
                optional_numbers(
                    "min_remaining_years",
                    entries.clone().map(|e| {
                        e.maturity_constraints
                            .as_ref()
                            .and_then(|m| m.min_remaining_years)
                    }),
                ),
                optional_numbers(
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
                optional_numbers(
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
    /// null. The table reads the reported total and effective EPE directly.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                numbers("cva", [self.cva]),
                optional_numbers("dva", [self.dva]),
                optional_numbers("fva", [self.fva]),
                optional_numbers("mva", [self.mva]),
                numbers("total_xva", [self.total_xva]),
                numbers("max_epe", [self.max_epe]),
                numbers("effective_epe", [self.effective_epe]),
            ],
            Default::default(),
        )
    }
}
