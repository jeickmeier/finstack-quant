# finstack-quant-statements

Period-based financial statement modeling. A model is a directed graph of named
nodes evaluated over a discrete period grid (monthly, quarterly, annual); each
node resolves per period from an explicit value, a forecast, or a formula
written in this crate's DSL.

Higher-level analysis built on top of this engine — DCF, scenario sets,
sensitivity, ECL, backtesting, corkscrew validation, credit scorecards — lives
in [`finstack-quant-statements-analytics`](../statements-analytics/README.md).

Shared calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

## Where it sits

Depends on [`finstack-quant-core`](../core/README.md) (dates, periods, money,
expression engine, `table` envelope), [`finstack-quant-cashflows`](../cashflows/README.md)
(cashflow kinds for capital-structure aggregation), and
[`finstack-quant-valuations`](../valuations/README.md) (typed debt instruments
priced against a `MarketContext`).

Consumed by `finstack-quant-statements-analytics`. Re-exported from the umbrella
crate as `finstack_quant::statements`.

`rayon` is a dependency only on non-`wasm32` targets; there is no cargo feature
that toggles it.

## Precedence: Value > Forecast > Formula

Every node resolution for a `(node, period)` pair walks the same ladder
(`evaluator/precedence.rs`):

1. An explicit value declared for that period wins.
2. Otherwise, if the node carries a `ForecastSpec` **and** the period is not an
   actuals period, the forecast produces the value.
3. Otherwise, the node's `formula_text` is evaluated.
4. Otherwise the node cannot be resolved and evaluation errors.

`NodeType` records which of these a node is allowed to use: `Value`,
`Calculated` (formula only), or `Mixed` (all three). Attaching a forecast with
`ModelBuilder::forecast` upgrades a `Value` or `Calculated` node to `Mixed`, so a
forecast can never silently shadow a formula it was not declared alongside.

The actuals boundary comes from the second argument to `ModelBuilder::periods`
(`actuals_until`). `Evaluator::evaluate_with_market` takes an explicit
`ObservationCutoff`: `FullSnapshot` reads every observation, and
`Through(date)` reads an observation only when its availability date is on or
before that date. A cutoff date needs a model that names its
`source_snapshot` and dates every observation in an actual period; an undated
explicit value in a forecast period is a forecast assumption and stays
visible. Keep an original filing and its revision as two models with different
snapshot identities to replay a past information set.

Node ids are unique. The defining setters (`value`, `compute`, `insert_node`,
`mixed().build()`, `import_observations`) reject a repeated id or a repeated
period; change an existing node with `replace_node`, `remove_node`, or the
atomic `FinancialModelSpec::apply_edits`. `where_clause` names its target
node.

## Public surface

| Module | What you reach for |
|--------|--------------------|
| `builder` | `ModelBuilder`, `MixedNodeBuilder` |
| `types` | `FinancialModelSpec`, `NodeSpec`, `NodeId`, `NodeType`, `NodeValueType`, `AmountOrScalar`, `ForecastSpec`, `ForecastMethod`, `CapitalStructureSpec` |
| `evaluator` | `Evaluator`, `StatementResult`, `PreparedEvaluation`, `EvaluationContext`, `DependencyGraph`, `MonteCarloConfig`/`MonteCarloResults` |
| `dsl` | `parse_formula`, `compile`, `parse_and_compile`, `extract_all_identifiers`, `StmtExpr` |
| `registry` | `Registry`, `MetricRegistry`, `MetricDefinition`, `UnitType` — the `fin.*` built-in catalog and user namespaces |
| `capital_structure` | `WaterfallSpec`, `EcfSweepSpec`, `PikToggleSpec`, `CapitalStructureCashflows`, `CashflowBreakdown`, `calculate_period_flows` |
| `checks` | `CheckSuite`, `CheckSuiteSpec`, `Check`, `CheckReport`, `FormulaCheckSpec`, and the `builtins` implementations |
| `adjustments` | `normalize`, `merge_into_results`, `NormalizationConfig`, `Adjustment`, `AdjustmentValue`, `AdjustmentCap` |
| `schema` | `ARTIFACTS` schema registry |
| Crate root | `Error`, `Result` |
| `prelude` | The `builder`, `checks`, `error`, and `types` surfaces, the headline `evaluator` items (`Evaluator`, `PreparedEvaluation`, `StatementResult`), `registry::Registry`, and core `Money`, `Currency`, `Date`, `PeriodId`, `Tenor` |

The prelude deliberately stops short of `dsl`, `capital_structure`, `adjustments`,
`formula`, and `schema`; import those from their own modules.

Item-level detail is in the rustdoc: `cargo doc -p finstack-quant-statements --open`.

## Quick start

```rust
use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::Result;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::{Evaluator, StatementResult};
use finstack_quant_statements::types::{AmountOrScalar, ForecastSpec};

fn build_and_evaluate() -> Result<StatementResult> {
    let mut builder = ModelBuilder::new("acme");
    builder.periods("2025Q1..Q4", Some("2025Q2"))?;
    builder.value("revenue", &[
        (PeriodId::quarter(2025, 1)?, AmountOrScalar::scalar(10_000_000.0)),
        (PeriodId::quarter(2025, 2)?, AmountOrScalar::scalar(11_000_000.0)),
    ]);
    builder.forecast("revenue", ForecastSpec::growth(0.05));
    builder.compute("cogs", "revenue * 0.6")?;
    builder.compute("gross_profit", "revenue - cogs")?;
    let model = builder.build()?;

    // Q1/Q2 come from explicit values; Q3/Q4 grow 5% off the last actual
    // (Q3 = 11_550_000.0).
    let mut evaluator = Evaluator::new();
    evaluator.evaluate(&model)
}
```

`2025Q1..Q4` is the period range; `Some("2025Q2")` marks periods through Q2 as
actuals, so the forecast applies from Q3 onward. Without the forecast, `revenue`
would be a `Value` node with no value for Q3/Q4 and evaluation would error.

## The formula DSL

Formulas are parsed by `nom` into a `StmtExpr` AST and compiled to
`finstack_quant_core::expr::Expr`. Beyond arithmetic, comparison, and
`and`/`or`/`not`, the DSL provides:

- Conditionals and math: `if`, `abs`, `sign`, `pow`, `round`, `floor`, `ceil`,
  `ln`, `exp`, `log10`, `sqrt`, `clamp`, `is_missing`, `coalesce`.
- N-ary reducers over their arguments (not over history): `sum`, `mean`, `min`,
  `max`.
- Temporal lookups: `lag`, `shift`, `diff`, `pct_change`, `growth_rate`.
- Cumulative and rolling: `cumsum`/`cumprod`/`cummin`/`cummax`, and the
  `rolling_*` family (`mean`, `sum`, `std`, `var`, `median`, `min`, `max`,
  `count`) with pandas-parity `min_periods` semantics.
- Historical statistics over a node's own series: `std`, `var`, `median`,
  `rank`, `quantile`, `ewm_mean`, `ewm_std`, `ewm_var`.
- Calendar aggregates: `ttm`, `ytd`, `qtd`, `fiscal_ytd`, `annualize`,
  `annualize_rate`.

There is no `lead()`: forward-looking references would leak future values into
historical periods.

The full per-function table, including NaN and `min_periods` behavior, is in the
`dsl` module rustdoc.

### Corkscrews and temporal self-reference

`lag()` and `shift()` references are deliberately excluded from the dependency
graph's direct edges, so a node may refer to its own prior period without
creating a same-period cycle. That is what makes roll-forward ("corkscrew")
schedules expressible:

```text
closing_debt = lag(closing_debt, 1) + drawdowns - repayments
```

Build-time helpers for generating these node sets (`add_roll_forward`) and
runtime articulation validation (`CorkscrewExtension`) live in the analytics
crate.

## Metric registry (`fin.*`)

`Registry::with_builtins()` loads the bundled `fin.*` catalog, embedded at
compile time from [`data/metrics`](data/metrics/README.md) — no runtime data
directory is required, including in WASM builds.
`ModelBuilder::add_available_metrics(&registry)` offers them all, and `build()`
adds the ones whose inputs the finished model has;
`ModelBuilder::add_metric_from_registry(id, &registry)` adds one plus its
in-registry dependencies and makes its inputs mandatory, so `build()` fails
naming every missing one. Additional namespaces load via
`Registry::load_from_json`, `load_from_json_str`, or `load_registry`; a registry
whose definitions fail validation is rejected whole, leaving the prior catalog
untouched.

Metrics are stored under fully qualified ids (`fin.debt_to_ebitda`) and referenced that
way in formulas. Intra-namespace references inside a metric's own formula are
qualified automatically when the metric is inserted. A model node whose id
matches a qualified metric id shadows that metric — prefer a distinct namespace
(`custom.*`) for your own definitions.

## Standard taxonomy

The catalog holds ratios and multiples. The line items they read are the
items of a standard taxonomy: `Taxonomy::load("corporate")` lists each item
with its statement, whether it is a flow or a balance, the labels borrowers
report it under, and, where it is an accounting identity, its derivation.
The earnings subtotals (`gross_profit`, `operating_income`, `ebit`, `ebitda`,
`ebt`, `net_income`) are items, not metrics.

```rust
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::registry::Registry;
use finstack_quant_statements::taxonomy::Taxonomy;
use finstack_quant_statements::types::FinancialModelSpec;

fn standard_model() -> finstack_quant_statements::Result<FinancialModelSpec> {
    let mut builder = ModelBuilder::new("borrower");
    builder.periods("2025Q1..Q4", None)?;
    builder.taxonomy(Taxonomy::load("corporate")?)?;
    builder.add_available_metrics(&Registry::with_builtins()?);
    for node in ["revenue", "cogs", "opex", "depreciation", "amortization"] {
        builder.value_scalar(node, &[]);
    }
    // `build` derives `ebitda` from the taxonomy and adds `fin.ebitda_margin`
    // over it; leverage is left out because nothing defines `total_debt`.
    builder.build()
}
```

With a taxonomy set, `build()` adds every item the model does not define
whose derivation inputs exist, gives an item's node its rollup method (sum for
a flow, period end for a balance), and never replaces a node the model
defined. See [`data/taxonomy`](data/taxonomy/README.md).

### Importing a borrower's statements

A borrower reports under its own labels, in its own units and signs.
`source::SourceTable` holds the document as reported, one section per table;
`source::SourceMapping` is the saved record of how that layout maps onto the
taxonomy; `ModelBuilder::import_mapped` applies one to the other.

A table comes from one of two readers. Neither reads a number's meaning.

| Input | Reader | Cells |
| --- | --- | --- |
| The markdown a document parser emits | `SourceTable::from_markdown(text)` | Text, read strictly when the mapping is applied |
| A numeric table (a CSV read by the host) | `SourceTable::from_rows`; Python `SourceTable.from_dataframe` | Numbers, taken as they are |

```rust
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::source::{SourceMapping, SourceTable};
use finstack_quant_statements::taxonomy::Taxonomy;
use finstack_quant_statements::types::FinancialModelSpec;

fn borrower_model() -> finstack_quant_statements::Result<FinancialModelSpec> {
    let source = SourceTable::from_markdown(
        "## Consolidated Statements of Operations\n\
         | $ in thousands | Q1 25 | Q1 24 | % change | LTM Mar-25 |\n\
         | --- | ---: | ---: | ---: | ---: |\n\
         | **Total net sales** | 1,200 | 1,100 | 9.1% | 4,650 |\n\
         | Product costs | (700) | - | n/m | (2,700) |\n",
    )?;
    let mapping = SourceMapping::from_json_str(
        r#"{ "taxonomy": "corporate", "scale": 1000, "currency": "USD", "dash": "missing",
             "sections": { "Consolidated Statements of Operations": "income" },
             "columns": [
               { "header": "Q1 25", "period": "2025Q1" },
               { "header": "Q1 24", "period": "2024Q1" },
               { "header": "% change", "ignore": "a comparison, not a period" },
               { "header": "LTM Mar-25", "period": "2025Q1", "basis": "ltm" } ],
             "rows": [
               { "source": "Total net sales", "section": "income", "to": "revenue" },
               { "source": "Product costs", "section": "income", "to": "cogs", "sign": -1 } ] }"#,
    )?;
    let mut builder = ModelBuilder::new("borrower");
    builder.periods("2024Q1..2025Q4", Some("2025Q1"))?;
    builder.taxonomy(Taxonomy::load("corporate")?)?;
    builder.import_mapped(&source, &mapping)?;
    builder.build()
}
```

The mapping also carries two facts of the document that the model needs:

- `currency` makes every figure money and sets the model's currency. A model
  already in another currency rejects the import.
- `available_on` is the date the document was published. Every imported
  figure takes it as its availability date, a prior-period comparative
  included; a column's own `available_on` replaces it, for a table assembled
  from several reports. An evaluation with an observation cutoff, which the
  dated valuations use, needs a date on every actual figure and also a named
  `source_snapshot`, which the caller sets with
  `ModelBuilder::source_snapshot`.

With a mapped model, the consumers in `finstack-quant-statements-analytics`
(the pre-built check suites, `credit_assessment`, `score_statement` and the
LBO exit bridge) read the standard items by id and take no node map. The
notebook `04_statement_modeling/source_to_standard.ipynb` walks one report
from parsed text to that analysis, and prices a buyout that closes after the
accounts were published.

How the import reads a document:

- Each imported row is a value node `src.<section>.<label>` (`src.income.total_net_sales`)
  holding the reported figure times the scale, with the borrower's label as
  its name and its position in `meta["source"]`. The reported sign stays on
  the row. A repeated label takes its occurrence (`src.income.other_2`), and
  a segment that does not start with a letter a leading underscore.
- Each mapped item is a formula over its rows: `revenue = src.income.total_net_sales`,
  `cogs = -src.income.product_costs`. Several rows with one target sum into it; a
  period in which one of them is blank has no sum, never a partial one.
  Remapping is a formula change and never touches the data.
- An item that is both reported and derivable is
  `coalesce(<its rows>, <derivation>)`: the reported figure in every period
  that has one, the derivation in the rest, such as forecast periods. The
  derivation is attached only when the finished model has all its inputs.
- Every column and every row that holds a cell must be covered. A column is
  a `period` or ignored with a reason; a row is mapped (`to`), kept as an
  unmapped line with a stated `kind`, or ignored with a reason. A heading row
  with no figures needs no entry. Scale, sign, periods, number format and the
  meaning of a dash are stated in the mapping and never inferred. The import
  is atomic and reports every problem in one error.
- A markdown section takes the heading above its table as its id, or
  `table_<n>` without one; `sections` in the mapping gives it a short name,
  which the rows, the columns and the node ids use.
- A column is named by its header (compared ignoring case, with punctuation
  read as a space: `"Dec-24"` is `"dec 24"`, and `"FY2024"` is not
  `"FY 2024"`; for every section unless the entry gives one) or, for a
  header that is blank or repeats, by `section` and `column` position. A
  position entry should also state the `header` it expects: it then matches
  only a column with that header, so next year's document, with another
  column at that position, is refused and listed by `diff`. A bare position
  reads whatever column is there. One header entry dates one column of a
  section; an `ignore` entry covers every column with its header.
- A row is found by its label ignoring case and footnote marks
  (`"Revenue (1)"`, `"Revenue¹"`), with punctuation read as a space, and by
  `occurrence` for a label the section repeats.
- A total row and a row it lists in `total_of` cannot map to the same item:
  the item would count the child twice, and the import refuses. The same
  holds for a row beneath a child that is itself a total. A total mapped
  beside its lines with no `total_of` imports, and coverage reports it as
  `double_counted`.
- A text cell is read strictly, in the mapping's `number_format`
  (`comma_dot` for `1,234.56`, the default; `dot_comma` for `1.234,56`;
  `space_comma` for `1 234,56`): a number with an optional
  currency mark and a sign written as a leading or trailing minus or as
  parentheses; an empty cell or `n/a`, `na`, `n.a.`, `nm`, `n/m`, `n.m.` is
  missing; a lone dash is `zero` or `missing` as the
  mapping's `dash` states, with no default. `12.3%` is the fraction `0.123`,
  is never scaled, and is accepted only on a `"unit": "scalar"` row. Any
  other text rejects the import and names the cell. The cells of an ignored
  row or column are not read.
- A column with the basis `ytd` or `ltm` is kept beside the discrete series,
  on the sibling node `src.<section>.<label>.ytd` or `.ltm` at the period the
  column ends on. A row reported only that way has no discrete figure; the
  item it maps to is unavailable until a discrete series is supplied.
- With a `currency`, every row is money in it; a row that is not money
  (headcount, a share count) states `"unit": "scalar"`. A scalar row is
  still multiplied by the mapping's `scale` unless it states its own, so a
  headcount in a document in thousands also states `"scale": 1`.

`ModelBuilder::coverage(&registry)` then says what the model supports, as it
stands and without changing it. It resolves a copy exactly as `build` does
and returns a `MappingReport`:

```rust,no_run
# use finstack_quant_statements::builder::ModelBuilder;
# use finstack_quant_statements::coverage::MetricStatus;
# use finstack_quant_statements::registry::Registry;
# fn example(builder: &ModelBuilder) -> finstack_quant_statements::Result<()> {
let report = builder.coverage(&Registry::with_builtins()?)?;
for metric in report.blocked() {
    // Every undefined input, and what each would resolve from.
    println!("{}: {:?}", metric.id, metric.missing);
}
let no_data = report.metrics.iter().filter(|m| m.status == MetricStatus::NoData);
# let _ = no_data;
# Ok(())
# }
```

- `items`: every taxonomy item as `reported`, `derived`, `defined` (the
  model's own node), `no_data` or `missing`, with its source rows, the
  periods reported, the periods its derivation fills, the `.ytd` / `.ltm`
  nodes beside its rows, and for a missing item what it needs and the
  metrics it blocks.
- `metrics`: every registry metric as `available`, `blocked` with every
  undefined input, or `no_data` when it resolves but an input holds no
  figure in any period (a row reported only year to date). `available` is
  about references: a period with a missing input still has no value.
  `no_data` is decided from definitions alone and errs towards `available`.
- `unmapped`: source rows kept with no standard item.
- `findings`: `negative_item` (an item with a positive normal sign is
  negative in every reported period), `repeated_row` (two rows of one section with one
  label and the same figures) and `double_counted` (two rows mapped to one
  item with the same figures, such as net income mapped from the income
  statement and again from the cash flow statement; or one of three or more
  rows of an item that equals the sum of the others in every period, a
  total mapped beside its lines). None changes a number.
- `to_items_table`, `to_metrics_table`, `to_unmapped_table` and
  `to_findings_table` give one table each.
- The report works where `build` would fail on a metric added by name, and
  on a builder rebuilt with `from_spec` once the taxonomy is set again: a
  built item node records its rows and derivation in `meta["taxonomy"]`.

A mapping can be wrong in ways no single cell shows: a missed sign flip, a
wrong scale, a misread digit. `checks::taxonomy_checks(&model)` returns the
tie-outs of a built model as a `CheckSuiteSpec` of residual formula checks,
run like any other suite:

```rust,no_run
# use finstack_quant_statements::checks::taxonomy_checks;
# use finstack_quant_statements::evaluator::ObservationCutoff;
# use finstack_quant_statements::types::FinancialModelSpec;
# fn example(model: &FinancialModelSpec) -> finstack_quant_statements::Result<()> {
let suite = taxonomy_checks(model)?.resolve()?;
let report = suite.run_model(model, &ObservationCutoff::FullSnapshot, None)?;
for finding in report.findings() {
    println!("{}: {}", finding.check_id, finding.message);
}
# Ok(())
# }
```

- `tie_out.derived.<item>`: an item that is both reported and derivable,
  against its derivation (reported gross profit against `revenue - cogs`).
  A difference is a warning, listed with the period and the amount, and
  does not fail the suite: a derivation is the standard definition, not an
  identity every filer's subtotal meets (other income, FX on cash). Every
  other tie-out is an error.
  A row the mapping gives `"no_tie_out": "<reason>"`, such as an adjusted
  EBITDA, exempts its item; the suite's description lists each exemption.
- `tie_out.total.<row node>`: a row the mapping gives
  `"total_of": ["Cash", "Receivables", { "source": "Other", "occurrence": 2, "sign": -1 }]`,
  against the signed sum of those rows of its section; in a cumulative
  column every child has, the check is `tie_out.total.<row node>.ytd` or
  `.ltm`. The finding names the row, its section and
  position, and the period.
- `tie_out.ytd.<row node>` and `tie_out.ltm.<row node>`: a cumulative column
  against `ytd` or `ttm` of the discrete row for a flow, and against the
  period-end figure for a balance. A row stated `"unit": "scalar"` is not
  compared.
- `tie_out.balance_sheet` and `tie_out.cash_roll_forward`, when the model
  has their items, on actual periods only.
- The tolerance is `tie_out_tolerance` in units of the document as reported,
  one unit when absent (one thousand in a document in thousands). It is
  multiplied by the row's scale, so a row of percentages, which are never
  scaled, should state `"scale": 1`.
- A check runs in the periods that hold its reported figure. Where the other
  side has no value, such as a year with a quarter that is not reported, the
  period is incomplete: not checkable, and never a pass.
- Python `statements.taxonomy_checks(model)` with
  `statements_analytics.run_checks`; WASM `statements.taxonomyChecks(model)`
  with `statements_analytics.runChecks`.

### Drafting a mapping and applying it again

`Taxonomy::suggest` proposes a standard item for each row of a table, and
`SourceMapping::diff` compares a saved mapping with the next period's
document. Neither changes a model.

```rust
# use finstack_quant_statements::source::{SourceMapping, SourceTable};
# use finstack_quant_statements::taxonomy::Taxonomy;
# fn example(source: &SourceTable, saved: &SourceMapping) -> finstack_quant_statements::Result<()> {
let taxonomy = Taxonomy::load("corporate")?;
for row in taxonomy.suggest(source) {
    println!("{} -> {:?} ({:?})", row.source, row.to, row.status);
}
let diff = saved.diff(source)?;
assert!(diff.is_empty(), "the layout changed: {diff:?}");
# Ok(())
# }
```

- A label is compared with every item's aliases, name and id as sets of
  words, after folding, writing out common abbreviations (`D&A`, `SG&A`,
  `PP&E`), dropping connecting words (`to` and `from` are kept: they tell
  "due to" from "due from") and making plurals singular. The score
  is the share of the distinct words of the label and of the closest alias
  that both have.
- A row gets `to` only when its label names exactly one item (`exact`). A
  label that names an item an earlier row already names is `repeated` and
  gets no `to`, because mapping both rows would add them together. A label
  that only shares words is `ranked`: up to three candidates of score `0.5`
  or more, never applied. Anything else is `none`.
- Nothing is applied, and no sign, scale, period or total is proposed. The
  analyst or agent who writes the mapping states those; the tie-outs judge
  the result.
- `Taxonomy::with_aliases` adds a firm's own labels (`{"revenue": ["Fee
  income"]}`) so one borrower's confirmed mapping informs the next
  suggestion. The taxonomy id and its items do not change. Storing the
  aliases is the host's job.
- `diff` lists `new_rows`, `gone_rows`, `new_columns`, `gone_columns` and
  `gone_sections`, matching rows and columns exactly as the import does. An
  empty diff means the import raises no coverage problem. A renamed row is
  one gone row and one new row; they are not paired.
- Python `Taxonomy.suggest`, `Taxonomy.with_aliases` and
  `SourceMapping.diff`; WASM `statements.taxonomySuggest`,
  `taxonomyWithAliases` and `sourceMappingDiff`. Schemas
  `statements/1/row_suggestion.schema.json` and `mapping_diff.schema.json`.

## Capital structure (`cs.*`)

A model may carry typed debt instruments, built through their canonical
Valuations APIs and attached with `add_debt`, plus a reporting currency,
FX policy, and an optional `WaterfallSpec`. Formulas then reference aggregated
instrument flows through the `cs.*` namespace.

A capital reference names a component and one of three scopes:

```text
cs.<component>.<instrument_id>   one instrument, in its native currency
cs.<component>.total.<CCY>       every instrument of one native currency
cs.<component>.total             the whole structure, in the reporting currency
```

Each evaluates to exact money in the scope's currency. An unknown component or
malformed scope fails when the formula is parsed; an unknown instrument, a
native currency no instrument uses, or a consolidated total that cannot be
formed fails when the model is built. `total` cannot be an instrument id.

Instruments in more than one currency consolidate only into an explicit
`reporting_currency` with `fx_policy` set to `period_end`, the only policy:
each period's native totals convert at the rate of the inclusive period-close
date, and `CapitalStructureCashflows.fx_conversions` keeps the pair, rate, date
and source. There is no default policy. When a quote is missing the period's
consolidated total is unavailable (`consolidation_unavailable` gives the
reason, and a formula reading it gets an unavailable cell); the per-instrument
and native-currency values are unaffected.

Components: `interest_expense` (cash + PIK), `interest_expense_cash`,
`interest_expense_pik`, `interest_income`, `net_interest_expense_cash`,
`principal_payment` and its parts `scheduled_principal`, `mandatory_prepayment`,
`voluntary_prepayment` and `sweep_prepayment`, `scheduled_cash_interest_due`
and `scheduled_principal_due` (scheduled service recognized once on its
contractual due date, paid or not), `fees`, `opening_balance`,
`debt_balance`, `accrued_interest`, `interest_arrears`, `principal_pending`,
`principal_arrears` and `principal_advance_reserve`. An amount a period does
not record is an error, never zero.

Cash interest follows the declared instrument kind: positive bond and loan
coupons are issuer expenses, while negative debt coupons are income. Swaps use
the holder's signed cashflows, with receipts reported as `interest_income` and
payments as `interest_expense_cash`; both pay-fixed and receive-fixed positions
are supported, including negative rates and zero fixed coupons. Hedge trade
notionals size cashflows and do not count as borrowing principal. `accrued_interest`
is contractual cash interest earned through the period close and due after it,
calculated on the instrument's own terms. Term loans and scheduled revolvers
use the principal and rate observations that applied through that date. Bonds
and convertibles use their contractual cash coupon and day count. A period-level
overnight bound requires a contractual allocation rule before the period ends.
Interest already due and unpaid is recorded as `interest_arrears`. Derivative
accrual valuation is outside this contract. The debt ledger must open each
period on the principal its dated schedule carries in: a disagreement is an
error naming the instrument, period, currency and both amounts, and no amount
is rescaled.

`debt_balance` is outstanding economic principal: a scheduled reduction takes
effect on its contractual date whether or not its cash was paid. The cash is a
separate dated claim. `principal_pending` is cash owed for a reduction already
effective and not yet due, `principal_arrears` is cash due and unpaid (paid
oldest due first, and settling it never reduces the balance again), and
`principal_advance_reserve` is face already paid for whose reduction is still
to come, which cannot be prepaid a second time. A waterfall needs dated claims
for every instrument; none is synthesized from an aggregate.
Placeholder option schedules are rejected because their contingent payouts are
not modeled.

Plain `Evaluator::evaluate` evaluates the capital structure from an empty
market as of the first period's start, which serves fixed-rate debt: contractual
coupons, amortization and balances need no curves. Instruments whose cashflows
need market data (floating coupons, swaps, caps, swaptions) fail there with a
missing-data error naming the instrument and must be evaluated with
`Evaluator::evaluate_with_market(&model, &market_ctx, as_of, cutoff)`; `as_of`
dates pricing and `cutoff` selects the visible observations.

The evaluator owns dated principal claims and waterfall state. It retains each
claim's cash payment date, economic principal-reduction date, and native-currency
amount so unpaid claims and paid advances affect outstanding balances exactly
once. Market-aware evaluation derives those inputs from canonical instrument
schedules and the actual model periods, including fiscal dates. Runtime state
and allocation machinery are private; Rust, Python, and WASM callers use the
canonical evaluator.

The default waterfall pays fees, interest, scheduled principal, and equity in
that order. Each prepayment requires an explicit payment priority and its
matching sizing rule. Only term loans and revolvers can be prepaid.

Each prepayment elects its facilities: `mandatory_prepayment` and
`voluntary_prepayment` are `{amount, facilities, price}`, and `facilities` is
`"all_eligible"` or `{"named": [...]}`. A named facility must exist.

`price` is what a repaid loan costs, and is required when an elected term loan
has a call schedule. `"at_par"` repays principal at 100. `"call_schedule"` pays
the loan's own call price or make-whole on the last day of the period, skips a
loan that cannot be called yet and lists it as `not_callable`; an ordinary
prepayment under a soft call is at par. Requested amounts are principal. The
premium is paid on top, limits the principal when cash is short, and is reported
as `cs.prepayment_premium` and on each prepayment's outcome, outside principal
and interest expense. The ECF and proceeds sweeps take `price` too, and the
sweeps of trapped cash take `trap_sweep_price` and `sweep_trapped_price`.

The ECF sweep is authored term by term: `ECF = cash_measure - deductions +
credits`, where each term is a formula in the waterfall currency or the cash
interest, fees or scheduled principal that earlier priorities actually paid.
Nothing is deducted unless it is listed. `sweep_fraction` applies to positive
ECF. A rung pays the least of its request, the remaining cash and the elected
facilities' principal, and `CapitalStructureCashflows.prepayments` records the
requested, paid and unpaid amounts. A negative request is an error. Sizing,
payment and the principal reduction all fall in the period being evaluated.

Waterfall allocation is exact. Senior payment classes are paid first (empty
`payment_classes` is one implicit class). Within a class, claims are paid in
full when the cash covers them; otherwise each pro-rata quota is floored to the
currency's minor unit and the cents left over go to the largest fractional
remainders, ties by instrument id. Every unpaid amount is carried, however
small, a negative fee or interest claim is rejected, and the period reconciles
exactly: fees, cash interest, principal, prepayment premium, reserve funding,
the equity distribution and retained cash sum to the available cash plus
revolver draws and reserve releases. The residual is an equity distribution when
`Equity` is the terminal priority and `retained_cash` when it is absent. A
negative pool is a funding shortfall and allocates nothing, and the waterfall
runs in a debt-free period too.

`available_cash_node` is the cash pool before debt service. It may not depend
on any same-period `cs` component, directly or through the formulas and masks
of the nodes it names: every such component is an output of the waterfall the
pool funds. Read a prior period with `lag(...)`.

After a prepayment, the term loan or revolver recompiles its schedule from its
own terms and the dated principal changes: coupons, the contractual cash/PIK
split, balance-based fees and later principal follow the new balance from the
day after the period close, and interest already earned is preserved. The
ledger and the rebuilt schedules commit together.

A PIK toggle is the modeled exercise of a borrower's election. `pik_toggle` is
`{liquidity_metric, threshold, elections}` and each election authorizes one
term loan: `{instrument_id, pik_fraction, min_coupon_periods}`. In a forecast
period a metric below the threshold requests PIK. The election starts with the
loan's next coupon period, never on a coupon already running, lasts at least
its minimum number of coupon periods, and is applied by the loan's own coupon
terms: the elected share is zero cash and capitalizes once on the coupon date.
Overdue cash interest and fees stay cash claims and are never capitalized.
Actual periods are not exercised.

Original issue discount and upfront fees on term loans and revolvers are
amortized outside interest and principal. `cs.oid_amortization` is the period's
charge, `cs.oid_write_off` what a prepayment or early end writes off, and
`cs.unamortized_oid` the balance left. All three are non-cash and are not in
`cs.interest_expense`. A term loan amortizes at its effective rate and a revolver
evenly to maturity. Other instruments do not record these components, and a
revolver's upfront fee is not in `cs.fees`.

`pricing_grids` moves a loan's margin, and a revolver's commitment fee, with a
metric such as leverage. The metric is read at each period close, and the tier
applies from the first interest period that starts after the compliance
certificate is due. `default_rate` adds a margin while a facility has unpaid
amounts due or, if elected, while a covenant default is uncured. Grids, default
interest and covenant rate increases add up, and `pricing_changes` lists each
change. Actual periods keep the loan's own terms.

`refinancings` retires one debt with the proceeds of another. The new debt is
added like any other; its issue date is the refinancing date and its principal
a maximum. The engine issues only what the old principal, a call premium, the
new debt's own fees and any new money need. An optional gate reads a metric at
the previous close; when it fails, the old debt falls due and shows as arrears.

## Checks

`CheckSuite` runs validation against a model plus its `StatementResult` and
attaches a `CheckReport` to the result. Attach one with
`Evaluator::new().with_checks(suite)`, or build a suite declaratively from a
serializable `CheckSuiteSpec` via `CheckSuiteSpec::resolve()`.

Built-ins: `BalanceSheetArticulation`, `RetainedEarningsReconciliation`,
`CashReconciliation`, `MissingValueCheck`, `NonFiniteCheck`,
`SignConventionCheck`. `FormulaCheckSpec` evaluates a DSL formula per period in
an explicit `mode`: a `predicate` is a Boolean formula that must be true, a
`residual` is an amount compared with zero under an optional absolute
`tolerance`. Truthiness is never inferred, so a numeric predicate, a Boolean
residual and a tolerance on a predicate are rejected. `scope` (`PeriodScope`)
selects all, actual or forecast periods, and the optional Boolean `eligibility`
formula selects periods within it. Evaluation is lazy over typed cells:
`coalesce(a, b)` uses `b` when `a` has no value and an untaken `if` branch does
not read its inputs. A period whose formula or eligibility condition needed an
observation without a value (a missing or unavailable cell, a `lag` before the
first period) carries a coverage finding and makes the check incomplete; a
division by zero or other invalid arithmetic is an execution error.

Identity checks treat a missing operand and a non-finite operand the same way —
both skip with a warning rather than passing, because `NaN > tolerance` is
`false` and would otherwise fail open.

Domain-level checks (three-statement reconciliation, credit underwriting, LBO)
are in the analytics crate.

## Adjustments

`adjustments::normalize(&result, &config)` builds the ordered bridge from a
reported node to a separately named adjusted metric (typically reported EBITDA
to adjusted EBITDA). A `NormalizationConfig` names the reported `target_node`,
the new `output_node` and the adjustments in order. Each `Adjustment` carries
an `AdjustmentValue` (signed fixed per-period amounts in the target's units, or
a signed decimal percentage of another node's reported value) and an optional
`AdjustmentCap`: `Absolute { amount }`, or `Reference { base_node, fraction,
base_mode }`, a fraction of the positive part of a base node. A cap limits its
own adjustment's magnitude and keeps its sign; a cap on the target uses the
reported value unless `base_mode` is `Progressive`, which adds the earlier
applied adjustments.

The whole configuration is validated before any period is calculated:
identifiers, references, units and currencies, the period keys of fixed
amounts and every number. Money is added and scaled exactly and scalars with a
compensated sum, and every row is checked, so an arithmetic failure returns an
error and no bridge. Each `NormalizationResult` holds the reported
`base_value`, the rows (`AppliedAdjustment`: raw amount, cap base and limit,
applied amount and `adjusted_value`, the target through that row) and the
`final_value`, all typed. A period whose target, percentage reference or cap
base has no value is `unavailable` with its reason.

`adjustments::merge_into_results(&mut result, &config)` calculates the bridge
and publishes `output_node` as a new node. It never overwrites a node, leaves
the reported target and the check report as they are, and records the
configuration in `StatementResult::normalizations` beside the result's source
run. A ratio or covenant on the adjusted basis references the output node
explicitly.

## Results and export

`StatementResult` holds `cells: node_id → period_id → ResultCell`, the typed
result: a cell has a `status` (`value`, `missing`, `masked`, `unavailable`), a
finite scalar or exact `Money` when it is a value, a `reason` when it is
unavailable, and the value `source` that was selected. It also holds `periods`
(the plan `cells` is keyed by), `node_value_types`, `provenance` (model id and
content hash, source snapshot, observation cutoff, valuation date, run id), optional
`cs_cashflows`, an optional `check_report`, and `meta: EvalStats` (timings,
graph size, numeric mode, parallel flag, warnings). Accessors: `get`,
`get_money`, `get_scalar`, `get_node`, `get_or`, `all_periods`.

`rollup(&model, &RollupSpec)` rolls results up to a coarser frequency
(monthly or quarterly into quarterly, semi-annual or annual, or semi-annual into
annual). Each line declares its method on the node (`NodeSpec::rollup`):
`sum` for flows (exact money, a compensated scalar sum; a source cell without
a value leaves the target unavailable), `period_end` for balances and trailing
metrics, which copies the final source cell with its status, and `formula` for
ratios, which re-evaluates the mask and formula on the rolled-up values at the
target cadence. A line resolves as its entry in `RollupSpec::methods`, then its
declaration; a line with neither fails the rollup, because nothing is summed
by default and tags never choose a method. The source result must be a
verified run of the model. Every target period must be complete, and the
result's `periods` are the targets, each actual only when every source is. Its
`rollup_provenance` records the source run, the method used for each node and
the source periods of each target period.
`RollupSpec::declared_methods(&model, frequency)` lists the declared methods so a
host can seed its method choices.

Tabular export returns `finstack_quant_core::table::TableEnvelope`:

| Method | Schema |
|--------|--------|
| `to_table_long()` | Exact: `(node_id, period_id, status, value, amount, currency, value_type, reason, source)`, one row per node and plan period |
| `to_table_long_filtered(&["a", "b"])` | Same, restricted to named nodes; unknown ids are ignored |
| `to_table_wide()` | Approximate numeric view: `(period_id, <node1>, <node2>, …)`, one row per plan period, null for a cell without a value, units in column metadata |

Wide export encodes missing node-period observations as `NaN`, not zero, so
absence stays distinguishable from an evaluated zero. Long export preserves
declaration order; wide export sorts periods ascending.

`StatementResult::to_dated_schedule` anchors every period of the selected node
at its first or last included date and preserves missing cell statuses.
`StatementResult::to_pricing_flows` exports exact monetary cash flows
for an explicit currency, sign convention, and set of periods.

## Repeated evaluation and Monte Carlo

`Evaluator::prepare(&model)` compiles formulas, builds the DAG, and caches the
evaluation order once; `evaluate_prepared(&model, &plan)` then re-evaluates with
changed input values only. Rebuild the plan after any structural or formula
change — it deliberately reuses the compiled expressions captured at prepare
time. This is what sensitivity sweeps and goal seek run on.

`Evaluator::evaluate_monte_carlo(&model, &MonteCarloConfig::new(n_paths, seed, metrics), context)`
replays the complete model on each path and returns R-7 quantiles of the
requested `metrics` per forecast period, with their units and sample count,
plus an optional long-format path table when `with_path_data(true)` is set.
`context` is the optional market, valuation date and observation cutoff of
`evaluate_with_market`; `None` evaluates as `evaluate` does. A capital
structure runs on every path. When a requested sample has no value on some
path the run is incomplete: no statistics are published and `incomplete` names
the first such sample. `breach_probability(metric, threshold)` takes a
threshold typed in the metric's units and counts paths with any forecast value
strictly above it.

## Conventions that bite

- **Numerics.** A scalar node's value cells are finite `f64`; a monetary
  node's are exact `Money`, as are capital-structure cashflows. A cell without
  a value is never a zero or a `NaN`. `NodeValueType` records whether a node is
  `Monetary { currency }` or `Scalar`. See [INVARIANTS.md](../../INVARIANTS.md) §1.
- **Rates and ratios.** Decimal form throughout: a `GrowthPct` `rate` of `0.05`
  is 5%; a leverage metric of `4.5` is 4.5x.
- **Determinism and seeding.** Statistical forecast methods require a `seed`.
  Both single-run and Monte Carlo evaluation mix a stable hash of the node id
  into that seed so independent stochastic nodes do not draw identical shocks;
  Monte Carlo layers a per-path offset on top.
- **Parallel equals serial.** Monte Carlo paths run on rayon natively and
  serially on `wasm32`. Everything that reaches the wire is canonically ordered
  before it is emitted — percentiles are computed from a sorted vector, warnings
  are sorted, and path-table rows are sorted by `(path_id, metric, period)` —
  so a parallel run and a serial run at the same seed agree.
- **Non-finite values.** Ordinary evaluation stores non-finite results (for
  example, division by zero) and surfaces them as `EvalWarning`s rather than
  aborting; `NonFiniteCheck` is how you make them fail. A Monte Carlo sample
  that is not finite is an error, and a sample without a value makes the run
  incomplete.
- **Serde strictness.** `FinancialModelSpec`, `StatementResult`,
  `NormalizationConfig`, `MetricRegistry`, and the check/waterfall specs all
  deny unknown fields. `StatementResult.schema_version` accepts only numeric `1`.
- **Formula size.** Formulas are capped at 256 terms. The budget exists because
  formulas are compiled on rayon workers with a 2 MiB default stack during Monte
  Carlo, and a stack overflow aborts the process rather than unwinding.

## Loading a model

`FinancialModelSpec::from_json(text)` is the one loading path, shared by Rust,
Python and WASM; `from_slice_strict(bytes, &limits)` is the same path with
explicit limits. The input may be at most 64 MiB and 96 levels deep, an object
may not repeat a key or carry an unknown field, and `schema_version` must be
the integer `1`. A decode failure is a `ContractError` whose diagnostic carries
a code and, where one exists, the JSON pointer; a model that decodes but is not
runnable fails with the typed error and its kind. Money is a decimal-string
amount with its currency, and seeds are canonical decimal strings.

`content_hash()` validates the model and returns the versioned SHA-256 of the
validated model's canonical JSON, so a model that is not runnable has no
identity. A run's provenance records that identity beside its own run
identity, source snapshot and observation cutoff.

## Schemas

Checked-in JSON Schema artifacts live under `schemas/statements/1/`:
`financial_model_spec.schema.json`, `statement_result.schema.json`,
`normalization_config.schema.json`. Access them from Rust via the `schema`
module. Regenerate and verify with `mise run gen-write` and
`mise run gen-check` (the `gen_statement_schemas` binary backs both).

See [docs/SERDE_STABILITY.md](../../docs/SERDE_STABILITY.md) for the wire-format
policy.

## Bindings

- **Python** — `finstack_quant.statements`: `FinancialModelSpec`, `ModelBuilder`,
  `MixedNodeBuilder`, `Evaluator`, `StatementResult`, `MetricRegistry`,
  `MonteCarloConfig`/`MonteCarloResults`/`run_monte_carlo`, `NodeType`,
  `NodeId`, `ForecastSpec`/`ForecastMethod`, `WaterfallSpec`/
  `EcfSweepSpec`/`PikToggleSpec`, `parse_formula`, `validate_formula`,
  `NormalizationConfig`/`normalize`, `CheckSuiteSpec`/`CheckReport`, `schema`.
- **WASM** — `statements` namespace in `finstack-quant-wasm/exports/statements.js`:
  the `Evaluator`, `ModelBuilder`, `MixedNodeBuilder` and `Registry` classes,
  `parseFormula`, `parseAndCompile`, `normalize`, `modelNodeIds`, the
  `validate*Json` validators, and free-function twins of the Python result and
  spec methods (`statementResult*`, `capitalStructureCashflows*`,
  `forecastSpec*`, `adjustment*`). Data types are plain objects typed from the
  JSON Schemas.

## Verification

```bash
mise run rust-test-crate -- finstack-quant-statements
DOCTEST_PACKAGES=finstack-quant-statements mise run rust-test --doctest
mise run rust-lint-crate -- finstack-quant-statements
RUSTDOCFLAGS='-D warnings' cargo doc -p finstack-quant-statements --no-deps
```

Do not run bare `cargo test -p …` for this crate; the project convention is
nextest for unit/integration tests and an explicit `--doc` pass for doctests.

Fuzzing (`cargo-fuzz`, nightly) targets the formula parser. `fuzz/` is a
separate, unpublished workspace with a seeded corpus under
`fuzz/corpus/parse_formula`:

```bash
cd finstack-quant/statements && cargo +nightly fuzz run parse_formula
```

Benchmarks: see [`benches/README.md`](benches/README.md).
