# finstack-quant-py examples

Runnable material for the Python bindings, in three forms: teaching notebooks,
standalone scripts, and the reports some scripts produce.

Everything here runs against the compiled extension. Build it first:

```bash
mise run python-build
```

## Layout

```
examples/
  notebooks/   Jupyter notebooks, ordered by notebooks/index.toml (01_foundations ... 10_capstone)
  scripts/     standalone .py examples, each runnable on its own
  reports/     committed Markdown output produced by a script
```

## `notebooks/`

Ten levels of notebooks cover foundations, pricing, analytics, statements,
portfolios, scenarios, advanced methods, [econometrics by role](notebooks/08_econometrics/README.md),
reporting and capstone workflows. Each notebook types its own inputs and builds what it needs from the
library.

It has its own documentation — see
[`notebooks/README.md`](notebooks/README.md) for every notebook in reading
order, the input and setup-cell conventions, and the style rules. Not repeated here.

Batch execution:

```bash
mise run python-examples                                   # runs every notebook, on a copy
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py --help
```

`run_all_notebooks.py` executes each notebook with `nbclient` and prints a
pass/fail summary. Flags: `--directory` (a subdirectory or a single `.ipynb`),
`--timeout` (per notebook, default 300s), `--verbose`, `--fail-fast`, and
`--save-outputs` to write executed notebooks back with fresh outputs.

## `scripts/`

Standalone examples. Each is a plain module with a `main()`, runnable directly
from the repository root. The plot examples need the `plots` extra or the development environment.

| Script | What it does |
|--------|--------------|
| `instrument_plots.py` | Price a fixed-rate bond and save its key-rate DV01 and cashflows to `instrument.png` |
| `performance_plots.py` | Plot returns and drawdown on a shared date axis and save `performance.png` |
| [`publication.py`](scripts/publication.py) | Render selected Econ responses and intervals to [offline HTML, SVG, PNG and PDF](../../finstack-quant/econ/tests/reference/publication.md) |
| `statements_test_a.py` | Runs the Test A financial-statements readiness checks: model round-trip, schema validation of `FinancialModelSpec` and `NormalizationConfig`, Rust evaluation, and normalization. Optionally writes a signed Markdown report |
| `run_all_scripts.py` | Discovers and executes the other scripts, skipping itself and `.ipynb_checkpoints`, and prints a per-script pass/fail line |

Run one:

```bash
uv run python finstack-quant-py/examples/scripts/performance_plots.py
```

Run them all:

```bash
uv run python finstack-quant-py/examples/scripts/run_all_scripts.py
```

`run_all_scripts.py` runs each script with `cwd` set to the script's own
directory and a 120-second timeout, so anything a script writes relative to the
current directory lands in `scripts/`.

### `statements_test_a.py` flags

```bash
# mechanical checks only; does not touch the committed report
uv run python finstack-quant-py/examples/scripts/statements_test_a.py

# treat the conditional readiness gate as a failure
uv run python finstack-quant-py/examples/scripts/statements_test_a.py --strict-readiness

# regenerate the named report (both --signer and --signed-on are required)
uv run python finstack-quant-py/examples/scripts/statements_test_a.py \
    --write-report --signer Jon --signed-on 2026-08-02
```

`--report-path` overrides the destination. The write is atomic: content goes to
a temp file in the destination directory, is fsynced, mode-fixed to 0644 on the
open descriptor, and only then renamed over the target — so a failed run cannot
leave a truncated report behind.

## `reports/`

Committed output, not input.

| File | Produced by |
|------|-------------|
| `statements_test_a_report.md` | `scripts/statements_test_a.py --write-report` |

Do not hand-edit it; regenerate it with the command above so the signer and
date fields stay consistent with the checks that actually ran.

## What CI enforces about this directory

The examples are tested, not merely shipped. From
[`../tests/`](../tests/README.md):

- `test_notebook_hygiene.py` — AST scan of every notebook for failure-hiding
  constructs around `finstack_quant` calls. A cell that demonstrates a failure
  on purpose must carry the `intentional-negative` tag.
- `test_notebook_style.py` — the notebook style rules (short forms, paragraphs,
  no `_shared` imports, names in prose); see
  [`notebooks/README.md`](notebooks/README.md#notebook-style-rules).
- `test_run_all_notebooks.py` — unit-tests the notebook runner and executes a
  few notebooks end to end.
- `test_run_all_scripts.py` — unit-tests `run_all_scripts.py` and pins the
  symbols the scripts import from `finstack_quant.{analytics, portfolio,
  statements_analytics, valuations}`, so a binding rename breaks the test
  rather than the example.
- `test_statements_test_a_example.py` — drives `statements_test_a.py` as a
  subprocess and asserts the report write is atomic and that a default run
  leaves `reports/statements_test_a_report.md` untouched.

Consequence: if you rename a binding, update the examples in the same change.

## See also

- [`notebooks/README.md`](notebooks/README.md) — the notebook guide
- [`../README.md`](../README.md) — the Python package overview
- [`../tests/README.md`](../tests/README.md) — the test suite that guards these
  examples
