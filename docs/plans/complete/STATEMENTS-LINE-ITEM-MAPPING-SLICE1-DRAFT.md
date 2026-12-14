# Statements line-item mapping: slice 1 draft for review

**2026-12-11 · Draft for owner review · Belongs to
[the mapping plan](STATEMENTS-LINE-ITEM-MAPPING-PLAN.md)**

Two things to review before slice 1 starts: the corporate taxonomy and the
inventory of what the subtotal rename touches. Nothing here is implemented.
The tables below were generated from the [original JSON draft][taxonomy-draft].
The [shipped corporate taxonomy](../../../finstack-quant/statements/data/taxonomy/corporate.json)
is maintained separately.

[taxonomy-draft]: https://github.com/jeickmeier/finstack-quant/blob/a00f5473ebd04e65b349ed65822c969af5bba3c9/docs/plans/todo/STATEMENTS-TAXONOMY-CORPORATE-DRAFT.json

## Part 1: corporate taxonomy

47 items: 15 income statement, 15 balance sheet, 15 cash flow, 2 debt
service. 11 carry a derivation. Checked by script: ids and aliases are unique,
every derivation reads only taxonomy ids, and all 24 inputs the `fin.*`
catalog reads are present.

Fields per item:

- `kind`: `flow` rolls up by sum, `stock` by period end.
- `sign` (`normal_sign` in the file): `positive` means a negative value in
  every period draws a warning in the import report (a likely missed sign
  flip); `either` means no warning. It never changes a number.
- `derivation`: the fallback formula when the borrower does not report the
  item. The reported figure wins in each period it exists; the derivation
  fills the rest.
- `aliases`: matched after folding (lower case, punctuation and extra spaces
  removed, `&` kept). The list is a starting set; firm alias packs extend it.

### Income statement

| id | kind | sign | derivation when not reported | aliases |
| --- | --- | --- | --- | --- |
| `revenue` | flow | positive |  | rev, revenues, total revenue, total revenues, net revenue, net revenues, sales, net sales, total net sales, total sales, turnover |
| `cogs` | flow | positive |  | cogs, cost of goods sold, cost of sales, cost of revenue, cost of revenues, cost of products sold, direct costs |
| `gross_profit` | flow | either | `revenue - cogs` | gross profit, gross margin, gross income |
| `opex` | flow | positive |  | opex, operating expenses, total operating expenses, operating costs, sg&a, sga, selling general and administrative |
| `operating_income` | flow | either | `gross_profit - opex` | operating income, operating profit, income from operations, operating income loss, profit from operations |
| `ebit` | flow | either | `operating_income` | ebit, earnings before interest and taxes, earnings before interest and tax |
| `depreciation` | flow | positive |  | depreciation, depreciation expense, depreciation of property plant and equipment |
| `amortization` | flow | positive |  | amortization, amortisation, amortization expense, amortization of intangibles, amortization of intangible assets |
| `depreciation_amortization` | flow | positive | `depreciation + amortization` | d&a, da, depreciation and amortization, depreciation & amortization, depreciation and amortisation, depreciation amortization |
| `ebitda` | flow | either | `ebit + depreciation_amortization` | ebitda, reported ebitda, earnings before interest taxes depreciation and amortization |
| `interest_expense` | flow | positive |  | interest expense, interest expense net, net interest expense, finance costs, finance expense, interest and financing costs |
| `ebt` | flow | either | `ebit - interest_expense` | ebt, pretax income, pre-tax income, income before taxes, income before income taxes, earnings before taxes, profit before tax, income loss before income taxes |
| `tax_expense` | flow | either |  | tax expense, income tax expense, income taxes, provision for income taxes, income tax provision, taxation |
| `net_income` | flow | either | `ebt - tax_expense` | net income, net income loss, net profit, net earnings, profit for the period, profit for the year, net loss |
| `operating_tax` | flow | either |  | operating tax, operating taxes, nopat tax, tax on ebit |

### Balance sheet

| id | kind | sign | derivation when not reported | aliases |
| --- | --- | --- | --- | --- |
| `cash` | stock | positive |  | cash, cash and cash equivalents, cash & cash equivalents, cash and equivalents, cash and bank balances |
| `accounts_receivable` | stock | positive |  | accounts receivable, accounts receivable net, trade receivables, receivables, trade and other receivables, ar |
| `inventory` | stock | positive |  | inventory, inventories, stock, stocks |
| `current_assets` | stock | positive |  | current assets, total current assets |
| `ppe` | stock | positive |  | ppe, pp&e, property plant and equipment, property plant and equipment net, net ppe, fixed assets, tangible fixed assets |
| `total_assets` | stock | positive |  | total assets, assets total |
| `accounts_payable` | stock | positive |  | accounts payable, trade payables, payables, trade and other payables, ap |
| `current_liabilities` | stock | positive |  | current liabilities, total current liabilities |
| `total_debt` | stock | positive |  | total debt, gross debt, total borrowings, borrowings, total indebtedness, funded debt, interest bearing debt |
| `total_liabilities` | stock | positive |  | total liabilities, liabilities total |
| `retained_earnings` | stock | either |  | retained earnings, accumulated deficit, retained earnings accumulated deficit, accumulated earnings, retained profits |
| `total_equity` | stock | either |  | total equity, total shareholders equity, total stockholders equity, shareholders equity, stockholders equity, total equity deficit, net assets, book equity |
| `working_capital` | stock | either | `current_assets - current_liabilities` | working capital, net working capital, nwc |
| `operating_invested_capital` | stock | positive |  | invested capital, operating invested capital, capital employed |
| `total_liquidity` | stock | positive |  | total liquidity, liquidity, available liquidity |

### Cash flow

| id | kind | sign | derivation when not reported | aliases |
| --- | --- | --- | --- | --- |
| `cfo` | flow | either |  | cfo, cash from operations, cash flow from operations, net cash provided by operating activities, net cash from operating activities, cash flows from operating activities, operating cash flow |
| `cfi` | flow | either |  | cfi, cash from investing, net cash used in investing activities, net cash from investing activities, cash flows from investing activities |
| `cff` | flow | either |  | cff, cash from financing, net cash used in financing activities, net cash from financing activities, net cash provided by financing activities, cash flows from financing activities |
| `net_change_in_cash` | flow | either | `cfo + cfi + cff` | net change in cash, net increase decrease in cash, net increase in cash, change in cash, net cash flow, total cash flow |
| `capex` | flow | positive |  | capex, capital expenditures, capital expenditure, purchases of property plant and equipment, purchase of property and equipment, additions to property plant and equipment |
| `ppe_additions` | flow | positive |  | ppe additions, additions to ppe, fixed asset additions |
| `intangible_additions` | flow | positive |  | intangible additions, additions to intangibles, purchases of intangible assets, capitalized software, capitalised development costs |
| `change_in_working_capital` | flow | either |  | change in working capital, changes in working capital, changes in operating assets and liabilities, working capital changes, change in net working capital |
| `dividends` | flow | positive |  | dividends paid, dividends, distributions paid, distributions to shareholders, dividends paid to shareholders |
| `dividends_declared` | flow | positive |  | dividends declared, dividends declared and paid |
| `cash_interest` | flow | positive |  | cash interest, cash interest paid, interest paid, cash paid for interest |
| `cash_taxes` | flow | positive |  | cash taxes, cash taxes paid, income taxes paid, taxes paid, cash paid for income taxes |
| `free_cash_flow` | flow | either | `cfo - capex` | free cash flow, fcf, levered free cash flow |
| `funds_from_operations` | flow | either | `cfo - change_in_working_capital` | funds from operations, ffo |
| `cash_burn` | flow | positive |  | cash burn, burn, net burn, monthly burn |

### Debt service

| id | kind | sign | derivation when not reported | aliases |
| --- | --- | --- | --- | --- |
| `scheduled_cash_interest_due` | flow | positive |  | scheduled cash interest, scheduled interest |
| `scheduled_principal_due` | flow | positive |  | scheduled principal, scheduled amortization, mandatory amortization, scheduled debt repayment |

### Where the items come from

- The 24 inputs the metric catalog reads, with the definitions in
  `statements/data/metrics/README.md` carried over word for word in meaning.
- The six subtotals moving out of `fin.*` (D3), with the formulas of accepted
  decision `statements-contracts/07-earnings-and-margins.md`.
- Items the check, credit and scoring consumers read today through node maps:
  `total_liabilities`, `retained_earnings`, `ppe`, `current_assets`,
  `working_capital`, `cfo`, `cfi`, `cff`, `net_change_in_cash`,
  `ppe_additions`, `intangible_additions`, `dividends`, `dividends_declared`,
  `change_in_working_capital`, `cash_burn`, `total_liquidity`.
- One new item, `depreciation_amortization` (R2).

Two consumer names fold onto existing ids rather than becoming items: the
scoring map's `sales` is `revenue` and its `book_equity` is `total_equity`;
the check map's `pretax_income` is `ebt`.

### Left out on purpose

Not needed by any metric or check today, so not in the first cut. Each is a
one-line addition later: `sga`, `research_development`, `interest_income`,
`other_income`, `goodwill`, `intangible_assets`, `deferred_revenue`,
`accrued_liabilities`, `short_term_debt`, `long_term_debt`,
`lease_liabilities`, `minority_interest`, `debt_issuance`, `debt_repayment`,
`acquisitions`, `stock_compensation`. Adjusted EBITDA is also out: it belongs
to the adjustments bridge, not to a reported line.

### Review questions

**Decided 2026-12-11:**

- **R2 accepted.** `depreciation_amortization` is in; EBITDA derives from it.
- **No proxies (R5, R8, R13, R14, and R17 by the same rule).** `operating_tax`,
  `operating_invested_capital`, `cash_interest`, `cash_taxes` and `cash_burn`
  have no derivation. A metric that needs one of them is reported as blocked
  until the item is supplied. A derivation is allowed only where the formula
  is an identity.

- **R15 and R16 confirmed as house definitions.** `free_cash_flow = cfo - capex`
  (levered, after interest and tax, before debt repayment) and
  `funds_from_operations = cfo - change_in_working_capital`, with the
  working-capital change signed as on the cash flow statement.

The other questions stand as drafted until changed.

| # | Item | Question |
| --- | --- | --- |
| R1 | `opex` | 'SG&A' is listed as an alias of total opex. That is right only when SG&A is the borrower's only operating-expense line; otherwise the analyst maps several rows to opex. Keep or drop the alias? |
| R2 | `depreciation_amortization` | NEW item, not in today's catalog. Many borrowers report one combined D&A line; without this item EBITDA is underivable for them. EBITDA's derivation changes from 'ebit + depreciation + amortization' to 'ebit + depreciation_amortization' (same number when both are split). |
| R3 | `ebitda` | 'Adjusted EBITDA' is deliberately NOT an alias: it must not land on reported ebitda silently. Confirm. |
| R4 | `interest_expense` | 'Net interest expense' and 'interest expense, net' are aliases although the item is gross by definition. Borrowers often report only the net figure. Keep (pragmatic) or drop (strict)? |
| R5 | `operating_tax` | No derivation proposed, so fin.roic is blocked unless supplied. Candidate fallback: ratio(tax_expense, ebt) * ebit (effective rate applied to EBIT). An approximation, not an identity. Add it? |
| R6 | `inventory` | 'stock'/'stocks' are UK usage for inventory but can also mean equity ('common stock' folds differently and will not match). Keep? |
| R7 | `total_debt` | Rarely one reported line; usually a many-to-one mapping (current portion + long-term debt + leases?). Whether leases are in is agreement-specific and stays the analyst's mapping choice. |
| R8 | `operating_invested_capital` | No derivation proposed, so fin.roic is blocked unless supplied. Candidate fallback: total_debt + total_equity - cash (financing-side view; treats all cash as excess, which contradicts 'including required operating cash'). Add it? |
| R9 | `total_liquidity` | No derivation: undrawn availability is not on the statements. Could come from the capital structure later. |
| R10 | `net_change_in_cash` | Derivation ignores FX effect on cash; a reported row wins and the tie-out shows the gap. |
| R11 | `capex` | Cash flow statements show capex negative; the mapping row needs sign -1. The normal_sign warning catches a forgotten flip. |
| R12 | `dividends_declared` | Lives in the equity roll-forward, not the cash flow statement; 'statement' has no equity value today. Add an 'equity' statement, or leave it under cash_flow? |
| R13 | `cash_interest` | No derivation proposed, so cash_interest_coverage and ebitda_less_capex_coverage are blocked unless supplied. Candidate fallback: interest_expense (wrong whenever there is PIK or a large accrual swing). Add it? |
| R14 | `cash_taxes` | No derivation proposed, so fixed_charge_coverage is blocked unless supplied. Candidate fallback: tax_expense (ignores deferred tax). Add it? |
| R15 | `free_cash_flow` | Definition choice: cfo - capex (levered, after interest and tax, before debt repayment). Confirm this is the house definition. |
| R16 | `funds_from_operations` | Relies on change_in_working_capital being signed as on the cash flow statement. Confirm. |
| R17 | `cash_burn` | Needed only by the liquidity-runway check. Candidate derivation: -free_cash_flow. Add it, or leave reported-only? |
| R18 | `scheduled_cash_interest_due` | Normally defined from the capital structure (cs.scheduled_cash_interest_due.total), not from a borrower statement row. |
| R19 | `scheduled_principal_due` | Normally defined from the capital structure (cs.scheduled_principal_due.total). |

On the four approximation questions (operating tax, invested capital, cash
interest, cash taxes): the draft derives an item only where the
formula is an identity. Where the only fallback is an approximation it is
left without one, so the metric shows as blocked instead of quietly using a
proxy. Adding the proxies would unblock `roic`, `cash_interest_coverage`,
`ebitda_less_capex_coverage` and `fixed_charge_coverage` for most borrowers,
at the price of numbers that are wrong in known cases. The coverage report
lists every derived item either way.

## Part 2: rename inventory (D3)

The six subtotals `gross_profit`, `operating_income`, `ebit`, `ebitda`, `ebt`,
`net_income` stop being `fin.*` metrics. Counted with
`rg 'fin\.(gross_profit|operating_income|ebitda|ebit|ebt|net_income)\b'`,
excluding build output and `docs/plans`: **151 references in 24 files.** No
notebook and nothing under `finstack-quant-ui` references them.

| Area | Files | Refs | What changes |
| --- | --- | --- | --- |
| Catalog data | `statements/data/metrics/fin_basic.json` | whole file | Deleted: all six of its metrics move to the taxonomy. The catalog drops from 34 to 28 metrics in four files |
| Catalog data | `fin_returns.json`, `fin_leverage.json`, `fin_credit.json` | 10 | Description text only. The formulas already write `ebitda`, `ebit`, `net_income` unqualified, so they need no edit: with no sibling metric of that name the reference stays a model node |
| Catalog docs | `statements/data/metrics/README.md` | 12 | File table, earnings ladder, returns section rewritten |
| Registry source | `registry/builtins.rs`, `registry/mod.rs`, `registry/dynamic.rs` | 19 | Drop the `fin_basic` embed; doc examples and unit tests that name the subtotals |
| Builder source | `builder/nodes.rs`, `builder/tests.rs`, `utils/formula.rs` | 11 | Doc examples and tests use a remaining metric (for example `fin.gross_margin`) |
| Rust tests | `tests/spec/registry_tests.rs` (58), `tests/registry_dynamic.rs`, `tests/evaluator_rollup.rs`, `benches/statements_operations.rs` | 66 | The bulk of the work. Tests of the ladder itself move to taxonomy tests; tests that only used a subtotal as "some metric" switch id |
| Crate docs | `statements/README.md` | 1 | Registry section |
| Python | `tests/test_statements_senior_review.py`, `tests/test_statements_capital_structure.py`, `tests/fixtures/statements_parity_expected.json`, `finstack_quant/statements/_registry.pyi` | 13 | Tests, one fixture value, one docstring example |
| WASM | `tests/facade/statements_senior_review.test.mjs` | 5 | Tests |
| Decisions | `docs/decisions/financial/statements-contracts/07-earnings-and-margins.md`, `09-returns-on-capital.md`, `README.md` | 5 | Accepted records name `fin.*` ids. The formulas do not change, only the ids and where they are declared; the records need an owner-approved amendment, not a silent edit |
| Changelog | `changelog/unreleased.md` | 9 | Existing entries stay as history; one new entry |

### Consequences to settle in slice 1

- **Who creates `ebitda` in a model that was not imported through a mapping.**
  Today `add_metric_from_registry("fin.debt_to_ebitda")` pulls `fin.ebitda` in
  as a dependency. After the move, `ebitda` is a taxonomy item, so the metric
  import must stage the taxonomy derivations its inputs need. The builder
  holds the taxonomy (`ModelBuilder::taxonomy`), and `with_builtin_metrics` is
  replaced by `add_available_metrics` in this slice, so the 96 call sites of
  the two metric-import methods (Rust 62, Python 16, WASM 18) are edited once.
- **Models that already define their own `ebitda` or `gross_profit` node.**
  These keep working and now mean the standard item. A model whose own
  `ebitda` is defined differently from the taxonomy derivation simply wins,
  the same as a reported row.
- **EBITDA through combined D&A (R2).** If accepted, the earnings decision
  record gains one line: EBITDA is EBIT plus `depreciation_amortization`,
  which is the sum of the two when they are reported apart.
- **LBO exit nodes.** `exit_debt_node`, `exit_cash_node`, `exit_claims_node`
  and `interim_distributions_node` are deal-specific in the existing tests
  (`funded_debt`, `eligible_cash`). They are not in this taxonomy. Whether D6
  removes them or leaves them as deal terms is a slice 6 question.
