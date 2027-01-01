//! Columnar views of captured prices. Every join uses the original path or node identity.

use super::{CaptureBudget, CapturedPath, PathDataset, TreeDataset, TreeNode};
use finstack_quant_core::cashflow::CashFlow;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn as Column, TableColumnData as Data, TableEnvelope};
use finstack_quant_core::{Error, Result};
use std::collections::BTreeSet;

fn id(value: usize) -> Result<i64> {
    i64::try_from(value)
        .map_err(|_| Error::Validation(format!("capture index {value} exceeds i64")))
}

fn indices(name: &str, values: impl Iterator<Item = usize>) -> Result<Column> {
    Ok(Column::new(
        name,
        Data::Int64(values.map(id).collect::<Result<_>>()?),
    ))
}

fn optional_indices(name: &str, values: impl Iterator<Item = Option<usize>>) -> Result<Column> {
    let cells = values
        .map(|v| v.map(id).transpose())
        .collect::<Result<_>>()?;
    Ok(Column::new(name, Data::NullableInt64(cells)))
}

fn over_budget_count() -> Error {
    Error::Validation("captured path count exceeds u32".into())
}

fn floats(name: &str, values: impl Iterator<Item = f64>) -> Column {
    Column::new(name, Data::Float64(values.collect()))
}

fn optional(name: &str, values: impl Iterator<Item = Option<f64>>) -> Column {
    Column::new(name, Data::NullableFloat64(values.collect()))
}

fn dates(name: &str, values: impl Iterator<Item = Option<Date>>) -> Column {
    Column::new(name, Data::NullableDate(values.collect()))
}

// The expanded, rectangular projection can be larger than the input, especially
// for named outcomes that occur on very few paths.
fn check_layout(rows: usize, bytes_per_row: usize) -> Result<()> {
    if rows.saturating_mul(bytes_per_row) > MAX_WORKSPACE_BYTES {
        return Err(Error::Validation(
            "capture table exceeds the workspace limit".into(),
        ));
    }
    Ok(())
}

// Ragged paths have no exact iterator size hint. Reserve each output column
// once so growing a long refined grid cannot double the admitted capacity.
fn grid_column<T>(budget: &mut CaptureBudget, count: usize) -> Result<Vec<T>> {
    budget.charge(count.saturating_mul(size_of::<T>()))?;
    let mut column = Vec::new();
    column
        .try_reserve_exact(count)
        .map_err(|_| super::over_budget())?;
    Ok(column)
}

fn grid(path: &CapturedPath, simulation: bool) -> (&[f64], &[f64]) {
    if simulation {
        (&path.simulation_times, &path.simulation_states)
    } else {
        (&path.times, &path.states)
    }
}

impl PathDataset {
    /// Cross-sectional statistics of every captured coordinate at every knot.
    ///
    /// Paths that stopped before the horizon (for example on early exercise)
    /// count only at the knots they reached; each row's `count` says how many
    /// paths it reads. Columns and running semantics are those of
    /// [`crate::monte_carlo::simulate::path_statistics`].
    ///
    /// # Arguments
    ///
    /// * `quantiles` - Probabilities in `[0, 1]` of the cross-sectional
    ///   quantiles to add, each as a column `q` plus its percentage
    ///   (`0.25` gives `q25`). May be empty.
    ///
    /// # Errors
    ///
    /// Returns a validation error when states were not retained, two paths
    /// disagree on the times of a shared knot, the projection exceeds the
    /// workspace limit, or a quantile is outside `[0, 1]` or repeated.
    pub fn statistics(&self, quantiles: &[f64]) -> Result<TableEnvelope> {
        let (values, observed, _) = self.dense()?;
        let longest = self
            .paths
            .iter()
            .max_by_key(|path| path.times.len())
            .map(|path| path.times.as_slice())
            .unwrap_or_default();
        if self
            .paths
            .iter()
            .any(|path| !longest.starts_with(&path.times))
        {
            return Err(Error::Validation(
                "captured paths do not share one knot grid".into(),
            ));
        }
        let names: Vec<String> = self.factors.iter().map(|f| f.name.clone()).collect();
        crate::monte_carlo::simulate::path_statistics(
            &crate::monte_carlo::simulate::PathGrid {
                values: &values,
                observed: Some(&observed),
                paths: self.paths.len(),
                times: longest,
                factor_names: &names,
            },
            quantiles,
        )
    }

    /// Summarize each per-path outcome over the retained paths.
    ///
    /// One row per outcome in the order of [`Self::outcomes_table`]: `pv`,
    /// `settlement`, `draw_spread_attribution`, `control`, `termination_step`, then
    /// the named product outcomes. A path counts for an outcome when it
    /// records one, so the `termination_step` count is the number of paths
    /// that stopped before the horizon (such as early exercise) and
    /// `zero_count` of `settlement` the number that paid nothing.
    ///
    /// # Returns
    ///
    /// A table with columns `outcome`, `count`, `mean`, `std_dev` (sample;
    /// null below two values), `min`, `q25`, `q50`, `q75` (quartiles by
    /// linear interpolation at rank `(count - 1) * p`, as in
    /// [`super::DistributionSummary`]), `max`, `zero_count` and `share_zero`
    /// (of `count`). Statistics of an outcome no path records are null.
    ///
    /// # Errors
    ///
    /// Returns the non-finite errors of the core statistics.
    pub fn outcome_statistics(&self) -> Result<TableEnvelope> {
        let rows = &self.paths;
        let mut series: Vec<(String, Vec<f64>)> = vec![
            ("pv".into(), rows.iter().map(|p| p.pv).collect()),
            (
                "settlement".into(),
                rows.iter()
                    .filter_map(|p| p.settlement.map(|v| v.amount()))
                    .collect(),
            ),
            (
                "draw_spread_attribution".into(),
                rows.iter()
                    .filter_map(|p| p.draw_spread_attribution)
                    .collect(),
            ),
            (
                "control".into(),
                rows.iter().filter_map(|p| p.control).collect(),
            ),
            (
                "termination_step".into(),
                rows.iter()
                    .filter_map(|p| p.termination_step.map(|step| step as f64))
                    .collect(),
            ),
        ];
        let names = rows
            .iter()
            .flat_map(|p| p.outcomes.keys())
            .collect::<BTreeSet<_>>();
        for name in names {
            series.push((
                name.clone(),
                rows.iter()
                    .filter_map(|p| p.outcomes.get(name).copied())
                    .collect(),
            ));
        }
        let mut outcome = Vec::with_capacity(series.len());
        let mut count = Vec::with_capacity(series.len());
        let mut mean = Vec::with_capacity(series.len());
        let mut std_dev = Vec::with_capacity(series.len());
        let mut min = Vec::with_capacity(series.len());
        let mut max = Vec::with_capacity(series.len());
        let mut quartiles = [
            Vec::with_capacity(series.len()),
            Vec::with_capacity(series.len()),
            Vec::with_capacity(series.len()),
        ];
        let mut zero_count = Vec::with_capacity(series.len());
        let mut share_zero = Vec::with_capacity(series.len());
        for (name, mut values) in series {
            let (m, var) = finstack_quant_core::math::stats::mean_var(&values)?;
            values.sort_unstable_by(f64::total_cmp);
            for (column, p) in quartiles.iter_mut().zip([0.25, 0.5, 0.75]) {
                column.push(finstack_quant_core::math::stats::quantile_sorted(
                    &values, p,
                )?);
            }
            let zeros = values.iter().filter(|v| **v == 0.0).count();
            let n = values.len();
            outcome.push(name);
            count.push(u32::try_from(n).map_err(|_| over_budget_count())?);
            mean.push(m);
            std_dev.push(var.map(f64::sqrt));
            min.push(values.iter().copied().reduce(f64::min));
            max.push(values.iter().copied().reduce(f64::max));
            zero_count.push(u32::try_from(zeros).map_err(|_| over_budget_count())?);
            share_zero.push((n > 0).then(|| zeros as f64 / n as f64));
        }
        let [q25, q50, q75] = quartiles;
        TableEnvelope::new(
            vec![
                Column::new("outcome", Data::String(outcome)),
                Column::new("count", Data::UInt32(count)),
                Column::new("mean", Data::NullableFloat64(mean)),
                Column::new("std_dev", Data::NullableFloat64(std_dev)),
                Column::new("min", Data::NullableFloat64(min)),
                Column::new("q25", Data::NullableFloat64(q25)),
                Column::new("q50", Data::NullableFloat64(q50)),
                Column::new("q75", Data::NullableFloat64(q75)),
                Column::new("max", Data::NullableFloat64(max)),
                Column::new("zero_count", Data::UInt32(zero_count)),
                Column::new("share_zero", Data::NullableFloat64(share_zero)),
            ],
            Default::default(),
        )
    }

    fn table(&self, source: &str, columns: Vec<Column>) -> Result<TableEnvelope> {
        let mut meta = TableEnvelope::metadata_with_layout("long", source);
        meta.insert("model".into(), self.model.clone().into());
        meta.insert("currency".into(), self.currency.to_string().into());
        meta.insert("num_paths_total".into(), self.num_paths_total.into());
        if let Some(basis) = &self.basis {
            meta.insert("basis".into(), basis.clone().into());
        }
        if let Some(as_of) = self.as_of {
            meta.insert("as_of".into(), as_of.to_string().into());
        }
        if let Some(start) = self.chunk_start {
            meta.insert("chunk_start".into(), start.into());
        }
        TableEnvelope::new(columns, meta)
    }

    /// Project one row per retained knot, ordered by physical path ID and step.
    ///
    /// Time is in model years. Civil dates and intermediate payoff observations
    /// are nullable. Each state coordinate carries its factor name and unit.
    /// A path that ended early contributes only the knots actually observed.
    ///
    /// # Errors
    ///
    /// Returns a validation error for malformed coordinates, duplicate column
    /// names, out-of-range IDs or a projection exceeding the workspace limit.
    pub fn points_table(&self) -> Result<TableEnvelope> {
        self.grid_table(false)
    }

    /// Export the engine's refined simulation knots in physical path order.
    ///
    /// Step indices refer to the simulation grid. Times are in model years,
    /// with each simulated coordinate in the units of its factor descriptor.
    /// This table is empty when the engine reported no separate simulation grid.
    ///
    /// # Errors
    ///
    /// Returns a validation error for malformed coordinates, duplicate column
    /// names, out-of-range IDs or a projection exceeding the workspace limit.
    pub fn simulation_table(&self) -> Result<TableEnvelope> {
        self.grid_table(true)
    }

    fn grid_table(&self, simulation: bool) -> Result<TableEnvelope> {
        let (source, factors) = if simulation {
            ("capture.simulation", &self.simulation_factors)
        } else {
            ("capture.points", &self.factors)
        };
        let dim = if self.request.states {
            factors.len()
        } else {
            0
        };
        let count = self.paths.iter().try_fold(0usize, |count, path| {
            let (times, states) = grid(path, simulation);
            if times.len().checked_mul(dim) != Some(states.len()) {
                return Err(Error::Validation(
                    "captured state dimensions disagree with the grid".into(),
                ));
            }
            count
                .checked_add(times.len())
                .ok_or_else(super::over_budget)
        })?;
        let mut budget = CaptureBudget::default();
        let mut ids = grid_column(&mut budget, count)?;
        let mut steps = grid_column(&mut budget, count)?;
        let mut times = grid_column(&mut budget, count)?;
        let observations = if simulation { 0 } else { count };
        let mut dates = grid_column(&mut budget, observations)?;
        let mut payoffs = grid_column(&mut budget, observations)?;
        let mut coordinates: Vec<Vec<f64>> = grid_column(&mut budget, dim)?;
        for _ in 0..dim {
            coordinates.push(grid_column(&mut budget, count)?);
        }
        for path in &self.paths {
            let path_id = id(path.path_id)?;
            let (knots, states) = grid(path, simulation);
            for (step, &time) in knots.iter().enumerate() {
                ids.push(path_id);
                steps.push(id(step)?);
                times.push(time);
                if !simulation {
                    dates.push(path.dates.get(step).copied().flatten());
                    payoffs.push(path.payoffs.get(step).copied().flatten());
                }
            }
            if dim > 0 {
                for values in states.chunks_exact(dim) {
                    for (column, &value) in coordinates.iter_mut().zip(values) {
                        column.push(value);
                    }
                }
            }
        }
        let mut columns = vec![
            Column::new("path_id", Data::Int64(ids)),
            Column::new("step", Data::Int64(steps)),
            Column::new("time", Data::Float64(times)),
        ];
        if !simulation {
            columns.push(Column::new("date", Data::NullableDate(dates)));
            columns.push(Column::new("payoff", Data::NullableFloat64(payoffs)));
        }
        for (factor, values) in factors.iter().zip(coordinates) {
            let mut column = Column::new(&factor.name, Data::Float64(values));
            column
                .metadata
                .insert("unit".into(), factor.unit.clone().into());
            columns.push(column);
        }
        self.table(source, columns)
    }

    /// Project physical-path PVs and the actual estimator group for each leg.
    ///
    /// Currency is stored in table metadata. Named product outcomes follow
    /// the standard columns in sorted order. Missing values remain null, including
    /// absent antithetic or randomized Sobol identities.
    ///
    /// # Errors
    ///
    /// Returns a validation error for out-of-range IDs, duplicate names or a
    /// rectangular projection exceeding the workspace limit.
    pub fn outcomes_table(&self) -> Result<TableEnvelope> {
        let rows = &self.paths;
        let names = rows
            .iter()
            .flat_map(|p| p.outcomes.keys())
            .collect::<BTreeSet<_>>();
        check_layout(
            rows.len(),
            160usize.saturating_add(names.len().saturating_mul(16)),
        )?;
        let mut columns = vec![
            indices("path_id", rows.iter().map(|p| p.path_id))?,
            indices("group", rows.iter().map(|p| p.group))?,
            Column::new(
                "antithetic",
                Data::NullableBoolean(rows.iter().map(|p| p.antithetic).collect()),
            ),
            optional_indices("partner", rows.iter().map(|p| p.partner))?,
            optional_indices("replicate", rows.iter().map(|p| p.replicate))?,
            optional_indices("point_index", rows.iter().map(|p| p.point_index))?,
            optional_indices("termination_step", rows.iter().map(|p| p.termination_step))?,
            floats("pv", rows.iter().map(|p| p.pv)),
            optional(
                "draw_spread_attribution",
                rows.iter().map(|p| p.draw_spread_attribution),
            ),
            optional("control", rows.iter().map(|p| p.control)),
            optional(
                "settlement",
                rows.iter().map(|p| p.settlement.map(|v| v.amount())),
            ),
        ];
        for name in names {
            columns.push(optional(
                name,
                rows.iter().map(|p| p.outcomes.get(name).copied()),
            ));
        }
        self.table("capture.outcomes", columns)
    }

    /// Export path events in emission order with model times in years, including
    /// off-grid observations and available exercise and continuation values.
    ///
    /// # Errors
    ///
    /// Returns a validation error for out-of-range path or step IDs or an
    /// oversized projection.
    pub fn events_table(&self) -> Result<TableEnvelope> {
        let rows = || {
            self.paths
                .iter()
                .flat_map(|p| p.events.iter().map(move |e| (p.path_id, e)))
        };
        check_layout(rows().count(), 96)?;
        self.table(
            "capture.events",
            vec![
                indices("path_id", rows().map(|(path, _)| path))?,
                indices("step", rows().map(|(_, e)| e.step))?,
                floats("time", rows().map(|(_, e)| e.time)),
                Column::new(
                    "kind",
                    Data::String(rows().map(|(_, e)| e.kind.clone()).collect()),
                ),
                optional("value", rows().map(|(_, e)| e.value)),
                optional("continuation", rows().map(|(_, e)| e.continuation)),
                optional("exercise", rows().map(|(_, e)| e.exercise)),
            ],
        )
    }

    /// Count path events by kind.
    ///
    /// One row per event kind (such as `exercise`, `continue`, `settlement`
    /// or `knock_out`), in alphabetical order, with the number of events and
    /// the number of retained paths that record at least one of that kind.
    ///
    /// # Returns
    ///
    /// A table with columns `kind`, `events` and `paths`.
    ///
    /// # Errors
    ///
    /// Returns a validation error when a count exceeds `u32`.
    pub fn event_counts(&self) -> Result<TableEnvelope> {
        let mut counts = std::collections::BTreeMap::<&str, (u32, u32)>::new();
        for path in &self.paths {
            let mut seen = BTreeSet::new();
            for event in &path.events {
                let entry = counts.entry(event.kind.as_str()).or_default();
                entry.0 = entry.0.checked_add(1).ok_or_else(over_budget_count)?;
                if seen.insert(event.kind.as_str()) {
                    entry.1 = entry.1.checked_add(1).ok_or_else(over_budget_count)?;
                }
            }
        }
        self.table(
            "capture.event_counts",
            vec![
                Column::new(
                    "kind",
                    Data::String(counts.keys().map(|k| (*k).to_owned()).collect()),
                ),
                Column::new(
                    "events",
                    Data::UInt32(counts.values().map(|c| c.0).collect()),
                ),
                Column::new(
                    "paths",
                    Data::UInt32(counts.values().map(|c| c.1).collect()),
                ),
            ],
        )
    }

    /// Export signed path payments and schedule rows without aggregating or
    /// applying any discount. Separate emitting model times from payment times
    /// and civil dates. Report each payment's own discount when supplied,
    /// otherwise use an exact payment-date match in the path's bank discounts.
    /// Contractual reset, accrual and balance dates remain independent.
    ///
    /// # Errors
    ///
    /// Returns a validation error for out-of-range path or step IDs or an
    /// oversized projection.
    pub fn cashflows_table(&self) -> Result<TableEnvelope> {
        let rows = || self.paths.iter().flat_map(cash_rows);
        check_layout(rows().count(), 224)?;
        self.table(
            "capture.cashflows",
            vec![
                indices("path_id", rows().map(|r| r.path.path_id))?,
                optional_indices("step", rows().map(|r| r.step))?,
                optional("time", rows().map(|r| r.time)),
                optional("payment_time", rows().map(|r| r.payment_time)),
                dates("payment_date", rows().map(|r| r.payment_date)),
                Column::new(
                    "component",
                    Data::String(
                        rows()
                            .map(|r| match r.flow {
                                Some(flow) => flow.get_kind().to_string(),
                                None => r.component.to_owned(),
                            })
                            .collect(),
                    ),
                ),
                floats("amount", rows().map(|r| r.amount.amount())),
                Column::new(
                    "currency",
                    Data::String(rows().map(|r| r.amount.currency().to_string()).collect()),
                ),
                optional(
                    "discount_factor",
                    rows().map(|r| {
                        r.discount_factor.or_else(|| {
                            let discounts = r.path.bank_discounts.as_ref()?;
                            let date = r.payment_date?;
                            let ix = discounts.binary_search_by_key(&date, |(d, _)| *d).ok()?;
                            discounts.get(ix).map(|(_, value)| *value)
                        })
                    }),
                ),
                dates("reset_date", rows().map(|r| r.flow?.get_reset_date())),
                dates(
                    "accrual_start",
                    rows().map(|r| Some(r.flow?.get_accrual().as_ref()?.get_start())),
                ),
                dates(
                    "accrual_end",
                    rows().map(|r| Some(r.flow?.get_accrual().as_ref()?.get_end())),
                ),
                optional(
                    "accrual_factor",
                    rows().map(|r| r.flow.map(CashFlow::get_accrual_factor)),
                ),
                optional("rate", rows().map(|r| r.flow?.get_rate())),
                optional(
                    "principal_delta",
                    rows().map(|r| Some(r.flow?.get_principal_delta()?.amount())),
                ),
                dates("principal_date", rows().map(|r| r.flow?.get_balance_date())),
            ],
        )
    }
}

// Borrow the two sources directly. The complete schedules remain in the paths.
struct CashRow<'a> {
    path: &'a CapturedPath,
    step: Option<usize>,
    time: Option<f64>,
    payment_time: Option<f64>,
    payment_date: Option<Date>,
    discount_factor: Option<f64>,
    component: &'a str,
    amount: Money,
    flow: Option<&'a CashFlow>,
}

fn cash_rows(path: &CapturedPath) -> impl Iterator<Item = CashRow<'_>> {
    let emitted = path.cashflows.iter().map(move |cf| CashRow {
        path,
        step: Some(cf.step),
        time: Some(cf.time),
        payment_time: cf.payment_time,
        payment_date: cf.payment_date,
        discount_factor: cf.discount_factor,
        component: &cf.component,
        amount: cf.amount,
        flow: None,
    });
    let scheduled = path
        .schedule
        .iter()
        .flat_map(|s| s.get_flows())
        .map(move |flow| CashRow {
            path,
            step: None,
            time: None,
            payment_time: None,
            payment_date: Some(flow.get_date()),
            discount_factor: None,
            component: "",
            amount: flow.get_amount(),
            flow: Some(flow),
        });
    emitted.chain(scheduled)
}

impl TreeDataset {
    fn table(&self, source: &str, columns: Vec<Column>) -> Result<TableEnvelope> {
        let mut meta = TableEnvelope::metadata_with_layout("long", source);
        meta.insert("model".into(), self.model.clone().into());
        meta.insert("total_steps".into(), self.total_steps.into());
        meta.insert("start_step".into(), self.start_step.into());
        meta.insert("end_step".into(), self.end_step.into());
        meta.insert("truncated".into(), self.truncated.into());
        meta.insert("root_value".into(), self.root_value.into());
        meta.insert("currency".into(), self.currency.clone().into());
        meta.insert("quantity".into(), self.quantity.into());
        meta.insert("basis".into(), self.basis.clone().into());
        meta.insert("reference_price".into(), self.reference_price.into());
        meta.insert(
            "settlement_discount_factor".into(),
            self.settlement_discount_factor.into(),
        );
        meta.insert("pre_settlement_pv".into(), self.pre_settlement_pv.into());
        TableEnvelope::new(columns, meta)
    }

    fn node_rows(&self, source: &str, include: fn(&TreeNode) -> bool) -> Result<TableEnvelope> {
        let rows = || self.nodes.iter().filter(|n| include(n));
        check_layout(rows().count(), 384)?;
        let field = |name, read: fn(&TreeNode) -> Option<f64>| optional(name, rows().map(read));
        self.table(
            source,
            vec![
                indices("step", rows().map(|n| n.step))?,
                indices("index", rows().map(|n| n.index))?,
                floats("time", rows().map(|n| n.time)),
                field("spot", |n| n.spot),
                field("cum_spot", |n| n.cum_spot),
                field("short_rate", |n| n.short_rate),
                field("hazard_rate", |n| n.hazard_rate),
                field("state_price", |n| n.state_price),
                field("discount_factor", |n| n.discount_factor),
                field("cash_discount_factor", |n| n.cash_discount_factor),
                field("recovery", |n| n.recovery),
                field("survival_probability", |n| n.survival_probability),
                field("continuation", |n| n.continuation),
                field("exercise_value", |n| n.exercise_value),
                field("cum_exercise_value", |n| n.cum_exercise_value),
                field("conversion_value", |n| n.conversion_value),
                field("call_value", |n| n.call_value),
                field("call_friction", |n| n.call_friction),
                field("call_probability", |n| n.call_probability),
                field("put_value", |n| n.put_value),
                Column::nullable_string("decision", rows().map(|n| n.decision.as_deref())),
                field("cashflow", |n| n.cashflow),
                field("raw_value", |n| n.raw_value),
                field("value", |n| n.value),
                field("cash_value", |n| n.cash_value),
            ],
        )
    }

    /// Export actual node states and rollback quantities in native model units.
    /// Each (step, index) pair identifies a node on the full valuation grid.
    /// Metadata records the window, scaling and root price where available.
    ///
    /// # Errors
    ///
    /// Returns a validation error for out-of-range IDs or an oversized projection.
    pub fn nodes_table(&self) -> Result<TableEnvelope> {
        self.node_rows("capture.nodes", |_| true)
    }

    /// Project each retained transition from (step, parent) to (step + 1, child)
    /// with its conditional probability. The optional natural logarithm preserves
    /// very small transition weights from log-space rollbacks even when their
    /// linear probabilities round to zero. The last visible level has no outgoing
    /// edges even when the underlying pricing grid continues.
    ///
    /// # Errors
    ///
    /// Returns a validation error for out-of-range IDs or an oversized projection.
    pub fn edges_table(&self) -> Result<TableEnvelope> {
        let rows = &self.edges;
        check_layout(rows.len(), 48)?;
        self.table(
            "capture.edges",
            vec![
                indices("step", rows.iter().map(|e| e.step))?,
                indices("parent", rows.iter().map(|e| e.parent))?,
                indices("child", rows.iter().map(|e| e.child))?,
                floats("probability", rows.iter().map(|e| e.probability)),
                optional("log_probability", rows.iter().map(|e| e.log_probability)),
            ],
        )
    }

    /// Export nodes with a recorded action or cashflow, including holds and
    /// explicit zero payments, in the same layout as the full node table.
    ///
    /// # Errors
    ///
    /// Returns a validation error for out-of-range IDs or an oversized projection.
    pub fn events_table(&self) -> Result<TableEnvelope> {
        self.node_rows("capture.tree_events", |n| {
            n.decision.is_some() || n.cashflow.is_some()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{
        CapturedCashflow, FactorDescriptor, PathRecorder, PathRequest, PricingEvent, TreeEdge,
    };
    use finstack_quant_cashflows::builder::CashFlowSchedule;
    use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
    use finstack_quant_core::currency::Currency;

    use time::macros::date;

    fn data<'a>(table: &'a TableEnvelope, name: &str) -> &'a Data {
        &table.column(name).expect("column exists").data
    }

    /// Three paths on knots 0, 0.25 and 1: path 3 stops after 0.25 with a
    /// zero PV and a zero rebate, the others reach 11.5 and PV 1.48. By hand:
    /// two paths reach the last knot (mean spot 11.5), one PV in three is
    /// zero, and one path terminated early.
    #[test]
    fn captured_statistics_count_only_reached_knots_and_recorded_outcomes() -> Result<()> {
        let mut recorder = PathRecorder::new(
            PathRequest::sample(3, 17),
            10,
            Currency::USD,
            "one_factor",
            &["spot"],
        )?;
        for id in [2, 3, 5] {
            let mut p = CapturedPath::new(id);
            p.point(0., &[10.], None);
            p.point(0.25, &[11.], None);
            if id == 3 {
                p.termination_step = Some(1);
                p.outcomes.insert("rebate".into(), 0.0);
            } else {
                p.point(1., &[11.5], None);
                p.pv = 1.48;
            }
            recorder.push(p);
        }
        let paths = recorder.finish().paths.expect("paths");
        let stats = paths.statistics(&[])?;
        assert_eq!(data(&stats, "time"), &Data::Float64(vec![0., 0.25, 1.]));
        assert_eq!(data(&stats, "count"), &Data::UInt32(vec![3, 3, 2]));
        assert_eq!(
            data(&stats, "mean"),
            &Data::NullableFloat64(vec![Some(10.), Some(11.), Some(11.5)])
        );
        let outcomes = paths.outcome_statistics()?;
        assert_eq!(
            data(&outcomes, "outcome"),
            &Data::String(
                [
                    "pv",
                    "settlement",
                    "draw_spread_attribution",
                    "control",
                    "termination_step",
                    "rebate"
                ]
                .map(String::from)
                .to_vec()
            )
        );
        assert_eq!(
            data(&outcomes, "count"),
            &Data::UInt32(vec![3, 0, 0, 0, 1, 1])
        );
        assert_eq!(
            data(&outcomes, "zero_count"),
            &Data::UInt32(vec![1, 0, 0, 0, 0, 1])
        );
        let Data::NullableFloat64(share) = data(&outcomes, "share_zero") else {
            panic!("share_zero");
        };
        assert!((share[0].expect("pv") - 1.0 / 3.0).abs() < 1e-15);
        assert_eq!(share[1], None);
        // PVs sorted are 0, 1.48, 1.48: rank (3 - 1) * p gives 0.74 at the
        // lower quartile and 1.48 at the median and upper quartile.
        let Data::NullableFloat64(q25) = data(&outcomes, "q25") else {
            panic!("q25");
        };
        assert!((q25[0].expect("pv") - 0.74).abs() < 1e-15);
        assert_eq!(q25[1], None);
        assert_eq!(q25[4..], [Some(1.0), Some(0.0)]);
        for name in ["q50", "q75"] {
            let Data::NullableFloat64(column) = data(&outcomes, name) else {
                panic!("{name}");
            };
            assert_eq!(column[0], Some(1.48), "{name}");
        }
        Ok(())
    }

    #[test]
    fn event_counts_count_events_and_the_paths_that_record_them() -> Result<()> {
        let mut request = PathRequest::sample(3, 17);
        request.events = true;
        let mut recorder = PathRecorder::new(request, 10, Currency::USD, "one_factor", &["spot"])?;
        // Path 2 continues twice and exercises; path 3 continues once and
        // exercises; path 5 records nothing.
        for (id, kinds) in [
            (2, &["continue", "continue", "exercise"][..]),
            (3, &["continue", "exercise"][..]),
            (5, &[][..]),
        ] {
            let mut p = CapturedPath::new(id);
            for step in 0..3 {
                p.point(0.1 * step as f64, &[10.], None);
            }
            for (step, kind) in kinds.iter().enumerate() {
                p.events.push(PricingEvent {
                    step,
                    time: 0.1 * step as f64,
                    kind: (*kind).into(),
                    ..Default::default()
                });
            }
            recorder.push(p);
        }
        let capture = recorder.finish();
        capture.validate()?;
        let counts = capture.paths.expect("paths").event_counts()?;
        assert_eq!(
            data(&counts, "kind"),
            &Data::String(vec!["continue".into(), "exercise".into()])
        );
        assert_eq!(data(&counts, "events"), &Data::UInt32(vec![3, 2]));
        assert_eq!(data(&counts, "paths"), &Data::UInt32(vec![2, 2]));
        Ok(())
    }

    #[test]
    fn capture_table_keeps_real_ids_sparse_outcomes_and_early_termination() -> Result<()> {
        let mut request = PathRequest::sample(3, 17).with_payoffs();
        request.events = true;
        let mut recorder = PathRecorder::new(
            request,
            10,
            Currency::USD,
            "two_factor",
            &["spot", "variance"],
        )?;
        for id in [2, 3, 5] {
            let mut p = CapturedPath::new(id);
            p.pair(id / 2, id % 2 != 0);
            p.point(0., &[10., 0.04], None);
            p.point(0.25, &[11., 0.01], Some(0.0));
            if id == 3 {
                p.termination_step = Some(1);
                p.outcomes.insert("rebate".into(), 0.0);
                p.events.push(PricingEvent {
                    step: 1,
                    time: 0.2,
                    kind: "knock_out".into(),
                    value: Some(0.),
                    ..Default::default()
                });
            } else {
                p.point(1., &[11.5, 0.02], Some(1.5));
                p.pv = 1.48;
            }
            recorder.push(p);
        }
        let capture = recorder.finish();
        capture.validate()?;
        let paths = capture.paths.unwrap();
        let points = paths.points_table()?;
        let (states, present, width) = paths.dense()?;
        assert_eq!(width, 3);
        assert_eq!(states.len(), 18);
        assert_eq!(
            present,
            [true, true, true, true, true, false, true, true, true]
        );
        assert!(states[10..12].iter().all(|v| v.is_nan()));
        assert_eq!(paths.terminal_values(0)?, [11.5, 11., 11.5]);
        assert!(paths.terminal_values(2).is_err());
        assert_eq!(
            data(&points, "path_id"),
            &Data::Int64(vec![2, 2, 2, 3, 3, 5, 5, 5])
        );
        assert_eq!(
            data(&points, "spot"),
            &Data::Float64(vec![10., 11., 11.5, 10., 11., 10., 11., 11.5])
        );
        assert_eq!(
            data(&points, "payoff"),
            &Data::NullableFloat64(vec![
                None,
                Some(0.),
                Some(1.5),
                None,
                Some(0.),
                None,
                Some(0.),
                Some(1.5)
            ])
        );
        let outcomes = paths.outcomes_table()?;
        assert_eq!(
            data(&outcomes, "partner"),
            &Data::NullableInt64(vec![Some(3), Some(2), Some(4)])
        );
        assert_eq!(
            data(&outcomes, "rebate"),
            &Data::NullableFloat64(vec![None, Some(0.), None])
        );
        assert_eq!(data(&outcomes, "pv"), &Data::Float64(vec![1.48, 0., 1.48]));
        assert_eq!(
            data(&outcomes, "termination_step"),
            &Data::NullableInt64(vec![None, Some(1), None])
        );
        assert!(paths.simulation_table()?.is_empty());
        let events = paths.events_table()?;
        assert_eq!(data(&events, "time"), &Data::Float64(vec![0.2]));
        assert_eq!(data(&events, "path_id"), &Data::Int64(vec![3]));
        let empty = paths.cashflows_table()?;
        assert!(empty.is_empty());
        assert!(empty.column("component").is_some());
        Ok(())
    }

    #[test]
    fn capture_table_keeps_contract_dates_separate_from_refined_simulation_steps() -> Result<()> {
        let mut recorder =
            PathRecorder::new(PathRequest::all(), 1, Currency::USD, "refined", &["spot"])?;
        let as_of = date!(2026 - 01 - 01);
        let expiry = date!(2027 - 01 - 01);
        let data_set = recorder.dataset_mut();
        data_set.basis = Some("per unit".into());
        data_set.as_of = Some(as_of);
        data_set.simulation_factors = vec![
            FactorDescriptor {
                name: "spot".into(),
                unit: "USD".into(),
            },
            FactorDescriptor {
                name: "short_rate".into(),
                unit: "decimal".into(),
            },
        ];
        let mut p = CapturedPath::new(0);
        p.point(0., &[100.], None);
        p.point(0.2, &[101.], None);
        p.point(1., &[110.], None);
        p.dates = vec![Some(as_of), None, Some(expiry)];
        p.simulation_times = vec![0., 0.1, 0.2, 0.8, 1.];
        p.simulation_states = vec![
            100., 0.02, 100.5, 0.021, 101., 0.023, 108., 0.029, 110., 0.03,
        ];
        recorder.push(p);
        let paths = recorder.finish().paths.unwrap();
        let points = paths.points_table()?;
        let simulation = paths.simulation_table()?;
        for table in [&points, &simulation, &paths.outcomes_table()?] {
            assert_eq!(table.get_metadata()["as_of"], "2026-01-01");
            assert_eq!(table.get_metadata()["basis"], "per unit");
        }
        assert_eq!(
            data(&points, "date"),
            &Data::NullableDate(vec![Some(as_of), None, Some(expiry)])
        );
        assert_eq!(
            data(&points, "spot"),
            &Data::Float64(vec![100., 101., 110.])
        );
        assert_eq!(data(&simulation, "step"), &Data::Int64(vec![0, 1, 2, 3, 4]));
        assert_eq!(
            data(&simulation, "time"),
            &Data::Float64(vec![0., 0.1, 0.2, 0.8, 1.])
        );
        assert_eq!(
            data(&simulation, "spot"),
            &Data::Float64(vec![100., 100.5, 101., 108., 110.])
        );
        assert_eq!(
            data(&simulation, "short_rate"),
            &Data::Float64(vec![0.02, 0.021, 0.023, 0.029, 0.03])
        );
        assert_eq!(
            simulation.column("short_rate").unwrap().metadata["unit"],
            "decimal"
        );
        assert!(simulation.column("date").is_none());
        assert!(simulation.column("payoff").is_none());
        let wire = serde_json::to_value(&paths).unwrap();
        for (key, reserved) in [("factors", "payoff"), ("simulation_factors", "step")] {
            let mut invalid = wire.clone();
            invalid[key][0]["name"] = reserved.into();
            assert!(serde_json::from_value::<PathDataset>(invalid).is_err());
        }
        let mut invalid = wire;
        invalid["paths"][0]["outcomes"]["path_id"] = 3.into();
        assert!(serde_json::from_value::<PathDataset>(invalid).is_err());
        let mut incomplete = paths;
        incomplete.paths[0].simulation_states.pop();
        assert!(incomplete.simulation_table().is_err());
        assert!(incomplete.points_table().is_ok());
        Ok(())
    }

    #[test]
    fn capture_table_charges_cumulative_column_capacity_before_reserving() -> Result<()> {
        let mut budget = CaptureBudget::default();
        budget.charge(CaptureBudget::MAX_BYTES - size_of::<f64>())?;
        let _column = grid_column::<f64>(&mut budget, 1)?;
        assert!(grid_column::<u8>(&mut budget, 1).is_err());
        assert!(grid_column::<f64>(&mut CaptureBudget::default(), usize::MAX).is_err());
        Ok(())
    }

    #[test]
    fn capture_table_uses_applied_payment_discounts_without_assuming_a_common_maturity()
    -> Result<()> {
        let mut recorder =
            PathRecorder::new(PathRequest::all(), 1, Currency::USD, "credit", &["hazard"])?;
        recorder
            .dataset_mut()
            .parameters
            .insert("settlement_discount_factor".into(), 0.91);
        let date = date!(2027 - 01 - 01);
        let mut p = CapturedPath::new(0);
        p.point(0., &[0.02], None);
        p.point(1., &[0.025], None);
        p.bank_discounts = Some(vec![(date, 0.98)]);
        for (payment_time, payment_date, component, amount, discount_factor) in [
            (0.33, None, "draw", -200., Some(0.993)),
            (0.37, None, "recovery", 100., Some(0.99)),
            (1., Some(date), "principal", 500., Some(0.97)),
            (1., Some(date), "coupon", 10., None),
        ] {
            p.cashflows.push(CapturedCashflow {
                step: 1,
                time: payment_time,
                payment_time: Some(payment_time),
                payment_date,
                discount_factor,
                amount: Money::new(amount, Currency::USD)?,
                component: component.into(),
            });
        }
        // Decimal worksheet discounted amounts in USD are -198.60, 99,
        // 485 and 9.80. The settlement uses the separate 0.91 factor.
        p.pv = 395.2;
        p.settlement = Some(Money::from_model_value(434.2857142857143, Currency::USD)?);
        recorder.push(p);
        let capture = recorder.finish();
        capture.validate()?;
        let paths = capture.paths.expect("recorded payment path");
        let table = paths.cashflows_table()?;
        assert_eq!(
            data(&table, "discount_factor"),
            &Data::NullableFloat64(vec![Some(0.993), Some(0.99), Some(0.97), Some(0.98)])
        );
        assert_eq!(
            data(&table, "amount"),
            &Data::Float64(vec![-200., 100., 500., 10.])
        );
        assert_eq!(
            data(&table, "payment_time"),
            &Data::NullableFloat64(vec![Some(0.33), Some(0.37), Some(1.), Some(1.)])
        );
        let outcomes = paths.outcomes_table()?;
        assert_eq!(data(&outcomes, "pv"), &Data::Float64(vec![395.2]));
        assert_eq!(
            data(&outcomes, "settlement"),
            &Data::NullableFloat64(vec![Some(434.2857142857143)])
        );
        Ok(())
    }

    #[test]
    fn capture_table_separates_cashflow_times_and_bank_discounts() -> Result<()> {
        let mut request = PathRequest::all();
        request.cashflows = true;
        let mut recorder = PathRecorder::new(request, 2, Currency::USD, "cash", &["short_rate"])?;
        let mut emitted = CapturedPath::new(0);
        emitted.point(0., &[0.02], None);
        emitted.cashflows.push(CapturedCashflow {
            step: 0,
            time: 0.,
            payment_time: Some(0.3),
            payment_date: None,
            discount_factor: None,
            amount: Money::new(-10., Currency::USD)?,
            component: "fee".into(),
        });
        recorder.push(emitted);
        let payment = date!(2026 - 09 - 30);
        let reset = date!(2026 - 06 - 30);
        let mut scheduled = CapturedPath::new(1);
        scheduled.point(0., &[0.02], None);
        scheduled.bank_discounts = Some(vec![(payment, 0.979)]);
        let coupon = CashFlowParams::new(
            payment,
            Some(reset),
            Money::new(5., Currency::USD)?,
            CFKind::Floating,
            0.25,
            Some(0.02),
        );
        scheduled.schedule = Some(Box::new(CashFlowSchedule::from_flows(
            vec![coupon.build()?],
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: reset,
                balance: finstack_quant_core::money::Money::new(1000., Currency::USD)?,
                through_date: payment,
            }),
            finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            ),
        )?));
        recorder.push(scheduled);
        let capture = recorder.finish();
        capture.validate()?;
        let paths = capture.paths.unwrap();
        let table = paths.cashflows_table()?;
        let mut wire = serde_json::to_value(&paths).unwrap();
        wire["paths"][1]["bank_discounts"] = serde_json::json!([[payment, 0.979], [reset, 0.99]]);
        assert!(serde_json::from_value::<PathDataset>(wire).is_err());
        let mut wrong_currency = paths.clone();
        wrong_currency.currency = Currency::EUR;
        wrong_currency.distribution.as_mut().unwrap().currency = Currency::EUR;
        wrong_currency.paths[0].cashflows.clear();
        assert!(wrong_currency.validate().is_err());
        assert_eq!(
            data(&table, "payment_time"),
            &Data::NullableFloat64(vec![Some(0.3), None])
        );
        assert_eq!(
            data(&table, "payment_date"),
            &Data::NullableDate(vec![None, Some(payment)])
        );
        assert_eq!(
            data(&table, "reset_date"),
            &Data::NullableDate(vec![None, Some(reset)])
        );
        assert_eq!(data(&table, "amount"), &Data::Float64(vec![-10., 5.]));
        assert_eq!(
            data(&table, "discount_factor"),
            &Data::NullableFloat64(vec![None, Some(0.979)])
        );
        assert_eq!(
            paths.paths[1].schedule.as_ref().unwrap().get_flows().len(),
            1
        );
        Ok(())
    }

    #[test]
    fn capture_table_keeps_tree_window_and_zero_claims() -> Result<()> {
        let tree = TreeDataset {
            model: "deterministic".into(),
            total_steps: 5,
            start_step: 2,
            end_step: 3,
            truncated: true,
            quantity: Some(10.),
            root_value: Some(0.91),
            currency: Some("USD".into()),
            basis: None,
            reference_price: None,
            settlement_discount_factor: Some(0.99),
            pre_settlement_pv: Some(0.02),
            nodes: vec![
                TreeNode {
                    step: 2,
                    time: 0.4,
                    cash_discount_factor: Some(0.95),
                    recovery: Some(0.012),
                    value: Some(1.),
                    ..Default::default()
                },
                TreeNode {
                    step: 3,
                    time: 0.6,
                    decision: Some("hold".into()),
                    call_value: Some(1.04),
                    call_friction: Some(0.02),
                    cashflow: Some(0.),
                    raw_value: Some(1.05),
                    value: Some(1.04),
                    ..Default::default()
                },
            ],
            edges: vec![TreeEdge {
                step: 2,
                parent: 0,
                child: 0,
                probability: 1.,
                log_probability: Some(0.),
            }],
        };
        tree.validate()?;
        let nodes = tree.nodes_table()?;
        assert_eq!(data(&nodes, "step"), &Data::Int64(vec![2, 3]));
        assert_eq!(nodes.get_metadata()["root_value"], 0.91);
        assert_eq!(nodes.get_metadata()["settlement_discount_factor"], 0.99);
        assert_eq!(nodes.get_metadata()["pre_settlement_pv"], 0.02);
        assert_eq!(
            data(&nodes, "cash_discount_factor"),
            &Data::NullableFloat64(vec![Some(0.95), None])
        );
        assert_eq!(
            data(&nodes, "recovery"),
            &Data::NullableFloat64(vec![Some(0.012), None])
        );
        let edges = tree.edges_table()?;
        assert_eq!(data(&edges, "probability"), &Data::Float64(vec![1.]));
        assert_eq!(
            data(&edges, "log_probability"),
            &Data::NullableFloat64(vec![Some(0.)])
        );
        let events = tree.events_table()?;
        assert_eq!(
            data(&events, "call_friction"),
            &Data::NullableFloat64(vec![Some(0.02)])
        );
        assert_eq!(
            data(&events, "call_probability"),
            &Data::NullableFloat64(vec![None])
        );
        assert_eq!(
            data(&events, "cashflow"),
            &Data::NullableFloat64(vec![Some(0.)])
        );
        assert_eq!(
            data(&events, "raw_value"),
            &Data::NullableFloat64(vec![Some(1.05)])
        );
        assert_eq!(
            data(&events, "value"),
            &Data::NullableFloat64(vec![Some(1.04)])
        );
        Ok(())
    }
}
