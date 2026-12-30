# Finstack Quant Documentation

Finstack Quant is a Rust-native financial computation engine with Python and
WebAssembly bindings. Start here when you need the public documentation map for
concepts, package usage, examples, references, and contributor-facing design
notes.

## Getting Started

- [`README.md`](../README.md): product overview, quick start, package map, and
  common development commands.
- [`finstack-quant-py/README.md`](../finstack-quant-py/README.md): Python package
  overview, build commands, imports, stubs, parity checks, and common pitfalls.
- [`finstack-quant-py/examples/notebooks/README.md`](../finstack-quant-py/examples/notebooks/README.md):
  every example notebook in reading order, from foundations through pricing,
  analytics, statements, portfolios, scenarios, advanced methods,
  econometrics, reporting and capstone workflows.

## Concepts

- [Pricing paths and lattice windows](PRICING_CAPTURE.md) covers chart data
  from a base valuation, including bounded exports and per-path cashflows.
- [`REFERENCES.md`](REFERENCES.md): canonical sources for formulas, conventions,
  and market practice.
- [Financial methodologies](decisions/financial/README.md): calculation-to-method
  inventory, adoption rationale, selection behavior, and open evidence gaps.
- [`SERDE_STABILITY.md`](SERDE_STABILITY.md): canonical serde contract rules,
  source-of-truth policy, and reproducible generation requirements.
- [`CONTRACTS.md`](CONTRACTS.md): current persisted-contract matrix, strict
  loaders, exact v1 markers, canonical JSON, generated schemas, structured
  diagnostics, and materialization API links.
- [`MATERIALIZATION_BENCHMARKS.md`](../benchmarks/MATERIALIZATION_BENCHMARKS.md): reproducible
  portfolio materialization fixtures, performance gates, profiling procedure,
  and reference results.
- [`../finstack-quant-py/DOCS_STYLE.md`](../finstack-quant-py/DOCS_STYLE.md):
  Python binding documentation style for PyO3 comments, `.pyi` docstrings, and
  examples.
- [`../finstack-quant-py/parity_contract.toml`](../finstack-quant-py/parity_contract.toml):
  Python and WASM binding parity contract.

## Tutorials And Examples

The Python notebooks are the main tutorial path. Each one answers a desk
question. [`index.toml`](../finstack-quant-py/examples/notebooks/index.toml) sets
the reading order across ten levels.

1. Foundations (`01_foundations`): money, dates, rates and curves, and the
   conventions behind every calculation.
2. Pricing and risk (`02_pricing`): price an instrument, read its risk and
   explain its profit and loss.
3. Performance and analytics (`03_analytics`): measure returns, find what drove
   them and study signals.
4. Financial statements (`04_statement_modeling`): model a company, test its
   covenants and value it.
5. Portfolios (`05_portfolio`): build a book, value it and manage its risk.
6. Scenarios (`06_scenarios`): describe a market move once, then see what it
   does.
7. Advanced methods (`07_advanced_quant`) — simulation, correlation, margin
   and capital.
8. [Econometrics](../finstack-quant-py/examples/notebooks/08_econometrics/README.md)
   (`08_econometrics`) groups forecasts, credit analysis, investment decisions,
   policy, risk and research methods by role.
9. Reporting (`09_reporting`): [charts and tables](../finstack-quant-py/finstack_quant/reporting/README.md)
   a portfolio manager can use.
10. Capstones (`10_capstone`) — complete workflows from market inputs to a
    decision.

Start at
[`finstack-quant-py/examples/notebooks/README.md`](../finstack-quant-py/examples/notebooks/README.md),
which names every notebook.

Run them all from the repository root:

```bash
mise run python-examples
```

## Development Notes

- [`decisions/`](decisions/README.md): accepted project policies, code standards,
  specific code decisions, financial conventions, and labeled methodology drafts, with examples,
  enforcement requirements, and separate follow-up registers for outstanding work.
- [`../CONTRIBUTING.md`](../CONTRIBUTING.md): contribution workflow, project
  principles, and binding-change checklist.
- [`../INVARIANTS.md`](../INVARIANTS.md): cross-crate numerical and API
  invariants that must hold across releases.
- [`CONTRACTS.md`](CONTRACTS.md): maintained contract catalog, including
  generation and CI drift checks.

## Package Surfaces

- Rust: `finstack-quant/` contains the umbrella crate and domain crates.
- Python: `finstack-quant-py/` contains PyO3 bindings, stubs, tests, parity
  checks, and notebooks.
- WebAssembly: `finstack-quant-wasm/` contains wasm-bindgen exports, the
  JavaScript facade, TypeScript declarations, and WASM tests.
