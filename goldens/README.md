# Goldens

A golden calls the public API of an engine crate, the `finstack_quant` package or
the WASM facade, and compares the result with values produced outside this
repository. [ADR 0051](../docs/decisions/project/0051-goldens-harness.md) sets the
rules.

| Path | Contents |
| --- | --- |
| [fixtures.toml](fixtures.toml) | The origin of every test data file in the repository |
| `data/` | External reference data, by domain. Nothing else goes here. |
| `generators/` | Generator suites that write several folders: [QuantLib](generators/quantlib/), [Bloomberg](generators/bloomberg/) and [cited formulas](generators/academic/) |
| [known_discrepancies.json](known_discrepancies.json) | The recorded gaps between the engine and a reference that still have to be explained |
| [reconciliation/](reconciliation/README.md) | Written comparisons of vendor screens with independent calculations |
| [rust/](rust/) | The `finstack-quant-goldens` crate. Not published. |
| [python/](python/) | The pytest package |
| [wasm/](wasm/) | The Node test suite |

These are not goldens:

- **A unit test of a private item** stays in its crate, even when it compares with
  a cited constant.
- **A regression pin** records what the engine returned. It is an ordinary test in
  the crate it protects.
- **A test that needs only a market or an instrument** owns an `inputs` fixture
  without expected values.

## Running

```bash
mise run goldens                          # all three hosts, against existing builds
mise run goldens --rust --filter core     # one host, one domain or test name
mise run goldens --slow                   # the slow goldens
```

The gate has no separate stage for goldens. `mise run rust-test`,
`mise run python-test` and `mise run wasm-test` run them with the rest of each
suite. `mise run rust-test-crate -- <package>` does not run that crate's goldens.

The Python and WASM suites need a build first: `mise run python-build` and
`mise run wasm-build-dev`.

## Adding a golden

1. Produce the values with a script that never imports `finstack_quant`, or
   capture them from a vendor screen or a published table.
2. Save the file under `data/<domain>/`. Record its source, method and version,
   inputs, conventions, units and tolerance rationale
   ([ADR 0048](../docs/decisions/project/0048-reference-provenance-and-version-pinning.md)).
3. Put the script beside the data. Use `generators/` when it writes several
   folders, and `generators/academic/` when it implements a cited formula.
4. Add the file to [fixtures.toml](fixtures.toml) as `vendor`,
   `external_generator.<name>` or `cited_formula.<name>`.
5. Add the test to each host that exposes the function. Compare the unmodified
   result with the fixture, within its tolerance.

[check_fixture_origins.py](../scripts/checks/check_fixture_origins.py) enforces the
ledger, the location of external data, and that only this directory reads it.

## Rust suite format

`finstack_quant_goldens::suite` loads and compares the Rust goldens of every
domain except pricing. `load_suite_from_path` and `load_suite_from_str` read a
`GoldenSuite<T>`, and `GoldenAssert` adds the suite and case names to a mismatch.
[variance.rs](rust/tests/core/variance.rs) is a complete example, including the
test that checks the provenance fields.

Fixtures use one v1 envelope. Arrays and bare objects are rejected.

```json
{
  "meta": {
    "suite_id": "realized_variance",
    "description": "Realized variance estimators",
    "reference_source": { "name": "QuantLib", "version": "1.32" },
    "generated": {
      "at": "2026-08-02T12:00:00Z",
      "by": "gen_vol_golden.py",
      "command": "uv run python gen_vol_golden.py"
    },
    "status": "certified",
    "schema_version": 1
  },
  "cases": [
    {
      "id": "case_1",
      "inputs": { "...": "..." },
      "expected": { "value": 0.0412, "tolerance": { "type": "bp", "value": 0.5 } }
    }
  ]
}
```

`cases` is decoded as the caller's own case type, so each suite defines its own
input/expected shape. `meta.extra` (and `ReferenceSource.extra`) carry
suite-specific metadata without changing the envelope.

### Strictness

Deserialization is deliberately unforgiving so a malformed fixture fails loudly
instead of silently weakening a test:

- `meta.schema_version` is **required** and must be `1`.
- `GoldenSuite`, `SuiteMeta`, `Tolerance`, and `Expectation` deny unknown
  fields.
- `Expectation` is untagged, so exact-shaped and range-shaped fixtures cannot be
  mixed in one entry (`{"value":…, "min":…}` is rejected).
- Legacy flat tolerance keys (`tolerance_abs`, `tolerance_rel`, `tolerance_bp`,
  `tolerance_pct`) are rejected; use the tagged `tolerance` object.
- Top-level arrays and single-case objects are rejected.

### Tolerances

| Wire `type` | Rust variant | Meaning |
|-------------|--------------|---------|
| `abs` | `Tolerance::Abs(t)` | `abs(actual - expected) <= t` |
| `rel` | `Tolerance::Rel(t)` | `abs((actual - expected) / expected) <= t` (fraction) |
| `bp` | `Tolerance::Bps(t)` | `abs(actual - expected) * 10_000 <= t` |
| `pct` | `Tolerance::Pct(t)` | relative error expressed in percent `<= t` |

`bp` is an **absolute** difference scaled by 10 000, which is what you want for
rate-like quantities held as decimals: 0.05004 against 0.05000 is 0.4 bp. It is
not a relative measure, so it is the wrong unit for price-scale quantities.

Both `rel` and `pct` require a nonzero reference and retain their declared
units at every scale. Use an explicit absolute tolerance for differences
around zero. A tolerance must be finite and nonnegative.

Omitting `tolerance` on an `Exact` expectation requires numerical equality.
Ranges need at least one finite bound. When both bounds are present, the
minimum must be at most the maximum. All observations must be finite.

### Provenance

Every fixture should record where its numbers came from, because that is the
only thing that makes a mismatch actionable:

- `meta.reference_source.name` — source of the expected values
- `meta.generated.at` / `meta.generated.by` — when and by what
- `meta.generated.command` — the exact regeneration command, when one exists
- `meta.status` — `certified`, `provisional`, or `pending_validation`

`status` defaults to `"unknown"` when absent; a suite worth trusting sets it.
The [testing standards](../.agents/rules/rust/testing-standards.md) give the
workspace policy on golden data.

## Generators

Each generator runs by hand when its inputs change. No gate runs them.

### QuantLib suites

`generators/quantlib/` generates native QuantLib reference fixtures. Two families
share the package and are deliberately not merged — different schemas, different
scenarios:

- **pricing** — `finstack_quant.golden/1` fixtures under
  `goldens/data/pricing/quantlib/`.
- **attribution** — T0/T1 plus expected-attribution JSON under
  `goldens/data/valuations/quantlib_parity/`.

Product builders are split by asset class: `basis.py`, `bond_analytics.py`, `bonds.py`,
`carry.py`, `cds_option.py`, `cms.py`, `cms_spread.py`, `commodity.py`,
`commodity_swaption.py`, `convertible.py`, `credit.py`, `credit_index.py`, `deposits.py`,
`early_exercise.py`, `future_options.py`, `fx.py`, `fx_exotics.py`, `fx_touch.py`,
`heston_monte_carlo.py`, `inflation.py`, `linear.py`, `loans.py`, `monte_carlo.py`, `ndf.py`,
`options.py`, `pde.py`, `rate_options.py`, `rates.py`, `short_rate.py`,
`short_rate_monte_carlo.py`, `stochastic_vol.py`, `tranche.py`, `variance.py` and
`attribution.py`, with shared determinism helpers in `common.py` (fixed valuation/capture
dates, QuantLib >= 1.41 floor). QuantLib's Python package lacks synthetic CDOs and variance
swaps, so `tranche.py` and `variance.py` take their references from the C++ programs in
`cpp/`, which `cpp_reference.py` compiles on demand (`quantlib-config` on `PATH`,
e.g. `brew install quantlib`). `generate.py` is the
CLI; `--check` reports generator drift instead of writing.

```bash
uv run python -m goldens.generators.quantlib.generate --family pricing --product all           # rewrite pricing fixtures
uv run python -m goldens.generators.quantlib.generate --family pricing --product all --check   # drift check only
uv run python -m goldens.generators.quantlib.generate --family attribution --product all
uv run python -m goldens.generators.quantlib.generate --family attribution --product all --check
```

Fixtures record the QuantLib version that wrote them. A check under another version
reports that text as drift, so compare with the recorded version.

QuantLib (`quantlib>=1.41`, Python `goldens` dependency group — run
`mise run python-sync` first) is needed only to *generate* fixtures. The
generated JSON is checked in, so the Rust and Python golden suites consume it
without a QuantLib install.

### Bloomberg market-capture tools

`generators/bloomberg/` holds scripts that replay or transcribe Bloomberg screen
captures (they are not hand-coded pricing references):

- `generators/bloomberg/cdx_market.py` — after `mise run python-build`, run
  `uv run --no-sync python goldens/generators/bloomberg/cdx_market.py --csv target/cdx.csv`
  to compare the IG 46 trade, twelve IG 47 observations and seven HY 47 trades
  against their active fixture tolerances. Temporary premium limits are 0.15% of
  the Bloomberg premium for IG and 0.25% for HY, with a USD 6 absolute floor.
  The forward spread limit is temporarily 0.35 bp for IG 46 and stays at 0.07 bp
  for IG 47. The temporary IR DV01 limits for these USD 100 million tickets are
  USD 35 per bp for IG and USD 100 per bp for HY.
  The [CDX reconciliation](data/pricing/bloomberg/cds_option/RECONCILIATION.md)
  also reports the results under the original limits.
  The CSV includes model-minus-screen errors, the dated
  price on the same curves and the original dated IG 46 control. The script
  returns status 1 for any external miss, including discrepancies tracked by
  the golden suite. It never rewrites the source observations.
  The replay reads the price and registered metrics directly from `price_instrument`.
  `scripts/tests/test_cdx_market.py` compares every reported value and each
  dated price with a direct valuation using an anonymous instrument ID and
  no screen metadata. It replaces the comparison values to check that the
  replay uses only their keys. The Rust and Python golden runners also verify
  that changing the reference values leaves their results unchanged.
- `generators/bloomberg/ibm_asw_projection.py` — rebuilds the IBM EUR 2034 callable
  bond projection curve from the captured SWYC discount factors.

### Single-purpose QuantLib and cited academic references

Each of these verifies or rebuilds checked-in fixtures from QuantLib pricing
engines, SciPy quadrature, or a simple closed-form formula with an explicit
academic citation (never importing `finstack_quant`). They run by hand when a
fixture's inputs change; no gate calls them.

| Script | Fixture / Scope | Basis |
| --- | --- | --- |
| `generators/quantlib/lr_quantlib_reference.py` | `goldens/data/models/production_lr_quantlib.json` | QuantLib `BinomialVanillaEngine` (`lr`) |
| `generators/quantlib/implied_vol_reference.py` | `goldens/data/models/quantlib_implied_vol.json` | QuantLib `blackFormula` & `bachelierBlackFormula` |
| `generators/quantlib/bermudan_hw1f_greeks.py` | Bermudan HW1F FD benchmarks (`production_audit.rs`, `metric_reuse.rs`) | QuantLib `FdHullWhiteSwaptionEngine` |
| `generators/academic/cms_floorlet_reference.py` | ATM CMS-10Y floorlet (`usd_10y_cms_floorlet_atm_hagan_ref.json`) | Cited Hagan (2003) static replication + QuantLib `NumericHaganPricer` cross-check |
| `generators/academic/realized_variance_reference.py` | `goldens/data/core/realized_variance.json` | Cited Parkinson (1980), Garman-Klass (1980), Rogers-Satchell (1991), Yang-Zhang (2000) |
| `generators/academic/sabr_smile_reference.py` | `goldens/data/models/sabr/*.json` | Cited Hagan et al. (2002) & Obloj (2008) SABR closed form |
| `generators/academic/cashflows_reference.py` | `goldens/data/cashflows/cashflows_independent.json` | Decimal cash ledger; PSA, SDA and ABS conventions (Bond Market Association 1999) |
| `generators/academic/sculpting_reference.py` | `goldens/data/cashflows/sculpting_references.json` | Decimal debt service sized to a cover ratio (Yescombe 2014) |
| `generators/academic/deposit_book_reference.py` | `goldens/data/portfolio/book_rollup.json` | Decimal deposit cashflows under ISDA (2006) day counts |
| `generators/academic/risk_budget_reference.py` | `goldens/data/models/risk_budget.json` | Decimal normal tail and Euler shares (Litterman 1996) |
| `generators/academic/variance_observations_reference.py` | `goldens/data/valuations/variance_observations.json` | Decimal log returns and an `erfc` Black option strip (Demeterfi et al. 1999) |
| `generators/academic/vendor_bond_reference.py` | `goldens/data/valuations/vendor_bond.json` | Decimal par call and street yield (Mayle 1993) |
| `generators/academic/tranche_loss_reference.py` | `goldens/data/valuations/production_tranche_loss_reference.json` and, with `--distribution`, `pool_loss_distribution.json` | SciPy `binom` + `quad` and `quad_vec` (Vasicek 1987; Hull & White 2004) |

### Tranche numerical references

`generators/academic/valuation_tranche_reference.py` produces independent references
from a reviewed Rust diagnostic export using SciPy QUADPACK and directed-rounding
Decimal enclosures. Its module docstring gives the pinned NumPy/SciPy invocation
and the numerical scope. Full generation is expensive; it is separate from
`gen-write` and ordinary tests.

`generators/academic/tranche_reference_storage.py` writes compact regression pins and
keeps the complete baseline report in `<output-stem>.report.json` beside them. The
[provenance manifest](../benchmarks/valuation-evidence.json) pins the retained
numerical payload and the original full fixture in Git history.
`scripts/tests/test_tranche_reference_storage.py` checks payload integrity, coverage and
lossless storage; the [valuation record](../benchmarks/VALUATION_PERFORMANCE.md#running-current-checks)
gives the scoped Rust command that checks current prices against those pins.

### Testing the generators

```bash
uv run --no-sync pytest goldens/generators/quantlib/test_generate.py -q   # needs QuantLib
```

`python-test` does not collect this file, because it needs QuantLib.
