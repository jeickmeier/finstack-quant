# Statements line-item mapping plan

**2026-12-11 · Proposed work · Review of `finstack-quant-statements` and
`finstack-quant-statements-analytics`**

An analyst receives a borrower's financials with the borrower's own labels and
layout ("Rev.", "Total net sales", "Cost of goods sold (excl. D&A)") and must
turn them into a model whose node ids are the ones the `fin.*` metric catalog
and the check suites read. Today the library helps with none of that step. This
plan adds it: a declared standard taxonomy, a per-company mapping that is saved and
reused, a coverage report that says which metrics work and what is missing, and
tie-outs that prove the mapping is right.

**Slice 1 is cleared to start.** D1 to D6 and D8 to D12 were decided on
2026-12-11; D7 is a standing boundary. The reviewed taxonomy and the rename
inventory are in [the slice 1 draft](STATEMENTS-LINE-ITEM-MAPPING-SLICE1-DRAFT.md).
A final review on 2026-12-11 changed four points; they are listed under
"Final review" at the end.

The word "normalize" is taken: `adjustments::normalize` is the EBITDA add-back
bridge. This plan says **mapping** throughout.

## Review findings

| # | Finding | Where |
| --- | --- | --- |
| F1 | The only import path takes rows already keyed by final node ids. There is no alias, rename, sign, scale or many-to-one step, in Rust or in Python `from_dataframe`. | `statements/src/builder/model_builder.rs:183`, `finstack-quant-py/finstack_quant/statements/_builder.pyi:765` |
| F2 | The standard line items are implicit. The 34 `fin.*` metrics read 24 input ids (`revenue`, `cogs`, `opex`, `total_debt`, ...) that exist only as bare identifiers inside formulas and `requires` lists. Nothing declares them, describes them, or says which statement, sign or rollup each carries. | `statements/data/metrics/*.json` |
| F3 | Loading the catalog is all or nothing. `with_builtin_metrics` stages all 34; `build()` then stops at the first unknown reference, so an analyst learns about missing inputs one build at a time. There is no "which metrics can I compute, and what blocks the rest" answer. | `statements/src/builder/nodes.rs:621`, `statements/src/evaluator/dag.rs:110` |
| F4 | A reported subtotal stands in for a derived one only by hand. `fin.ebitda` is `ebit + depreciation + amortization`, back to `revenue - cogs - opex`. A borrower that reports EBITDA and combined D&A but no COGS split must import the metric and `replace_node` it, or define a node with the metric's id to shadow it, per subtotal and per borrower. Six inputs the credit metrics read (`free_cash_flow`, `funds_from_operations`, `cash_interest`, `cash_taxes`, `operating_tax`, `operating_invested_capital`) are rarely reported lines and have no stated derivation at all. | `statements/data/metrics/README.md:105`, `statements/src/builder/nodes.rs:674` |
| F5 | Conventions are prose. "Expense charges are positive", "declare `period_end` on balances such as `total_debt`" are README sentences the analyst must apply by hand per node. | `statements/data/metrics/README.md:58`, `:105` |
| F6 | Every downstream consumer asks for its own hand-written node map: `ThreeStatementMapping` (about 25 fields), `CreditMapping`, `CreditAssessmentConfig`, `StatementScoringMapping`, the LBO exit nodes. They overlap and disagree: `CreditAssessmentConfig::standard()` names bare `ebitda`, while the catalog produces `fin.ebitda`. | `statements-analytics/src/analysis/checks/mappings.rs:20`, `:148`; `analysis/reports.rs:383`; `analysis/credit/scoring_bridge.rs:38`; `analysis/valuation/lbo.rs:451` |
| F7 | The source label is lost. `NodeSpec` has `name` and `meta`, but the import sets neither, so nothing ties `revenue` back to the borrower's "Total net sales" row. | `statements/src/types/node.rs:31` |

What already fits and is reused, not rebuilt: atomic import, `source_snapshot`
and availability dates, `NodeSpec.name`/`meta`/`tags`/`rollup`, the embedded
JSON registry pattern, `FormulaCheckSpec`/`CheckSuite`, `DependencyTracer` and
`explain_formula`, and `ModelEdit`/`apply_edits`.

## Target workflow

```python
source   = SourceTable.from_markdown(parsed_text)        # or .from_dataframe(df, section="income")
taxonomy = Taxonomy.load("corporate")                    # declared standard items
draft    = taxonomy.suggest(source)                      # ranked proposals, nothing applied
# analyst or agent completes the draft -> SourceMapping (JSON, saved per borrower)
b = ModelBuilder("acme").periods("2022..2024", "2024").taxonomy(taxonomy)
report = b.import_mapped(source, mapping)                # atomic
report.unmapped        # source rows with no standard home
report.missing         # standard items the borrower did not supply
report.metrics         # per fin.* metric: available | blocked by [inputs]
report.tie_outs        # reported total vs mapped children, per period
```

Next quarter the saved mapping is applied again; the report lists only what
changed (new, renamed or vanished rows).

## Design

### 1. Standard taxonomy (`statements::taxonomy`)

Embedded JSON beside the metric files, loaded the same way, with its own schema
artifact. One entry per standard line item:

```json
{ "id": "revenue", "name": "Revenue", "statement": "income",
  "kind": "flow", "normal_sign": "positive",
  "description": "Net revenue for the period.",
  "aliases": ["rev", "total revenue", "net sales", "turnover", "sales"] }
{ "id": "ebitda", "name": "EBITDA", "statement": "income",
  "kind": "flow", "normal_sign": "either",
  "aliases": ["ebitda", "reported ebitda"],
  "derivation": "ebit + depreciation_amortization" }
```

- `kind` (`flow` | `stock`) sets `rollup` on the node (sum or period end),
  which closes F5 for balances. There is no separate rollup field.
- `normal_sign` is `positive` or `either`. A `positive` item that is negative
  in every period draws a warning in the import report (a likely missed sign
  flip). It never changes a number; the mapping flips a row explicitly.
- `derivation` is the fallback formula for a period the borrower did not
  report (D3). A derivation is allowed only where the formula is an identity
  (`free_cash_flow = cfo - capex`); there are no proxies. An item with no
  honest identity has none, and a metric that needs it is reported as blocked.
- Contents: 47 items, reviewed in the slice 1 draft. They are the 24 catalog
  inputs, the six subtotals leaving `fin.*`, the combined
  `depreciation_amortization`, and the items the check, credit and scoring
  consumers read.
- A registry-load test asserts every unqualified input a `fin.*` metric reads
  is a taxonomy item, so the taxonomy and catalog cannot drift.
- The builder holds the taxonomy (`ModelBuilder::taxonomy`), set once like the
  currency. Metric import and `import_mapped` both read it, so a metric whose
  input is a derivable item stages that derivation without a new argument at
  each call.

### Variants

Each variant is one embedded JSON file with its own id (`corporate`,
`banking`, `real_estate`, `software`, ...), loaded by
`Taxonomy::load(id)`; a firm's own variant loads from JSON the same way. Rules
that keep variants consistent:

- An id means the same thing in every variant that has it (`revenue`,
  `total_assets`, `net_income`). A variant adds items (`net_interest_income`,
  `noi`, `arr`) and omits ones that do not apply (`cogs`, `inventory` for a
  bank); it never redefines one.
- A `SourceMapping` names its variant. A metric needs no variant tag: the
  coverage report already marks a metric blocked when the variant has none of
  its inputs, and sector metrics ship as their own registry namespace
  (`bank.*`, `re.*`, `saas.*`) beside their variant.
- The drift test runs per variant: every input a variant's metric namespace
  reads is an item of that variant.

Slice 1 ships `corporate` only, plus the loader and the shared-id rule with a
test. Each further variant is its own later slice: items, aliases, metric
namespace, fixture.

### 2. Source mapping (`SourceMapping`)

A serde type, `deny_unknown_fields`, with a schema artifact. It is the saved,
reviewable record of one borrower's layout:

```json
{ "taxonomy": "corporate", "scale": 1000, "currency": "USD",
  "periods": { "FY2024": "2024", "FY2023": "2023" },
  "rows": [
    { "source": "Total net sales", "section": "income", "to": "revenue" },
    { "source": "Product costs",   "section": "income", "to": "cogs", "sign": -1 },
    { "source": "Service costs",   "section": "income", "to": "cogs", "sign": -1 },
    { "source": "Other",           "section": "income", "occurrence": 2,
      "kind": "flow" },
    { "source": "Deferred comp",   "section": "income", "ignore": "below the line" } ] }
```

- Several rows to one item sum into it. `sign` and `scale` are explicit; the
  library never infers either.
- `periods` maps source headers to period ids explicitly. Header guessing stays
  in the host.
- A row is identified by label, section and, for a label repeated within a
  section ("Other"), its occurrence. Two rows that resolve to one identity, or
  to one `src.*` slug, reject the import.
- A row is mapped, kept unmapped, or ignored with a reason. A mapped row
  inherits `kind` from its taxonomy item; a kept unmapped row states its own
  `kind`, because a node with no rollup method fails a rollup. An ignored row
  is not imported. Nothing is dropped silently.
- Observations are `Money` in the mapping's `currency` when one is given and
  scalar otherwise.

### 3. Apply (`ModelBuilder::import_mapped`)

One rule for every row (D5): each source row becomes a value node
`src.<slug>` carrying the scaled observations, `name` = the borrower's label
and `meta.source` = `{label, row, sheet}`; each mapped standard item becomes a
formula over its `src.*` nodes (`revenue = src.total_net_sales`,
`cogs = -src.product_costs - src.service_costs`). An unmapped standard item
with a `derivation` gets that formula if its inputs resolve; otherwise it is
absent.

An item that is both reported and derivable is
`coalesce(<its src rows>, <derivation>)`: the borrower's figure wherever one
was reported, the derivation in any other period. This is per period on
purpose. With "reported for the whole model", a reported EBITDA would be
missing in every forecast period even when revenue and costs are forecast,
because the `src.*` row has no value there. `coalesce` takes the first
available argument and does not evaluate the rest
(`dsl/mod.rs:51`). The report lists, per item, the periods filled by the
derivation, so a gap in the actuals that the derivation covered is visible and
never silent.

`build()` checks every identifier in a formula, including an argument
`coalesce` would never evaluate (`evaluator/dag.rs:110`). So the derivation is
attached only when all of its inputs exist. A borrower that reports EBITDA and
D&A but no cost split has no `ebit`; its `ebitda` is the `src.*` row alone.

### Resolution happens at `build()`

Derivations and metric availability depend on the final set of nodes, so the
builder records requests and resolves them once, at `build()`, in any call
order:

1. Nodes the caller defined, and items mapped from source rows, are fixed. A
   caller's own node with a taxonomy id is never replaced.
2. Derivations are resolved to a fixpoint: an undefined item whose derivation
   inputs all exist is staged, which may make another item derivable.
3. A mapped item whose derivation resolved becomes
   `coalesce(<src rows>, <derivation>)`; otherwise it stays `<src rows>`.
4. `add_available_metrics` stages every metric whose references now resolve.
   The rest are left out and listed by `coverage`.
5. A metric requested by name (`add_metric_from_registry`) that cannot resolve
   fails the build with all of its missing inputs. An explicit request never
   disappears quietly.

A builder with no taxonomy set does none of steps 2 and 3 and behaves as
today.

Checked against the evaluator: a `src.*` node past the last actual resolves to
a missing cell, not an error (`evaluator/precedence.rs`), and a forecast
attached to a standard item takes its base from the evaluated prior period, so
a formula-derived actual seeds it (`evaluator/forecast_eval.rs:204`). Both are
read from the code, not yet run; slice 2 pins them with tests.

Consequences: `explain_formula` and `DependencyTracer` show the source rows
behind any standard number with no new code; remapping is a formula edit that
never touches data; unmapped rows stay in the model for the analyst to see.
The import is atomic like `import_observations`. Money rows negate and sum
exactly (`evaluator/value.rs:323`).

### 4. Coverage report (`MappingReport`)

Returned by `import_mapped`, also callable on any builder
(`ModelBuilder::coverage(&registry)`, using the builder's taxonomy):

- `unmapped`: source rows with neither a target nor an ignore reason.
- `missing`: taxonomy items neither mapped nor derivable, each with the metrics
  it blocks.
- `metrics`: every registry metric as `available` or `blocked` with the full
  list of missing inputs (all of them, not the first, closing F3). This is
  whether the references resolve, not whether every period has a value; a
  period with a missing input still evaluates to an unavailable cell.
- `derived`: items filled by `derivation` instead of a reported row.
- `to_table()` on each, per the result-return contract.

`ModelBuilder::add_available_metrics(&registry)` stages exactly the available
set, so `build()` succeeds on a partial borrower. It replaces
`with_builtin_metrics` and lands in slice 1 with the rename, so the metric
call sites are edited once. Slice 3 adds the report on top.

### 5. Tie-outs

`taxonomy_checks(&model, &mapping) -> CheckSuiteSpec`, built from existing
`FormulaCheckSpec`s, no new check machinery:

- a reported subtotal that is also derivable (reported gross profit vs
  `revenue - cogs`) is compared per period;
- mapped children vs a reported total row the analyst marks as `total_of`;
- the balance-sheet identity and cash roll-forward when their items exist.

A sign or scale error in the mapping shows up here as a failed tie-out rather
than as a wrong leverage number.

### 6. Suggestions and drift

- `Taxonomy::suggest(labels) -> Vec<Suggestion>`: labels are folded (case,
  punctuation, whitespace, a small abbreviation table), matched exactly against
  aliases, then ranked by shared words (no string-similarity dependency, D4). Output is a ranked list with scores. An
  ambiguous or low-score label is returned as unmapped; nothing auto-applies.
- `SourceMapping::diff(labels)`: rows the saved mapping expects that are gone,
  and new rows it does not cover.
- Alias packs: a firm-level JSON of extra aliases loads onto the taxonomy the way
  a custom metric namespace loads onto the registry, so each confirmed mapping
  can teach the next borrower. Storing them is the host's job.
- LLM-assisted mapping stays outside the library (D7): a host or agent proposes
  a `SourceMapping`; the library validates it against the taxonomy and the
  tie-outs decide whether it is right. The taxonomy and mapping schemas are
  published so the proposal is a typed target.

### 7. Downstream wiring

Decided (D6): the hand-written node maps are removed. The check suites, credit
assessment, scoring and LBO exit read taxonomy ids directly. A model reaches
them either through `import_mapped` or by using taxonomy ids itself; there is
no second route.

- `ThreeStatementMapping`, `CreditMapping`, `CreditAssessmentConfig` and
  `StatementScoringMapping` lose every node field. What remains is policy
  only: thresholds, dated openings, `CheckConfig`. A struct left empty is
  deleted.
- A check whose items the model lacks is reported as skipped with the missing
  ids, the same way the coverage report marks a blocked metric. It is never
  silently dropped.
- The one input that is not a standard line item is the per-instrument debt
  balance and rate pairs (`debt_balance_nodes`). The interest reconciliation
  reads them from the model's capital structure (`cs.*`) instead; a model
  with no capital structure skips that check. Slice 6 confirms this against
  the existing reconciliation tests before deleting the field.
- Any item these consumers need that the taxonomy lacks is added to the
  taxonomy in slice 1, not passed as a parameter.

## Raw parser output as the input (added and decided 2026-12-11)

The sections above assume a clean table of labels and numbers. The real input
is the text an LLM document parser emits, as markdown tables or CSV. That
text differs from a clean table in ways the import must handle explicitly:

| What the parser emits | Handling |
| --- | --- |
| Several tables per file (income, balance sheet, cash flow, notes) | Each table is a section; the section is part of a row's identity |
| Heading rows with no numbers ("Current assets") | Not imported; kept as the context of the rows under them, used by suggestions and to tell two "Other" rows apart |
| Subtotal and total rows | Mapped like any row and marked `total_of`; they become the tie-outs that catch a misread digit |
| Markdown cells as text: `1,234`, `(1,234)`, `$ 1,234`, `-`, `n/a`, `12.3%`, `1.234,56` | One strict cell grammar, markdown only (a CSV frame is already numeric). Number format and the meaning of a dash (zero or missing) are stated in the mapping. An unreadable cell rejects the import and names the cell; nothing is coerced |
| Column headers as text: "FY2024", "Dec-24", "Three months ended ...", "% change", "Budget", "LTM" | The mapping names each column a period or ignores it with a reason. Year-to-date and LTM columns carry a stated basis and are kept beside the discrete series |
| Unit captions ("$ in thousands") and per-share rows | Scale is stated once in the mapping with a per-row override |
| Label noise: footnote marks, trailing colons, wrapped lines, odd dashes and spaces | Rows are keyed on the folded label, not the raw text, so two parses of one document give the same keys. The raw label is kept for display |
| Parser mistakes: shifted columns, dropped parentheses, rows repeated across a page break, invented values | Not detectable from one cell. Tie-outs and the balance identity are the defence; repeated identical rows are reported |
| Comparative columns that overlap an earlier document, sometimes restated | A second import onto a period that already holds a different value is reported as a restatement and follows a stated policy; it never overwrites silently |

### `SourceTable`

One typed intermediate, in `statements::source`, sits between the parser and
the mapping. It is the document as text: sections, column headers, and rows of
`{label, depth, cells}` with every cell a string, plus where each came from
(table, row, column, and page when the parser gives one).

- `SourceTable::from_markdown(text)` reads pipe tables in Rust.
  `SourceTable::from_rows(section, headers, rows)` takes rows a host already
  split; Python `SourceTable.from_dataframe(df, section=...)` and the WASM
  twin are thin conversions onto it. All are structural only: they never read
  a number or guess a period.
- CSV is read by the host (D8) with its normal reader, and is assumed to be a
  clean numeric table: label column plus numeric period columns. A numeric
  cell is taken as the number, a null or NaN is a missing observation, and a
  zero is a known zero, exactly as `from_dataframe` behaves today. A
  non-numeric value in a period column rejects the import and names the cell;
  the text grammar is not applied to frames.
- The text grammar (parentheses, currency marks, dashes, words, percent
  signs, number format) applies to markdown only, which is where those forms
  occur. The dash rule (D10) is therefore a markdown-mapping field.
- One frame is one section. A CSV that stacks several tables is split by the
  host or the parser before it reaches the library.
- `import_mapped` takes a `SourceTable`. It is the only place cells become
  numbers, so there is one import path for every input shape and the Python
  frame import stops being a separate route.
- Each `src.*` node keeps its raw cell text and position in `meta`, so a
  failed tie-out points at the exact cells of the parsed file.

### Cumulative columns

A mapped column states its basis: `period`, `ytd` or `ltm`, and the period it
ends on. Cumulative values are kept, not converted and not discarded:

- A `ytd` or `ltm` cell for a row lands on a sibling value node,
  `src.<slug>.ytd` or `src.<slug>.ltm`, at the period the column ends on.
  These nodes declare the `period_end` rollup: a coarser period shows the
  last cumulative figure reported in it.
- For each flow row that has both, a tie-out compares the reported cumulative
  with the one computed from the discrete series, using the DSL's existing
  `fiscal_ytd` and `ttm`. For a stock row the cumulative column must equal the
  period-end value.
- The comparison runs only where the computed side has a complete window; an
  incomplete window is reported as not checkable, never as a pass.
- A row reported only as year-to-date has no discrete series. The report lists
  it as missing with the cumulative available. Deriving the discrete periods
  from it (`ytd - lag(ytd)` within a fiscal year) is a later slice, because it
  needs the fiscal-year start and a complete run of quarters.

### The loop with a parser or agent

1. Parser emits markdown or CSV. `SourceTable` reads it.
2. `Taxonomy::suggest(&source)` proposes rows, period columns, scale and
   total rows, using headings and captions as context. Nothing is applied.
3. An analyst or an agent completes the `SourceMapping` against its schema.
4. `import_mapped` returns the report. Every entry has a stable code and the
   source position, so an agent can read it, fix the mapping, and retry.
5. Passing tie-outs are the acceptance test for both the parse and the mapping.
   A mapping that fails them is not saved as the borrower's mapping.

This keeps D7: the library never calls a model. It gives the parser's output a
typed home and a deterministic judge.

### Decisions

| # | Decision | Recommendation |
| --- | --- | --- |
| D8 | Readers in the library or in the host | **Decided 2026-12-11:** split. Markdown pipe tables are read in the library, with the text-cell grammar. CSV is read by the host (pandas or Polars in Python, the host's own parser in JS) and is assumed to be a clean numeric table; the library takes the frame as numbers. |
| D9 | CSV dependency | **Decided 2026-12-11:** none. No `csv` crate is added. |
| D10 | Meaning of a dash cell | **Decided 2026-12-11:** required in the mapping when a dash occurs (`zero` or `missing`), no default. |
| D11 | Cumulative columns | **Decided 2026-12-11:** year-to-date and LTM columns are imported and carried beside the discrete series, and compared with the computed values. See "Cumulative columns" below. |
| D12 | Restated overlap | **Decided 2026-12-11:** report and reject by default; the mapping can state `latest`. |

## Slices

Each slice ends working end to end in Rust, Python and WASM, with stubs,
facade, `parity_contract.toml` and schemas updated in the same slice.

| # | Slice | Exit evidence |
| --- | --- | --- |
| 1 | Taxonomy data (47 items), loader, schema, drift test, `ModelBuilder::taxonomy`, resolution at `build()`. Move the six subtotals out of `fin.*` (D3): delete `fin_basic.json`, 151 references in 24 files. Replace `with_builtin_metrics` with `add_available_metrics`. Amend the earnings and returns decision records for owner approval. | `Taxonomy::load("corporate")` lists every catalog input; a model with revenue, costs and D&A gets `ebitda` and `fin.debt_to_ebitda` with no `fin.ebitda`, whatever the call order; a named metric with a missing input fails the build listing every input; `mise run slice-gate` passes |
| 2 | `SourceTable` with `from_rows` and the numeric frame conversions; `SourceMapping`; `import_mapped`; provenance on nodes. Decide the fate of `import_observations` and Python `from_dataframe` (one import path) | A numeric frame with foreign labels, negative costs and thousands scale builds and evaluates `fin.*` margins; a reported EBITDA is used in actuals and the derivation in forecast periods; a borrower with EBITDA and D&A but no cost split builds and gets leverage |
| 2a | Markdown reader with the cell grammar; section and header identity rules; cumulative columns imported as `.ytd` / `.ltm` nodes | A parsed three-statement markdown fixture with headings, totals, parentheses and footnote marks imports; the same figures from a numeric frame give the same model; cumulative figures land on their sibling nodes |
| 3 | `MappingReport` and `coverage` | A borrower with no COGS split builds; the report names every blocked metric and all its inputs, and the periods each derivation filled |
| 4 | `taxonomy_checks` tie-outs, including total rows and the cumulative comparisons | A deliberately wrong sign fails a named tie-out; a misread digit fails a total tie-out naming the cell; a wrong year-to-date figure fails its cumulative comparison |
| 5 | `suggest`, `diff`, alias packs | Golden test over a fixture of real-world label variants; second-period re-import reports only the changed rows |
| 6 | Remove the node maps (D6); consumers read taxonomy ids; skipped checks reported | `run_three_statement_checks`, `credit_assessment`, scoring and LBO exit run on a mapped model with no node argument; no `*_node` field remains in `statements-analytics` |
| 7 | Notebook `04_statement_modeling/source_to_standard.ipynb`; README sections | Notebook runs in `run_all_notebooks.py`; `mise run all` passes |

Slices 1 to 3 are the material improvement on their own. 4 to 6 each add to a
product that already works.

## Owner decisions

| # | Decision | Recommendation |
| --- | --- | --- |
| D1 | Where it lives and what it is called | **Decided 2026-12-11:** `statements`, module `taxonomy` (types `Taxonomy`, `TaxonomyItem`). "Chart" was dropped: it collides with the UI charting components and reads as a plot. Downstream constructors stay in `statements-analytics`. |
| D2 | One taxonomy or variants | **Decided 2026-12-11:** corporate first, built so that variants (other corporate layouts, banking, real estate, software, ...) are added as data. See "Variants" below. |
| D3 | Reported vs derived subtotals | **Decided 2026-12-11 (simplest, most consistent):** one concept, one unqualified id. `gross_profit`, `operating_income`, `ebit`, `ebitda`, `ebt`, `net_income` leave `fin.*` and become derivable taxonomy items; the reported figure wins in each period it exists, the derivation fills the rest, the tie-out compares both. `fin.*` keeps only ratios and multiples, which no borrower reports. No shadowing or `replace_node` path remains for subtotals. The rename touches Rust, Python and WASM tests, catalog data and docs (inventory in the slice 1 draft); no notebook or UI file references the old ids. |
| D4 | Similarity ranking dependency | **Decided 2026-12-11:** no `strsim` for now. Suggestions use exact alias match after folding, then word overlap. Character-similarity ranking can be added later without changing the mapping format. |
| D5 | Source rows kept as `src.*` nodes behind formulas | **Decided 2026-12-11:** yes. |
| D6 | Remove hand-written node fields from the F6 maps | **Decided 2026-12-11:** yes, removed in slice 6. Consumers read taxonomy ids; the structs keep policy only. |
| D7 | LLM mapping inside the library | No. The library publishes schemas, validates and ties out; proposing is a host concern. |

## Final review (2026-12-11)

Changes made by the pre-start review:

1. **Reported versus derived is per period, not per model** (section 3). The
   earlier wording would have left a reported subtotal missing in every
   forecast period. The derivation is attached only when its inputs exist,
   and everything resolves at `build()`.
2. **The metric-import change moved into slice 1.** Moving the subtotals
   breaks `add_metric_from_registry("fin.debt_to_ebitda")` unless the import
   can stage `ebitda`; doing the final API once avoids editing 96 call sites
   twice.
3. **Slices 2 and 2a were re-cut** so `SourceTable` arrives with the first
   import, not after it. The frame route ships first, markdown second.
4. **Stale text aligned with the decisions:** the workflow example, the
   taxonomy fields, the no-proxy rule and the 47-item count.

Still open, each settled in the brief of the slice named:

- Slice 1: wording of the amendments to the accepted earnings and returns
  decision records.
- Slice 2: whether `import_observations` and the mapping-free
  `from_dataframe` are deleted, leaving `import_mapped` as the only import.
  Tables that already use standard ids would then need an identity mapping.
- Slice 2a: how a markdown section gets a stable id (nearest heading, else
  table order) and whether a period header is named once or per section.
- Slice 6: the LBO exit nodes are deal terms, not taxonomy items; and the
  interest reconciliation's per-instrument pairs moving to `cs.*`. The node
  maps appear at least 317 times in 56 files by type name, 192 of them in
  Python tests and stubs. That is a lower bound: JSON and dict uses by field
  key (`"cash_node"`, `"assets_nodes"`) in fixtures, generators and the
  docs site are not counted. Slice 6 re-counts by field key and is the
  largest edit in the plan.

Checked and holding: the builder, registry, catalog data and check-mapping
files this plan cites are identical on `master`, though this branch is 15
commits behind it elsewhere in the statements crates.

## Out of scope

- PDF, Excel or filing extraction itself. The input is the parser's markdown or
  CSV output (see "Raw parser output as the input").
- Period-header inference and fiscal-calendar detection (the mapping states
  periods explicitly).
- A UI mapping-review component in `finstack-quant-ui`; it can follow slice 5
  using the published schemas.
- Open items in `STATEMENTS-ANALYTICS-REMAINDER.md`. Two touch this work:
  the typed-cell migration (item 2) changes how `MappingReport` should read
  availability, and the credit-context replacement (item 3) changes what
  slice 6 wires into.

## Baseline

- Start from a clean branch off `master`. This plan was written on
  `refactor/ui-contracts-only` with unrelated uncommitted work; re-read every
  cited path at the start of each slice.
- This file is untracked; committing it is the owner's call.
