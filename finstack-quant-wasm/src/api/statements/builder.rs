//! WASM wrapper for `ModelBuilder`.
//!
//! Methods update the builder in place and return nothing
//! (wasm-bindgen cannot return `this`), so calls are written as statements
//! rather than a chain. Fallible steps use the crate's mutable setters
//! twins, so a bad formula or period range throws without discarding the
//! model built so far.

use super::handles::JsRegistry;
use crate::utils::input::{from_js_json, js_f64, js_opt_string, js_string, json_text};
use crate::utils::wire::js_wire;
use crate::utils::{to_js_err, to_js_value};
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::money::Money;
use finstack_quant_statements::builder::{MixedNodeBuilder, ModelBuilder};
use finstack_quant_statements::capital_structure::{
    CapitalStructureCovenantsSpec, DefaultRateSpec, PricingGridSpec, RefinancingSpec, WaterfallSpec,
};
use finstack_quant_statements::source::{SourceMapping, SourceTable};
use finstack_quant_statements::taxonomy::Taxonomy;
use finstack_quant_statements::types::{
    AmountOrScalar, FinancialStatementInstrument, ForecastSpec, NodeSpec, RollupMethod,
};
use indexmap::IndexMap;
use wasm_bindgen::prelude::*;

fn invalid(message: &str) -> JsValue {
    to_js_err(finstack_quant_core::Error::Validation(message.to_string()))
}

fn consumed() -> JsValue {
    invalid(
        "Builder is no longer usable: it was consumed by build()/mixed(). Construct a new \
         ModelBuilder.",
    )
}

/// Any JSON value: a string is stored as a string, other primitives as
/// themselves, and arrays or plain objects through the strict JSON walker.
pub(super) fn meta_value(value: &JsValue) -> Result<serde_json::Value, JsValue> {
    if let Some(text) = value.as_string() {
        return Ok(serde_json::Value::String(text));
    }
    if value.is_null() || value.is_undefined() {
        return Ok(serde_json::Value::Null);
    }
    if let Some(flag) = value.as_bool() {
        return Ok(serde_json::Value::Bool(flag));
    }
    if value.as_f64().is_some() {
        let number = js_f64(value, "value")?;
        return serde_json::Number::from_f64(number)
            .map(serde_json::Value::Number)
            .ok_or_else(|| invalid("value: a meta number must be finite"));
    }
    from_js_json(value, "value")
}

/// Fluent builder for `FinancialModelSpec`.
///
/// Twin of the Python `ModelBuilder` (Rust `ModelBuilder`). Call `periods`
/// first, add nodes, then `build`. Every method updates the builder in place
/// and returns `undefined`; `build` and `mixed` consume it.
///
/// @example
/// ```javascript
/// import init, { statements } from "finstack-quant-wasm";
/// await init();
/// const builder = new statements.ModelBuilder("acme");
/// builder.periods("2025Q1..Q4", "2025Q1");
/// builder.valueScalar("revenue", { "2025Q1": 100 });
/// builder.forecast("revenue", { method: "growth_pct", params: { rate: 0.05 } });
/// builder.compute("gross_profit", "revenue * 0.6");
/// const model = builder.build();   // plain FinancialModelSpec object
/// statements.modelNodeIds(model);  // ["revenue", "gross_profit"]
/// ```
#[wasm_bindgen(js_name = ModelBuilder)]
pub struct JsModelBuilder {
    inner: Option<ModelBuilder>,
}

impl JsModelBuilder {
    fn take(&mut self) -> Result<ModelBuilder, JsValue> {
        self.inner.take().ok_or_else(consumed)
    }

    /// Mutable access without taking ownership, so a failed setter call
    /// leaves the builder usable.
    pub(crate) fn builder_mut(&mut self) -> Result<&mut ModelBuilder, JsValue> {
        self.inner.as_mut().ok_or_else(consumed)
    }
}

#[wasm_bindgen(js_class = ModelBuilder)]
impl JsModelBuilder {
    /// Start a model with the given identifier.
    ///
    /// @param id - Model identifier stored on the built `FinancialModelSpec`.
    /// @returns A builder waiting for `periods`.
    /// @throws TypeError with kind `invalid_type` if `id` is not a string.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
    ) -> Result<JsModelBuilder, JsValue> {
        Ok(JsModelBuilder {
            inner: Some(ModelBuilder::new(js_string(&id, "id")?)),
        })
    }

    /// Resume building from an existing model specification.
    ///
    /// Twin of Python `ModelBuilder.from_spec` (Rust `ModelBuilder::from_spec`).
    ///
    /// @param spec - `FinancialModelSpec` whose periods, nodes and capital structure seed the builder (object or JSON).
    /// @returns A ready builder holding the model's periods and nodes.
    /// @throws Error with kind `validation` if the model is malformed or fails semantic validation.
    #[wasm_bindgen(js_name = fromSpec)]
    pub fn from_spec(
        #[wasm_bindgen(unchecked_param_type = "JsonInput")] spec: JsValue,
    ) -> Result<JsModelBuilder, JsValue> {
        let spec = crate::api::statements::load_model(&spec, "spec")?;
        let builder = ModelBuilder::from_spec(spec).map_err(to_js_err)?;
        Ok(JsModelBuilder {
            inner: Some(builder),
        })
    }

    /// Define the model periods from a range expression.
    ///
    /// Twin of Python `ModelBuilder.periods` (Rust `ModelBuilder::periods`).
    /// A failed call leaves the builder usable.
    ///
    /// @param range - Period range `<start>..<end>` in one period kind, e.g. `"2025Q1..Q4"`, `"2024M10..2025M03"` or `"2025..2030"`.
    /// @param actualsUntil - Last actual period (inclusive), e.g. `"2025Q2"`; later periods are forecast. Omit to treat every period as forecast.
    /// @throws Error with kind `validation` if the range or cutoff cannot be parsed, the range is reversed or empty, periods were already set, or the builder was consumed.
    pub fn periods(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] range: JsValue,
        #[wasm_bindgen(
            js_name = "actualsUntil",
            unchecked_optional_param_type = "string | null"
        )]
        actuals_until: Option<JsValue>,
    ) -> Result<(), JsValue> {
        let range = js_string(&range, "range")?;
        let actuals_until = js_opt_string(actuals_until.as_ref(), "actualsUntil")?;
        self.builder_mut()?
            .periods(&range, actuals_until.as_deref())
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Define the model timeline from an explicit period plan.
    ///
    /// Twin of Python `ModelBuilder.periods_explicit` (Rust
    /// `ModelBuilder::periods_explicit`); the model retains the plan's calendar.
    ///
    /// @param plan - `PeriodPlan` (`calendar` plus `periods` in timeline order), for example from `core.buildPeriods` or `core.buildFiscalPeriods` (object or JSON).
    /// @throws Error with kind `validation` if `plan` is malformed or has no periods, a period does not belong to its calendar, periods were already set, or the builder was consumed.
    #[wasm_bindgen(js_name = periodsExplicit)]
    pub fn periods_explicit(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "PeriodPlan | string")] plan: JsValue,
    ) -> Result<(), JsValue> {
        let plan: finstack_quant_core::dates::PeriodPlan = from_js_json(&plan, "plan")?;
        self.builder_mut()?
            .periods_explicit(plan)
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Broadcast a scalar or monetary observation across the model timeline.
    /// @param nodeId - Unique node identifier stored in the model.
    /// @param value - Finite unitless number or exact Money wire object, copied to each actual and forecast period.
    /// @throws Validation error if the builder was consumed, periods are unset or the value is invalid.
    pub fn constant(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.statements.AmountOrScalar")]
        value: JsValue,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let value = match value.as_f64() {
            Some(value) => AmountOrScalar::scalar(value),
            None => from_js_json(&value, "value")?,
        };
        self.builder_mut()?
            .constant(node_id, value)
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Add a value node holding explicit per-period values.
    ///
    /// Twin of Python `ModelBuilder.value` (Rust `ModelBuilder::value`).
    /// Reusing a node identifier replaces its former definition.
    ///
    /// @param nodeId - Node identifier, unique within the model.
    /// @param values - Object mapping period id (e.g. `"2025Q1"`) to a number or a `Money` wire object (`{amount, currency}`).
    /// @throws Error with kind `validation` if `values` is malformed or the builder was consumed.
    pub fn value(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
        #[wasm_bindgen(
            unchecked_param_type = "Record<string, generated.statements.AmountOrScalar> | string"
        )]
        values: JsValue,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let values: IndexMap<PeriodId, AmountOrScalar> = from_js_json(&values, "values")?;
        let values: Vec<(PeriodId, AmountOrScalar)> = values.into_iter().collect();
        self.builder_mut()?.value(node_id, &values);
        Ok(())
    }

    /// Add a value node holding unitless scalar values.
    ///
    /// Twin of Python `ModelBuilder.value_scalar` (Rust
    /// `ModelBuilder::value_scalar`).
    ///
    /// @param nodeId - Node identifier, unique within the model.
    /// @param values - Object mapping period id (e.g. `"2025Q1"`) to a number.
    /// @throws Error with kind `validation` if `values` is malformed or the builder was consumed.
    #[wasm_bindgen(js_name = valueScalar)]
    pub fn value_scalar(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "Record<string, number> | string")] values: JsValue,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let values: IndexMap<PeriodId, f64> = from_js_json(&values, "values")?;
        let values: Vec<(PeriodId, f64)> = values.into_iter().collect();
        self.builder_mut()?.value_scalar(node_id, &values);
        Ok(())
    }

    /// Add a value node holding monetary values.
    ///
    /// Twin of Python `ModelBuilder.value_money` (Rust
    /// `ModelBuilder::value_money`).
    ///
    /// @param nodeId - Node identifier, unique within the model.
    /// @param values - Object mapping period id (e.g. `"2025Q1"`) to a `Money` wire object (`{amount, currency}`); all amounts share one currency.
    /// @throws Error with kind `validation` if `values` is malformed or the builder was consumed.
    #[wasm_bindgen(js_name = valueMoney)]
    pub fn value_money(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
        #[wasm_bindgen(
            unchecked_param_type = "Record<string, generated.statements.Money> | string"
        )]
        values: JsValue,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let values: IndexMap<PeriodId, Money> = from_js_json(&values, "values")?;
        let values: Vec<(PeriodId, Money)> = values.into_iter().collect();
        self.builder_mut()?.value_money(node_id, &values);
        Ok(())
    }

    /// Record the dates on which a node's period values became available.
    ///
    /// Twin of Python `ModelBuilder.availability_dates` (Rust
    /// `ModelBuilder::availability_dates`). A failed call leaves the
    /// builder usable.
    ///
    /// @param nodeId - Existing node whose values the dates describe.
    /// @param availabilityDates - Object mapping period id (e.g. `"2025Q1"`) to the ISO 8601 date its value was published.
    /// @throws Error with kind `validation` if `availabilityDates` is malformed, the node does not exist or the builder was consumed.
    #[wasm_bindgen(js_name = availabilityDates)]
    pub fn availability_dates(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
        #[wasm_bindgen(
            js_name = "availabilityDates",
            unchecked_param_type = "Record<string, string> | string"
        )]
        availability_dates: JsValue,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let dates: IndexMap<PeriodId, String> =
            from_js_json(&availability_dates, "availabilityDates")?;
        let dates = dates
            .into_iter()
            .map(|(period, date)| Ok((period, crate::utils::parse_iso_date(&date)?)))
            .collect::<Result<Vec<(PeriodId, Date)>, JsValue>>()?;
        self.builder_mut()?
            .availability_dates(&node_id, &dates)
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Declare how an existing line rolls up to a coarser reporting frequency.
    ///
    /// Twin of Python `ModelBuilder.rollup` (Rust `ModelBuilder::rollup`). Call
    /// it after the method that creates the line; redefining the node discards
    /// the declaration. A failed call leaves the builder usable.
    ///
    /// @param nodeId - Existing node to declare the method on.
    /// @param rollup - `"sum"` for flows, `"period_end"` for balances and trailing metrics, `"formula"` for ratios. A rollup rejects `"formula"` on a node without a formula, and a `RollupSpec` entry for the node overrides this declaration.
    /// @throws Error with kind `validation` if `rollup` is not a recognized method, the node does not exist or the builder was consumed.
    pub fn rollup(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.statements.RollupMethod")] rollup: JsValue,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let method: RollupMethod = js_wire(&rollup, "rollup")?;
        self.builder_mut()?
            .rollup(&node_id, method)
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Add a calculated node defined by a DSL formula.
    ///
    /// Twin of Python `ModelBuilder.compute` (Rust `ModelBuilder::compute`).
    /// A failed call leaves the builder usable.
    ///
    /// @param nodeId - Node identifier, unique within the model.
    /// @param formula - Statements DSL expression, e.g. `"revenue - cogs"`.
    /// @throws Error with kind `validation` if the identifier is reserved, the formula is blank or does not parse and compile or the builder was consumed.
    pub fn compute(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] formula: JsValue,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let formula = js_string(&formula, "formula")?;
        self.builder_mut()?
            .compute(node_id, formula)
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Insert a fully specified node under a new id.
    ///
    /// Twin of Python `ModelBuilder.insert_node` (Rust
    /// `ModelBuilder::insert_node`). Allowed before `periods`. A node whose
    /// id is already defined is a duplicate that `build` rejects; use
    /// `replaceNode` to change an existing node.
    ///
    /// @param node - `NodeSpec` to insert under its own `node_id` (object or JSON).
    /// @throws Error with kind `validation` if `node` is malformed or the builder was consumed.
    #[wasm_bindgen(js_name = insertNode)]
    pub fn insert_node(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.statements.NodeSpec | string")]
        node: JsValue,
    ) -> Result<(), JsValue> {
        let spec: NodeSpec = crate::utils::input::from_js_json(&node, "node")?;
        self.builder_mut()?.insert_node(spec);
        Ok(())
    }

    /// Replace an existing node with a complete new definition.
    ///
    /// Twin of Python `ModelBuilder.replace_node` (Rust
    /// `ModelBuilder::replace_node`).
    ///
    /// @param node - Complete `NodeSpec` replacement, stored under its own `node_id` in the original node's position (object or JSON).
    /// @throws Error with kind `validation` if `node` is malformed, no node with that id exists, or the builder was consumed; the builder is unchanged.
    #[wasm_bindgen(js_name = replaceNode)]
    pub fn replace_node(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.statements.NodeSpec | string")]
        node: JsValue,
    ) -> Result<(), JsValue> {
        let spec: NodeSpec = crate::utils::input::from_js_json(&node, "node")?;
        self.builder_mut()?.replace_node(spec).map_err(to_js_err)?;
        Ok(())
    }

    /// Remove an existing node.
    ///
    /// Twin of Python `ModelBuilder.remove_node` (Rust
    /// `ModelBuilder::remove_node`).
    ///
    /// @param nodeId - Identifier of the node to remove; formulas that still reference it fail `build`.
    /// @throws Error with kind `validation` if no node with that id exists or the builder was consumed.
    #[wasm_bindgen(js_name = removeNode)]
    pub fn remove_node(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        self.builder_mut()?
            .remove_node(&node_id)
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Start configuring a mixed node (values, forecast and formula together).
    ///
    /// Twin of Python `ModelBuilder.mixed` (Rust `ModelBuilder::mixed`). This
    /// builder is consumed; `MixedNodeBuilder.build` returns the builder to
    /// continue with.
    ///
    /// @param nodeId - Node identifier, unique within the model.
    /// @returns A `MixedNodeBuilder` for the node.
    /// @throws Error with kind `validation` if the builder was consumed.
    pub fn mixed(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
    ) -> Result<JsMixedNodeBuilder, JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let builder = self.take()?;
        Ok(JsMixedNodeBuilder {
            inner: Some(builder.mixed(node_id)),
        })
    }

    /// Attach a forecast to a node, creating the node when it does not exist.
    ///
    /// Twin of Python `ModelBuilder.forecast` (Rust `ModelBuilder::forecast`).
    ///
    /// @param nodeId - Node whose forecast periods the spec fills.
    /// @param forecastSpec - `ForecastSpec` (`method` plus `params`, e.g. `{ method: "growth_pct", params: { rate: 0.05 } }`; object or JSON). `params` must hold exactly the method's parameters: an unknown key, a missing or `null` parameter, or a value of the wrong JSON type fails `build()` with kind `validation`.
    /// @throws Error with kind `validation` if `forecastSpec` is malformed or the builder was consumed.
    pub fn forecast(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
        #[wasm_bindgen(
            js_name = "forecastSpec",
            unchecked_param_type = "generated.statements.ForecastSpec | string"
        )]
        forecast_spec: JsValue,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let spec: ForecastSpec = crate::utils::input::from_js_json(&forecast_spec, "forecastSpec")?;
        self.builder_mut()?.forecast(node_id, spec);
        Ok(())
    }

    /// Attach a scalar predicate to a named node.
    ///
    /// Twin of Python `ModelBuilder.where_clause` (Rust
    /// `ModelBuilder::where_clause`). The predicate is evaluated before the
    /// node's value source; where it is false for a period, the node's value,
    /// forecast and formula are not consulted.
    ///
    /// @param nodeId - Identifier of an existing node the predicate masks.
    /// @param whereClause - Scalar DSL predicate evaluated per period.
    /// @throws Error with kind `validation` if the predicate does not parse and compile, `nodeId` is not defined, or the builder was consumed; a rejected call leaves the builder unchanged.
    #[wasm_bindgen(js_name = whereClause)]
    pub fn where_clause(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
        #[wasm_bindgen(js_name = "whereClause", unchecked_param_type = "string")]
        where_clause: JsValue,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let where_clause = js_string(&where_clause, "whereClause")?;
        self.builder_mut()?
            .where_clause(&node_id, where_clause)
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Name the source snapshot the model's observations were taken from.
    ///
    /// Twin of Python `ModelBuilder.source_snapshot` (Rust
    /// `ModelBuilder::source_snapshot`). An evaluation with an observation
    /// cutoff needs this identity; keep an original filing and its later
    /// revision as two models with different snapshot identities.
    ///
    /// @param snapshotId - Nonempty identifier of the source snapshot, for example `"FY2025-10K-original"`; `build` rejects a blank one.
    /// @throws Error with kind `validation` if the builder was consumed.
    #[wasm_bindgen(js_name = sourceSnapshot)]
    pub fn source_snapshot(
        &mut self,
        #[wasm_bindgen(js_name = "snapshotId", unchecked_param_type = "string")]
        snapshot_id: JsValue,
    ) -> Result<(), JsValue> {
        let snapshot_id = js_string(&snapshot_id, "snapshotId")?;
        self.builder_mut()?.source_snapshot(snapshot_id);
        Ok(())
    }

    /// Set the authored statement model currency used by statement analytics.
    ///
    /// @param currency - ISO 4217 currency code for the model's amounts.
    /// @throws Error with kind `validation` for an invalid currency code or if the builder was consumed.
    pub fn currency(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
    ) -> Result<(), JsValue> {
        let currency = crate::utils::input::js_currency(&currency, "currency")?;
        self.builder_mut()?.currency(currency);
        Ok(())
    }

    /// Define a monetary node from a scalar expression without currency conversion.
    /// @param nodeId - Unique identifier for the new calculated node.
    /// @param source - Scalar formula or source node in units of the selected currency.
    /// @param currency - Explicit ISO denomination. An omitted value uses model currency metadata.
    /// @throws `FinstackError` for invalid identifiers, expression syntax or currency, or on a consumed builder. Build rejects a source with money or Boolean units.
    #[wasm_bindgen(js_name = asMoney)]
    pub fn as_money(
        &mut self,
        #[wasm_bindgen(js_name = "nodeId", unchecked_param_type = "string")] node_id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "string")] source: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "string | null")] currency: Option<JsValue>,
    ) -> Result<(), JsValue> {
        let node_id = js_string(&node_id, "nodeId")?;
        let source = js_string(&source, "source")?;
        let currency = currency
            .as_ref()
            .filter(|value| !value.is_null() && !value.is_undefined())
            .map(|value| crate::utils::input::js_currency(value, "currency"))
            .transpose()?;
        self.builder_mut()?
            .as_money(node_id, &source, currency)
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Add model-level metadata.
    ///
    /// Twin of Python `ModelBuilder.with_meta` (Rust `ModelBuilder::with_meta`).
    ///
    /// @param key - Metadata key; `"currency"` is read by the evaluator and the DCF to infer the reporting currency.
    /// @param value - Any JSON value (string, number, boolean, array, plain object or `null`), stored as given: a string is not parsed as JSON. For `key = "currency"` pass a three-letter code such as `"USD"`.
    /// @throws Error with kind `invalid_type` if `value` is not JSON-representable, and kind `validation` if a number is not finite or the builder was consumed.
    #[wasm_bindgen(js_name = withMeta)]
    pub fn with_meta(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] key: JsValue,
        #[wasm_bindgen(unchecked_param_type = "unknown")] value: JsValue,
    ) -> Result<(), JsValue> {
        let key = js_string(&key, "key")?;
        let value = meta_value(&value)?;
        self.builder_mut()?.with_meta(key, value);
        Ok(())
    }

    /// Import a borrower's reported statements through a mapping onto the
    /// model's taxonomy.
    ///
    /// Every source row the mapping does not ignore becomes a value node
    /// `src.<section>.<label>` (`"Total net sales"` becomes `src.income.total_net_sales`),
    /// holding the reported figures times the scale, named with the
    /// borrower's label and carrying its position in `meta.source`. The
    /// reported sign stays on the `src.*` node; the mapping's `sign` is
    /// applied where the row enters its item. `meta.source` also records
    /// what `statements.taxonomyChecks` ties out: the tolerance in units, a
    /// total row's `total_of` children and a `no_tie_out` reason.
    ///
    /// A column the mapping gives the basis `"ytd"` or `"ltm"` does not enter
    /// that series. Its figures land on a sibling value node,
    /// `src.<section>.<label>.ytd` or `.ltm`, at the period the column ends
    /// on. A row reported only in such columns still has its
    /// `src.<section>.<label>` node, with no observation.
    ///
    /// Every mapped standard item becomes, at `build`, a formula over its
    /// rows (`cogs = -src.income.product_costs - src.income.service_costs`); a period in
    /// which one of those rows is blank has no sum, never a partial one. When
    /// the item
    /// also has a derivation whose inputs the finished model has, the formula
    /// is `coalesce(<source rows>, <derivation>)`: the reported figure in
    /// each period that has one and the derivation in any other, such as a
    /// forecast period. A node of the item's id that holds only a forecast
    /// keeps the forecast and takes the formula.
    ///
    /// A mapping with a `currency` sets it as the model's currency. Each
    /// figure read takes its column's `available_on`, or else the mapping's,
    /// as its availability date, on the cumulative sibling nodes too; with
    /// neither it is not dated.
    ///
    /// Twin of Python `ModelBuilder.import_mapped` (Rust
    /// `ModelBuilder::import_mapped`). The timeline and `taxonomy` must
    /// already be set. The import is atomic: a failed call leaves the builder
    /// unchanged and usable.
    ///
    /// @param source - `SourceTable` holding the reported document (object or JSON), e.g. from `statements.sourceTableFromMarkdown` or `statements.sourceTableFromRows`. Every column and every row that holds a cell must be covered by `mapping`; a heading row or spacer column with no cell needs no entry. Numeric cells are taken as they are; text cells are read strictly in the mapping's `number_format`.
    /// @param mapping - `SourceMapping` (object or JSON): the period of each column, and for each row its standard item, a kind for a row kept unmapped, or a reason to ignore it. Its `taxonomy` must be the builder's. `dash` states whether a text cell holding only a dash is `"zero"` or `"missing"`; `12.3%` is `0.123`, unscaled, on a `"unit": "scalar"` row only.
    /// @throws Error with kind `validation` if `source` or `mapping` is malformed, the timeline is not set or the builder was consumed. Otherwise one error lists every problem: no taxonomy or a different one; a mapping currency that differs from the currency the model already has; a section name the table does not have, or two sections with one name; a column that holds a cell and has no entry, a header entry with a period that names two columns of one section, a column entry the table does not have (a position entry whose stated header is not at that position among them), a period outside the timeline, or two columns of one section with one period and basis; a source row that holds a cell and is not listed, a mapping row the table does not have, or a target that is not a taxonomy item; a `total_of` child that is not a row of the total's section, that the mapping ignores, that differs from the total in unit or kind, or that maps to the total's own item (as does a row beneath such a child through its own `total_of`); a text cell that is not a number, a dash when the mapping states no `dash`, or a percentage on a row that is not `scalar`; two rows with one `src.*` id, a `src.*` id the model already defines, or an item an earlier import already mapped.
    #[wasm_bindgen(js_name = importMapped)]
    pub fn import_mapped(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.statements.SourceTable | string")]
        source: JsValue,
        #[wasm_bindgen(unchecked_param_type = "generated.statements.SourceMapping | string")]
        mapping: JsValue,
    ) -> Result<(), JsValue> {
        let source: SourceTable = from_js_json(&source, "source")?;
        let mapping: SourceMapping = from_js_json(&mapping, "mapping")?;
        self.builder_mut()?
            .import_mapped(&source, &mapping)
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Set the standard line-item taxonomy of the model.
    ///
    /// `build` then completes the model from it, whatever the order of the
    /// other builder calls. An item the model does not define, whose
    /// derivation inputs all exist, is added as a calculated node (`ebitda`
    /// from `ebit` and `depreciation_amortization`), repeatedly, so one
    /// derived item can feed the next. A node with an item's id that has
    /// only a forecast takes the derivation as its formula. A node with an
    /// item's id and no rollup method takes the item's: `"sum"` for a flow,
    /// `"period_end"` for a balance. A node the caller defined with values
    /// or a formula is never replaced.
    ///
    /// Twin of Python `ModelBuilder.taxonomy` (Rust
    /// `ModelBuilder::taxonomy`). A failed call leaves the builder usable.
    ///
    /// @param taxonomy - `Taxonomy` for this model (object or JSON), typically `statements.taxonomyLoad("corporate")`. A later call replaces an earlier taxonomy.
    /// @throws Error with kind `validation` if `taxonomy` is malformed or inconsistent (a repeated item id, an alias shared by two items, a derivation that reads something that is not an item, a derivation cycle) or the builder was consumed.
    #[wasm_bindgen(js_name = taxonomy)]
    pub fn taxonomy(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.statements.Taxonomy | string")]
        taxonomy: JsValue,
    ) -> Result<(), JsValue> {
        let taxonomy: Taxonomy = from_js_json(&taxonomy, "taxonomy")?;
        self.builder_mut()?.taxonomy(taxonomy).map_err(to_js_err)?;
        Ok(())
    }

    /// Report what the model covers, as it stands.
    ///
    /// Says where each item of the `taxonomy` gets its figures and which
    /// metrics of `registry` can be computed. The report is resolved exactly
    /// as `build` resolves the model, on a copy: mapped items, then
    /// derivations, then metrics. It can be asked for at any point and does
    /// not change the builder. It also answers when `build` would fail
    /// because a metric added with `addMetricFromRegistry` is missing an
    /// input; that metric is listed as blocked.
    ///
    /// An item's `status` is `"reported"`, `"derived"`, `"defined"` (the
    /// model's own node), `"no_data"` or `"missing"`. A metric's is
    /// `"available"`, `"blocked"` or `"no_data"`: it resolves, but an input
    /// holds no figure in any period, such as a row reported only year to
    /// date. `"available"` is about references, not values: a period with a
    /// missing input still has no value. `"no_data"` is decided from the
    /// model's definitions alone and errs towards `"available"`.
    ///
    /// Twin of Python `ModelBuilder.coverage` (Rust
    /// `ModelBuilder::coverage`). The report is a plain object, so its lists
    /// are filtered and tabulated in JavaScript.
    ///
    /// @param registry - `Registry` whose metrics are reported on, one entry each in registry order, e.g. `Registry.withBuiltins()`. They are resolved together with the metrics already offered through `addAvailableMetrics`; the registry itself is not added to the builder.
    /// @returns `MappingReport` plain object: `items` (every taxonomy item with its status, source rows, `reported_periods`, `derivation` and `derived_periods`, and for a missing item `needs` and the metrics it `blocks`), `metrics` (every registry metric with its status, the `missing` inputs of a blocked one and what each `needs`, and the `no_data` inputs), `unmapped` (source rows kept with no standard item) and `findings` (`negative_item`, `repeated_row`, and `double_counted` for two rows of one item with the same figures or a total mapped beside its lines).
    /// @throws Error with kind `validation` if the builder was consumed, or an item is mapped from source rows and also defined by the model.
    ///
    /// @example
    /// ```javascript
    /// import init, { statements } from "finstack-quant-wasm";
    /// await init();
    /// const builder = new statements.ModelBuilder("acme");
    /// builder.periods("2025Q1..Q2");
    /// builder.taxonomy(statements.taxonomyLoad("corporate"));
    /// builder.valueScalar("revenue", { "2025Q1": 100 });
    /// const report = builder.coverage(statements.Registry.withBuiltins());
    /// const margin = report.metrics.find((m) => m.id === "fin.gross_margin");
    /// margin?.status;   // "blocked"
    /// margin?.missing;  // [{ id: "gross_profit", needs: ["cogs"] }]
    /// ```
    #[wasm_bindgen(unchecked_return_type = "generated.statements.MappingReport")]
    pub fn coverage(&self, registry: &JsRegistry) -> Result<JsValue, JsValue> {
        let report = self
            .inner
            .as_ref()
            .ok_or_else(consumed)?
            .coverage(&registry.inner)
            .map_err(to_js_err)?;
        to_js_value(&report)
    }

    /// Add every metric of a registry that the finished model can compute.
    ///
    /// The choice is made by `build`, on the complete model, so this can be
    /// called before or after the nodes are defined. A metric is added when
    /// every node its formula reads exists, counting the items a `taxonomy`
    /// derives and the other metrics added this way. A metric with a missing
    /// input is left out without an error; request it with
    /// `addMetricFromRegistry` to make its inputs mandatory. A node the
    /// model already defines under a metric's id is kept.
    ///
    /// Twin of Python `ModelBuilder.add_available_metrics` (Rust
    /// `ModelBuilder::add_available_metrics`).
    ///
    /// @param registry - `Registry` whose metrics are offered, e.g. `Registry.withBuiltins()` for the `fin.*` catalogue. Their definitions are copied now; calling again with another registry offers its metrics as well.
    /// @throws Error with kind `validation` if the builder was consumed.
    #[wasm_bindgen(js_name = addAvailableMetrics)]
    pub fn add_available_metrics(&mut self, registry: &JsRegistry) -> Result<(), JsValue> {
        self.builder_mut()?.add_available_metrics(&registry.inner);
        Ok(())
    }

    /// Add one metric and its dependency closure from a registry.
    ///
    /// The metric's inputs are mandatory: `build` fails, naming every missing
    /// one, unless the model defines them or its `taxonomy` derives them.
    ///
    /// The import is atomic, with dependencies first. A node that already
    /// holds the same unchanged template is shared; a node of that name with
    /// another definition is a conflict. Override a metric with
    /// `replaceNode` after importing it.
    ///
    /// Twin of Python `ModelBuilder.add_metric_from_registry` (Rust
    /// `ModelBuilder::add_metric_from_registry`). A failed call leaves the
    /// builder usable.
    ///
    /// @param qualifiedId - Metric identifier as `namespace.metric`, e.g. `"fin.gross_margin"`.
    /// @param registry - `Registry` holding the metric and its dependencies.
    /// @throws Error with kind `not_found` if the metric or a dependency is not in `registry`, and kind `validation` if the identifier is not `namespace.metric` shaped or the builder was consumed.
    #[wasm_bindgen(js_name = addMetricFromRegistry)]
    pub fn add_metric_from_registry(
        &mut self,
        #[wasm_bindgen(js_name = "qualifiedId", unchecked_param_type = "string")]
        qualified_id: JsValue,
        registry: &JsRegistry,
    ) -> Result<(), JsValue> {
        let qualified_id = js_string(&qualified_id, "qualifiedId")?;
        self.builder_mut()?
            .add_metric_from_registry(&qualified_id, &registry.inner)
            .map_err(to_js_err)?;
        Ok(())
    }

    /// Attach a canonical debt or hedge instrument to the capital structure.
    ///
    /// Twin of Python `ModelBuilder.add_debt` (Rust `ModelBuilder::add_debt`).
    /// This is the one way an instrument enters a model: build it through
    /// its own Valuations API (for example `Bond.withConvention` or
    /// `InterestRateSwap.fromConventions`) and pass its `toJson()` envelope;
    /// the model keeps its resolved terms and schedule unchanged. Supported
    /// instruments are bonds, convertible bonds, term loans, revolving credit
    /// facilities, interest-rate swaps, caps/floors and swaptions.
    ///
    /// @param id - Unique instrument identifier.
    /// @param instrument - The instrument's `finstack_quant.instrument/1` envelope (object or JSON); bare payloads without the envelope are rejected.
    /// @throws Error with kind `validation` if the envelope is invalid, the instrument type is not supported in a statement capital structure, or the builder was consumed.
    #[wasm_bindgen(js_name = addDebt)]
    pub fn add_debt(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] id: JsValue,
        #[wasm_bindgen(unchecked_param_type = "JsonInput")] instrument: JsValue,
    ) -> Result<(), JsValue> {
        let id = js_string(&id, "id")?;
        let spec = finstack_quant_valuations::pricer::parse_instrument_from_json(&json_text(
            &instrument,
            "instrument",
        )?)
        .map_err(to_js_err)?;
        let spec = FinancialStatementInstrument::try_from(spec).map_err(to_js_err)?;
        self.builder_mut()?.add_debt(id, spec);
        Ok(())
    }

    /// Set the reporting currency used for capital-structure totals.
    ///
    /// Twin of Python `ModelBuilder.reporting_currency` (Rust
    /// `ModelBuilder::reporting_currency`).
    ///
    /// @param currency - ISO 4217 currency code, e.g. `"USD"`.
    /// @throws Error with kind `validation` if `currency` is not a known currency code or the builder was consumed.
    #[wasm_bindgen(js_name = reportingCurrency)]
    pub fn reporting_currency(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] currency: JsValue,
    ) -> Result<(), JsValue> {
        let currency: finstack_quant_core::currency::Currency = js_string(&currency, "currency")?
            .parse()
            .map_err(to_js_err)?;
        self.builder_mut()?.reporting_currency(currency);
        Ok(())
    }

    /// Choose how capital-structure totals are consolidated across currencies.
    ///
    /// Twin of Python `ModelBuilder.fx_policy` (Rust `ModelBuilder::fx_policy`).
    ///
    /// @param policy - `"period_end"`, the only policy: each period's native-currency totals convert at the rate of the inclusive period-close date. It must be set before instruments of more than one currency are consolidated; there is no default.
    /// @throws Error with kind `validation` if `policy` is not a known policy or the builder was consumed.
    #[wasm_bindgen(js_name = fxPolicy)]
    pub fn fx_policy(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "'period_end'")] policy: JsValue,
    ) -> Result<(), JsValue> {
        let policy: finstack_quant_statements::types::CapitalFxPolicy = js_wire(&policy, "policy")?;
        self.builder_mut()?.fx_policy(policy);
        Ok(())
    }

    /// Attach a waterfall (priority of payments, ECF sweep, PIK toggle, payment classes).
    ///
    /// Twin of Python `ModelBuilder.waterfall` (Rust `ModelBuilder::waterfall`).
    /// The waterfall is validated against the instruments at `build`.
    ///
    /// @param waterfallSpec - `WaterfallSpec` attached to the capital structure (object or JSON).
    /// @throws Error with kind `validation` if `waterfallSpec` is malformed or the builder was consumed.
    pub fn waterfall(
        &mut self,
        #[wasm_bindgen(
            js_name = "waterfallSpec",
            unchecked_param_type = "generated.statements.WaterfallSpec | string"
        )]
        waterfall_spec: JsValue,
    ) -> Result<(), JsValue> {
        let spec: WaterfallSpec = from_js_json(&waterfall_spec, "waterfallSpec")?;
        self.builder_mut()?.waterfall(spec);
        Ok(())
    }

    /// Attach closed-loop maintenance covenants and consequence enforcement rules
    /// to the capital structure.
    ///
    /// Twin of Python `ModelBuilder.covenants` (Rust `ModelBuilder::covenants`).
    /// Covenants are evaluated after each forecast period closes and enforced on
    /// subsequent periods without introducing intra-period cycles.
    ///
    /// @param covenantsSpec - `CapitalStructureCovenantsSpec` attached to the capital structure (object or JSON).
    /// @throws Error with kind `validation` if `covenantsSpec` is malformed or the builder was consumed.
    pub fn covenants(
        &mut self,
        #[wasm_bindgen(
            js_name = "covenantsSpec",
            unchecked_param_type = "generated.statements.CapitalStructureCovenantsSpec | string"
        )]
        covenants_spec: JsValue,
    ) -> Result<(), JsValue> {
        let spec: CapitalStructureCovenantsSpec = from_js_json(&covenants_spec, "covenantsSpec")?;
        self.builder_mut()?.covenants(spec);
        Ok(())
    }

    /// Add a margin grid that follows a metric of the borrower, such as leverage.
    ///
    /// Twin of Python `ModelBuilder.pricing_grid` (Rust `ModelBuilder::pricing_grid`).
    /// The metric is read at each period close. The first tier whose
    /// `max_threshold` it does not exceed applies from the first interest period
    /// that starts after the close and at least `delivery_days` after it. Call it once per
    /// grid; no waterfall is needed. Actual periods keep the loan's own terms.
    ///
    /// @param grid - `PricingGridSpec` with facilities, metric, ascending tiers in basis points over the loan's own terms, delivery days and the missing-metric rule (object or JSON).
    /// @throws Error with kind `validation` if `grid` is malformed or the builder was consumed. Thresholds, facilities and the metric are checked at `build`.
    #[wasm_bindgen(js_name = pricingGrid)]
    pub fn pricing_grid(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.statements.PricingGridSpec | string")]
        grid: JsValue,
    ) -> Result<(), JsValue> {
        let spec: PricingGridSpec = from_js_json(&grid, "grid")?;
        self.builder_mut()?.pricing_grid(spec);
        Ok(())
    }

    /// Charge default interest on facilities that are in default.
    ///
    /// Twin of Python `ModelBuilder.default_rate` (Rust `ModelBuilder::default_rate`).
    /// A facility is in default at a period close when the waterfall leaves its
    /// fees, interest or principal due and unpaid or, if elected, while a covenant
    /// breach with the `default` consequence is uncured. The extra margin runs from
    /// the next day until the default is cured and replaces an earlier setting.
    ///
    /// @param defaultRate - `DefaultRateSpec` with facilities, a positive margin step in basis points and the covenant election (object or JSON).
    /// @throws Error with kind `validation` if `defaultRate` is malformed or the builder was consumed. Facilities and covenants are checked at `build`.
    #[wasm_bindgen(js_name = defaultRate)]
    pub fn default_rate(
        &mut self,
        #[wasm_bindgen(
            js_name = "defaultRate",
            unchecked_param_type = "generated.statements.DefaultRateSpec | string"
        )]
        default_rate: JsValue,
    ) -> Result<(), JsValue> {
        let spec: DefaultRateSpec = from_js_json(&default_rate, "defaultRate")?;
        self.builder_mut()?.default_rate(spec);
        Ok(())
    }

    /// Retire one debt instrument with the proceeds of another.
    ///
    /// Twin of Python `ModelBuilder.refinancing` (Rust `ModelBuilder::refinancing`).
    /// The new debt's issue date is the refinancing date and its principal is a
    /// maximum: the engine issues what the old principal, a call premium, the new
    /// debt's discount and fees, and any new money need. It is never issued if the
    /// refinancing does not happen. Call it once per refinancing.
    ///
    /// @param refinancing - `RefinancingSpec` with the ids of the retired debt and its replacement, the optional gate on the previous period's close and optional new money (object or JSON).
    /// @throws Error with kind `validation` if `refinancing` is malformed or the builder was consumed. Instruments, dates and the gate metric are checked at `build`.
    #[wasm_bindgen(js_name = refinancing)]
    pub fn refinancing(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.statements.RefinancingSpec | string")]
        refinancing: JsValue,
    ) -> Result<(), JsValue> {
        let spec: RefinancingSpec = from_js_json(&refinancing, "refinancing")?;
        self.builder_mut()?.refinancing(spec);
        Ok(())
    }

    /// Build the model specification.
    ///
    /// Twin of Python `ModelBuilder.build` (Rust `ModelBuilder::build`). The
    /// builder is consumed. Build runs the one runnable-model validation: a
    /// canonical contiguous timeline with actuals as a prefix, node identifiers
    /// that follow the formula identifier rules, node kinds with only their
    /// permitted sources, finite observations (a missing cell is left out,
    /// never stored as NaN), resolved formula references and no same-period
    /// dependency cycle.
    ///
    /// @returns The completed `FinancialModelSpec` plain object, accepted by every model-taking function.
    /// @throws Error with kind `validation` if the model has no node and no capital-structure instrument, breaks any rule above (including a reference to an unknown node), or the builder was consumed.
    #[wasm_bindgen(unchecked_return_type = "generated.statements.FinancialModelSpec")]
    pub fn build(&mut self) -> Result<JsValue, JsValue> {
        let builder = self.take()?;
        to_js_value(&builder.build().map_err(to_js_err)?)
    }
}

/// Builder for one mixed node (explicit values, a forecast and a formula).
///
/// Twin of the Python `MixedNodeBuilder` (Rust `MixedNodeBuilder`), obtained
/// from `ModelBuilder.mixed`. Methods update it in place; `build` returns the
/// `ModelBuilder` to continue with.
///
/// @example
/// ```javascript
/// import init, { statements } from "finstack-quant-wasm";
/// await init();
/// const builder = new statements.ModelBuilder("acme");
/// builder.periods("2025Q1..Q2", "2025Q1");
/// const mixed = builder.mixed("revenue");
/// mixed.values({ "2025Q1": 100 });
/// mixed.forecast({ method: "growth_pct", params: { rate: 0.05 } });
/// const model = mixed.build().build();
/// const evaluator = new statements.Evaluator();
/// const result = evaluator.evaluate(model);
/// if (result.cells.revenue["2025Q2"].value !== 105) throw new Error("Unexpected forecast");
/// evaluator.free();
/// ```
#[wasm_bindgen(js_name = MixedNodeBuilder)]
pub struct JsMixedNodeBuilder {
    inner: Option<MixedNodeBuilder>,
}

impl JsMixedNodeBuilder {
    fn take(&mut self) -> Result<MixedNodeBuilder, JsValue> {
        self.inner
            .take()
            .ok_or_else(|| invalid("MixedNodeBuilder has already been consumed"))
    }

    fn builder_mut(&mut self) -> Result<&mut MixedNodeBuilder, JsValue> {
        self.inner
            .as_mut()
            .ok_or_else(|| invalid("MixedNodeBuilder has already been consumed"))
    }
}

#[wasm_bindgen(js_class = MixedNodeBuilder)]
impl JsMixedNodeBuilder {
    /// Set explicit values, which take precedence over forecast and formula.
    ///
    /// Twin of Python `MixedNodeBuilder.values` (Rust `MixedNodeBuilder::values`).
    ///
    /// @param values - Object mapping period id (e.g. `"2025Q1"`) to a number or a `Money` wire object (`{amount, currency}`).
    /// @throws Error with kind `validation` if `values` is malformed or the builder was consumed.
    pub fn values(
        &mut self,
        #[wasm_bindgen(
            unchecked_param_type = "Record<string, generated.statements.AmountOrScalar> | string"
        )]
        values: JsValue,
    ) -> Result<(), JsValue> {
        let values: IndexMap<PeriodId, AmountOrScalar> = from_js_json(&values, "values")?;
        let values: Vec<(PeriodId, AmountOrScalar)> = values.into_iter().collect();
        self.builder_mut()?.values(&values);
        Ok(())
    }

    /// Set the forecast used in forecast periods without an explicit value.
    ///
    /// Twin of Python `MixedNodeBuilder.forecast` (Rust
    /// `MixedNodeBuilder::forecast`).
    ///
    /// @param forecastSpec - `ForecastSpec` (`method` plus `params`, e.g. `{ method: "growth_pct", params: { rate: 0.05 } }`; object or JSON). `params` must hold exactly the method's parameters: an unknown key, a missing or `null` parameter, or a value of the wrong JSON type fails `build()` with kind `validation`.
    /// @throws Error with kind `validation` if `forecastSpec` is malformed or the builder was consumed.
    pub fn forecast(
        &mut self,
        #[wasm_bindgen(
            js_name = "forecastSpec",
            unchecked_param_type = "generated.statements.ForecastSpec | string"
        )]
        forecast_spec: JsValue,
    ) -> Result<(), JsValue> {
        let spec: ForecastSpec = crate::utils::input::from_js_json(&forecast_spec, "forecastSpec")?;
        self.builder_mut()?.forecast(spec);
        Ok(())
    }

    /// Set the fallback formula used when no value or forecast applies.
    ///
    /// Twin of Python `MixedNodeBuilder.formula` (Rust
    /// `MixedNodeBuilder::formula`). A failed call leaves the builder
    /// usable.
    ///
    /// @param formula - Statements DSL expression, e.g. `"lag(revenue, 1) * 1.05"`.
    /// @throws Error with kind `validation` if the formula is blank or does not parse and compile, or the builder was consumed.
    pub fn formula(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] formula: JsValue,
    ) -> Result<(), JsValue> {
        let formula = js_string(&formula, "formula")?;
        self.builder_mut()?.formula(formula).map_err(to_js_err)?;
        Ok(())
    }

    /// Set the human-readable node name.
    ///
    /// Twin of Python `MixedNodeBuilder.name` (Rust `MixedNodeBuilder::name`).
    ///
    /// @param name - Display name shown in reports.
    /// @throws Error with kind `validation` if the builder was consumed.
    pub fn name(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "string")] name: JsValue,
    ) -> Result<(), JsValue> {
        let name = js_string(&name, "name")?;
        self.builder_mut()?.name(name);
        Ok(())
    }

    /// Declare how this line rolls up to a coarser reporting frequency.
    ///
    /// Twin of Python `MixedNodeBuilder.rollup` (Rust `MixedNodeBuilder::rollup`).
    ///
    /// @param rollup - `"sum"` for flows, `"period_end"` for balances and trailing metrics, `"formula"` for ratios. A rollup rejects `"formula"` on a node without a formula, and a `RollupSpec` entry for the node overrides this declaration.
    /// @throws Error with kind `validation` if `rollup` is not a recognized method or the builder was consumed.
    pub fn rollup(
        &mut self,
        #[wasm_bindgen(unchecked_param_type = "generated.statements.RollupMethod")] rollup: JsValue,
    ) -> Result<(), JsValue> {
        let method: RollupMethod = js_wire(&rollup, "rollup")?;
        self.builder_mut()?.rollup(method);
        Ok(())
    }

    /// Finish the node and return the model builder.
    ///
    /// Twin of Python `MixedNodeBuilder.build` (Rust `MixedNodeBuilder::build`).
    /// This builder is consumed.
    ///
    /// @returns The `ModelBuilder` holding the finished node, ready for more nodes or `build`.
    /// @throws Error with kind `validation` if the node is invalid or the builder was consumed.
    pub fn build(&mut self) -> Result<JsModelBuilder, JsValue> {
        let builder = self.take()?;
        let ready = builder.build().map_err(to_js_err)?;
        Ok(JsModelBuilder { inner: Some(ready) })
    }
}
