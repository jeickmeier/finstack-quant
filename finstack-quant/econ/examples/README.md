# Choose a model and reuse a fit

Start with the quantity you want to estimate. The
[scope table](../README.md#implemented-scope) lists the limits for each method.

| Research question | Starting point | What the data need to support |
| --- | --- | --- |
| Which model predicts downgrades better, and how uncertain is a spread exposure? | [Applied research](applied_research.rs) and [expected results](../README.md#applied-research) | Match outcome maturity across models. For panel uncertainty, retain the issuer and period cluster keys. |
| Could forecasts support a credit review or a selection signal? | [Investment replay](investment.rs) and its [timing and verification guide](investment/README.md) | Freeze releases, grades and membership at the cutoff. Compare scenarios separately from realized exits and returns. |
| What is the fitted mean at a new value of x? | `linear` and `predict` | A full-rank design and observations left to estimate noise. New columns must have the original order and units. |
| What is the probability of a binary event? | [`logit` and `predict_logit`](../README.md#estimate-an-event-probability) | A common outcome horizon and both classes in training. Keep held-out outcomes separate for `evaluate_events`. |
| How do changes within a unit relate to its outcome? | `fixed_effects` | Within-unit variation after the selected effects have been removed. |
| What if the treatment responds to the same shocks as the outcome? | `iv` (with optional `panel`) and `anderson_rubin` | A relevant excluded instrument with a defensible exclusion restriction. |
| What changed after groups adopted a policy at different dates? | `did` | Balanced histories, never-treated comparisons, parallel untreated trends and no anticipation. |
| Is there a jump at an eligibility threshold? | `rd` | Continuity at the cutoff and enough distinct scores in both windows. Supply receipt for a fuzzy design. |
| What can I forecast from the releases available today? | [Vintage forecast](vintage_forecast.rs) | Use the observations available by the forecast date. Compare ARIMA, VAR and a fixed Kalman system under the same information set. |
| How does a quarterly borrower forecast compare with management guidance? | [Quarterly borrower replay](quarterly_borrower.rs) and its [guide](../README.md#quarterly-borrower-forecasts) | Supply a fiscal calendar, dated filings, indicators and guidance. Keep each decision frozen when actuals change. |

Run a self-contained study from the workspace root with
`cargo run -p finstack-quant-econ --example NAME`, replacing `NAME`
with `applied_research`, `investment`, `policy_studies`, `quarterly_borrower`
or `vintage_forecast`. For other examples, choose the input or output
you need.

| Native target | Input and output |
| --- | --- |
| [`publication`](publication.rs) | Emits the bundled exhibits and summary as JSON for the offline publication consumer. |
| [`study`](study.rs) | Reads one JSON archive request from stdin and writes its JSON result. |
| [`regression_exchange`](regression_exchange.rs) | Exchanges TOML with Julia, or raw bytes in native `encode` and `decode` modes. |
| [`io_fetch`](io_fetch.rs) | [Fetch or reuse a pinned file](#acquire-a-pinned-input-output-file) and retain the manifest. |
| [`io_import`](io_import.rs) | [Inspect or import a table](#inspect-and-import-a-table) using an independent file digest. |

For a dated forecast, follow the [replication notebook](../../../finstack-quant-py/examples/notebooks/08_econometrics/quantitative_researchers/replication.ipynb).
Save the original inputs and model options. A [study](study.rs) accepts a
`StudyArchiveSpec` on standard input and emits its result as JSON. Use
the [exchange driver](../tests/reference/archive_exchange.py) to reproduce
a fifteen-member study in another host. The [regression exchange](regression_exchange.rs)
uses a [shared byte vector](../../../goldens/data/econ/julia/shared.md) at `/quant/fqs1`.
On native Rust, `StudyContainer::encode` packages a checked FQS1 archive
in HDF5 and `StudyContainer::decode` extracts it from HDF5 or JLD2.
Keep the inner archive within 16 MiB and the outer file within 32 MiB.
Julia owns its separate fitted objects. Save those separately if you need
to retain them when writing a fresh Quant container.
See the [release notes and commands](../tests/reference/2026-12-30-replay.md)
for supported model families and limitations.

Use the [publication example](../tests/reference/publication.md) to select shock
responses, compare two conditional quantiles and export offline HTML, SVG,
PNG and PDF from Rust, Python or Node.

See the [policy studies](policy_studies.rs) for three causal examples.
The [comparison notes](../../../goldens/data/econ/julia/README.md) explain which
settings to align before comparing to a Julia result.

## Compose the forecasting kernels

Run this Python snippet from the checkout root after building the Python
extension. It reads the releases visible at Juniper Packaging's `2025-09-30` review from
[quarterly_borrower.json](quarterly_borrower.json) and composes `nowcast`,
`conditional_var`, `ardl`, `splice_drivers` and `predict_ardl`. The
[full replay](quarterly_borrower/replay.rs) repeats these steps at every decision.

```python
import json
import math
from pathlib import Path

from finstack_quant import econ

fx = json.loads(Path("finstack-quant/econ/examples/quarterly_borrower.json").read_text())
day = next(d for d in fx["decisions"] if d["id"] == "2025-09-30")
names = ["output", "cost", "rate"]
end = day["origin"] + 1  # Project pending Q3 and target Q4.


macro = [
    row
    for row in econ.releases_as_of({
        "releases": fx["releases"],
        "entity": "macro",
        "names": names,
        "last": end,
        "cutoff": day["cutoff"],
    })
    if None not in row["values"]
]
history = [(row["period"], row["values"]) for row in macro]
fcf = econ.releases_as_of({
    "releases": fx["releases"],
    "entity": "Juniper Packaging",
    "names": ["fcf"],
    "last": end,
    "cutoff": day["cutoff"],
})
filed = [(row["period"], row["values"][0]) for row in fcf]

bridge = econ.nowcast({
    "entity": "macro",
    "targets": names,
    "releases": fx["releases"],
    "monthly": fx["nowcast"]["monthly"],
    "rules": fx["nowcast"]["rules"],
    "calendar": fx["calendar"],
    "first": history[-1][0] + 1,
    "last": day["origin"],
    "period_end": day["period_end"],
    "cutoff": day["cutoff"],
    "min_history": fx["nowcast"]["min_history"],
    "min_errors": fx["nowcast"]["min_errors"],
})
var_fit = econ.conditional_var({
    "names": names,
    "history": history,
    "initial": {"mean": bridge["means"], "covariance": bridge["covariance"]},
    "current": day["origin"],
    "end": end,
    "max_lags": fx["max_lags"],
    "scenarios": fx["scenarios"],
})

known = dict(filed)
periods = [period for period, _ in history]
dynamics = next(t for t in fx["targets"] if t["name"] == "fcf")["dynamics"]
fit = econ.ardl([row for _, row in history], [known.get(p) for p in periods], periods, dynamics)
drivers = econ.splice_drivers({"names": names, "drivers": history, "path": var_fit["paths"][0], "end": end})
pred = econ.predict_ardl(fit, {"history": filed, "drivers": drivers, "end": end})
assert pred["periods"] == [day["origin"], day["origin"] + 1]
assert all(math.isfinite(v) for v in pred["mean"])
```

## Move one fit across three languages

Use matching local builds from one Quant checkout. The steps below work
in a clean study directory outside that checkout. The files contain
synthetic observations. Treat fit files like the data themselves since
they can contain row-level residuals and fitted values.

### Set up the study

From the checkout root, use the workspace toolchain to build the artifacts.
Choose the wheel for the interpreter and platform you intend to run.
Use freshly built artifacts from the same revision: two development builds
with the same version can still have different JSON schemas.

```sh
mise install
mise run python-sync
mise run wheel-local
mise run wasm-pkg
mkdir -p target/npm
(cd finstack-quant-wasm && npm pack --ignore-scripts --pack-destination ../target/npm)
```

Create the study with `cargo new --bin study`. In `study`, install the
tarball with `npm install /absolute/path/to/finstack-quant-wasm-0.11.0.tgz`.
Add the following lines to the existing `[dependencies]` in `Cargo.toml`,
replacing the checkout path. The study uses the Rust crate directly.

```toml
finstack-quant-econ = { path = "/absolute/path/to/finstack-quant/finstack-quant/econ" }
serde_json = "1"
```

### 1. Fit in Python

Save as `fit.py` and run
`uv run --no-project --with /absolute/path/to/package.whl python fit.py`,
using the actual wheel filename from `target/wheels`. Each row of X is
an observation. The constant is added internally. In the equation
`y = a + b x + u`, a is the intercept, b is the slope and u is the error.
Here both variables are in levels. HC0 uses the squared residuals without
a sample-size correction. With five rows this is a transport check, and
the nominal confidence level carries little evidence about actual coverage.

```python
import json
from pathlib import Path

from finstack_quant import econ

spec = {"names": ["x"], "intercept": True, "covariance": "hc0", "level": 0.95}
fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
assert fit.names == ["intercept", "x"]
assert abs(fit.coefficients[1] - 1.3) < 1e-12
payload = fit.to_json()
assert not json.loads(econ.schema.validate("linear_fit.schema.json", payload))["has_errors"]
Path("fit.json").write_text(payload, encoding="utf-8")
```

### 2. Predict in Node using WASM

Save this as `forecast.mjs` and run `node forecast.mjs`. The bundled schema
lets the codec check the file locally. The flat array gives two rows
of one predictor in observation order. Neither target requires the
original training matrix.

```js
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import init, { econ } from 'finstack-quant-wasm';
import { createWireCodec } from 'finstack-quant-wasm/codec';

const wasm = import.meta.resolve('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm');
await init({ module_or_path: readFileSync(new URL(wasm)) });
const codec = name => createWireCodec(econ.schema.get(name + '.schema.json', 'bundled'));
const fit = codec('linear_fit').parse(readFileSync('fit.json', 'utf8'));
assert.throws(() => econ.predict(fit, [0, 2], ['wrong_column']));
const forecast = econ.predict(fit, [0, 2], ['x']);
assert.equal(forecast.level, 0.95);
assert.ok(Math.abs(forecast.mean[1] - 4.6) < 1e-12);
writeFileSync('prediction.json', codec('prediction').stringify(forecast));
```

### 3. Check the saved predictions in Rust

Replace `src/main.rs` with the following and run `cargo run` in the same
directory. The check recomputes both rows using the Python fit and compares
the second standard error with an [independent control](../tests/regression/linear.rs). With covariance matrix V in
intercept-first order, the variance at x = 2 is
`V₀₀ + 4 V₀₁ + 4 V₁₁ = 0.044 − 0.064 + 0.1064 = 0.0864`.

```rust
use finstack_quant_econ::{LinearFit, Prediction, predict};
use std::fs::read;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let fit: LinearFit = serde_json::from_slice(&read("fit.json")?)?;
    let saved: Prediction = serde_json::from_slice(&read("prediction.json")?)?;
    let replay = predict(&fit, &[0., 2.], &["x".into()])?;
    assert_eq!(saved.level, replay.level);
    for (actual, expected) in [
        (&saved.mean, &replay.mean),
        (&saved.std_errors, &replay.std_errors),
        (&saved.lower, &replay.lower),
        (&saved.upper, &replay.upper),
    ] {
        assert_eq!(actual.len(), 2);
        assert_eq!(expected.len(), 2);
        for (a, b) in actual.iter().zip(expected) {
            assert!((a - b).abs() < 1e-11);
        }
    }
    assert!((saved.std_errors[1] - 0.29393876913398137).abs() < 1e-12);
    println!("Fitted means at 0 and 2 = {:?}", saved.mean);
    Ok(())
}
```

Expect fitted means of 2 and 4.6 up to roundoff. The pointwise 95%
intervals describe the conditional means. A new observation also has its
own error. Keep the specification, source data and build versions with
the results when you need to refit. These two JSON records support replay
of this calculation and contain no data provenance or archive integrity
guarantee.

## Acquire a pinned input-output file

The [native example](io_fetch.rs) accepts one `IoCatalogueSpec` with empty
file bytes. Choose an edition from `io_catalogue` and supply an independently
verified digest, terms and direct HTTPS file URL. The example uses curl
with HTTPS-only redirects. Use a private cache outside the checkout. Never
include credentials in the URL. Retain the returned `manifest` as `cache`
in the next request. Rust verifies the original bytes even on reuse and
requires `replace` for a changed entry. Cached files use the digest as
their name. A failed digest check leaves the index and original file alone.

Here is an offline run with three synthetic bytes. The optional final
argument supplies local data on a cache miss. The second run reuses the
object by digest. Its request also carries the previous manifest so the
catalogue can detect a changed entry. Run from the workspace root.

```sh
work=$(mktemp -d)
printf abc > "$work/sample"
cat > "$work/request.json" <<'JSON'
{
  "provider": "exiobase_pxp", "release": "3.8.2", "year": 2015,
  "files": [{
    "name": "sample", "source": "offline demonstration",
    "licence": "original synthetic bytes", "bytes": [],
    "sha256": "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
  }],
  "cache": [], "replace": false
}
JSON
cargo run -q -p finstack-quant-econ --example io_fetch -- "$work/request.json" "$work/cache" "$work/sample" > "$work/result.json"
uv run --no-sync python - "$work" <<'PY'
import json
import sys
from pathlib import Path

root = Path(sys.argv[1])
request = json.loads((root / "request.json").read_text())
request["cache"] = json.loads((root / "result.json").read_text())["manifest"]
(root / "replay.json").write_text(json.dumps(request))
PY
cargo run -q -p finstack-quant-econ --example io_fetch -- "$work/replay.json" "$work/cache"
```

A transfer is limited to 1,000,000,000 bytes and 600 seconds. The
[provider catalogue](../tests/reference/providers.md) lists acquisition-only
EXIOBASE and GLORIA editions. Acquisition verifies bytes and provenance.
The three demonstration bytes above contain no accounting data.

## Inspect and import a table

Run [io_import](io_import.rs) with `REQUEST.json FILE_OR_DIRECTORY [--inspect]`.
Supply an `IoReadSpec` with empty `bytes` and the expected SHA-256 of the file
or outer ZIP. The second operand may be a verified object in the private cache.
Directory selection is for annual OECD CSV files. The [reader](../tests/reference/io_reader.md)
limits the original file to 128 MiB and applies separate decoding limits.

This [two-economy control](../tests/macro_econ/io_reader.rs) uses a generic
rectangle in USD. The first two columns record sales to producers A and B,
the last two sales to final users in A and B. Inspect signed flows and
discrepancies before accepting a table. Omit `--inspect` for the strict
accounting checks and the national view.

```sh
work=$(mktemp -d)
printf '20,5,70,5\n20,0,10,20\n' > "$work/table.csv"
cat > "$work/read.json" <<'JSON'
{
  "bytes": [],
  "sha256": "ef76a79f7d8ff3cd7f053a92ec0438e38f78a5a02e837e0e9846fa042b1d7c25",
  "format": "csv", "layout": "generic",
  "sectors": [{"region": "A", "industry": "s"}, {"region": "B", "industry": "s"}],
  "uses": [{"region": "A", "category": "f"}, {"region": "B", "category": "f"}],
  "metadata": {
    "region": "A+B", "year": 2020, "unit": "USD", "valuation": "basic",
    "source": "control", "final_demand_label": "f", "primary_input_label": "v"
  }
}
JSON
cargo run -q -p finstack-quant-econ --example io_import -- "$work/read.json" "$work/table.csv" --inspect
cargo run -q -p finstack-quant-econ --example io_import -- "$work/read.json" "$work/table.csv"
```

The strict result gives `national.final_demand` of `[75, 30]` in producer
order. Both purchase and sales rounding residuals are zero.
