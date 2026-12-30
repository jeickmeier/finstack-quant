# Credit capstones

[Credit review](credit_review.ipynb) takes Juniper Packaging from a cash flow
miss to a repriced loan ticket. [Credit pilot](credit_pilot.ipynb) runs a
historical replay and a shadow quarter on invented borrowers and displays the
coverage, time saved and exposure scorecards. These are synthetic cases, not
evidence of performance on a real desk.

## Run the notebooks

Follow the [notebook setup](../README.md#prerequisites), then run from the
repository root:

```sh
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py \
    --directory 10_capstone/credit_review.ipynb
uv run --no-sync python finstack-quant-py/examples/notebooks/run_all_notebooks.py \
    --directory 10_capstone/credit_pilot.ipynb
```

## Reconcile the credit review across hosts

The [shared case](../../../../finstack-quant/tests/fixtures/credit_review.json)
holds the Juniper inputs for the
[Rust checks](../../../../finstack-quant/tests/umbrella/credit_review.rs) and
[WASM checks](../../../../finstack-quant-wasm/tests/facade/credit_review_cases.mjs).

```sh
mise run rust-test-integration -- finstack-quant umbrella
mise run wasm-build-dev
node --test finstack-quant-wasm/tests/facade/credit_review.test.mjs
```

For the browser check, serve the repository root with
`uv run --no-sync python -m http.server --bind 127.0.0.1` and open
`/finstack-quant-wasm/tests/browser/credit-review.html` on that server.
The installed packages also run the shared case:
`mise run wasm-consumer-check -- <tarball>` for the packed npm module and
`python scripts/release/smoke_python_wheel.py` against an installed wheel.
See the [Econ evidence record](../../../../finstack-quant/econ/tests/reference/EVIDENCE.md)
for the cross-host comparison and past replay results.

## Run the coverage reporter

The [coverage reporter](../../../../scripts/ci/measure_credit_coverage.py)
reads a decision ledger. The
[small ledger](../../../../scripts/tests/fixtures/credit-coverage.csv) shows the
required columns and includes failed and unsupported tasks. The
[pilot ledger](../../../../scripts/tests/fixtures/credit-pilot.csv) contains the
38 synthetic cases from the notebook. Both are fixed reporter inputs; neither
requires notebook execution.

```sh
uv run --no-sync python scripts/ci/measure_credit_coverage.py scripts/tests/fixtures/credit-coverage.csv
uv run --no-sync python scripts/ci/measure_credit_coverage.py scripts/tests/fixtures/credit-pilot.csv
```

Coverage is the share of baseline minutes represented by independently
accepted decisions. The `--check` gate requires observed data, at least 80%
coverage in each period, an accepted task in each of statements, credit and
portfolio, and no unresolved material failures. It therefore exits with status
1 on either synthetic ledger.

For a real study, freeze the decision definitions, policy version, input hashes,
as-of dates and baseline minutes before the replay. Keep confidential records
outside the repository. Include failed, unsupported and manual work; count
each unit of exposure once per period. The reporter checks the supplied
records, not their completeness or the reviewers' attestations.
