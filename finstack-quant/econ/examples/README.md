# Choose a model and reuse a fit

Start with the quantity you want to estimate. The
[scope table](../README.md#implemented-scope) lists the limits for each method.

| Research question | Starting point | What the data need to support |
| --- | --- | --- |
| What is the fitted mean at a new value of x? | `linear` and `predict` | A full-rank design and observations left to estimate noise. New columns must have the original order and units. |
| What is the probability of a binary event? | [`logit` and `predict_logit`](../README.md#estimate-an-event-probability) | A common outcome horizon and both classes in training. Keep held-out outcomes separate for `evaluate_events`. |
| How do changes within a unit relate to its outcome? | `fixed_effects` | Within-unit variation after the selected effects have been removed. |
| What if the treatment responds to the same shocks as the outcome? | `iv` or `panel_iv` and `anderson_rubin` | A relevant excluded instrument with a defensible exclusion restriction. |
| What changed after groups adopted a policy at different dates? | `did` | Balanced histories, never-treated comparisons, parallel untreated trends and no anticipation. |
| Is there a jump at an eligibility threshold? | `rd` | Continuity at the cutoff and enough distinct scores in both windows. Supply receipt for a fuzzy design. |
| What can I forecast from the releases available today? | [Vintage forecast](vintage_forecast.rs) | Use the observations available by the forecast date. Compare ARIMA, VAR and a fixed Kalman system under the same information set. |
| How does a quarterly borrower forecast compare with management guidance? | [Quarterly borrower](quarterly_borrower.rs) | Supply a fiscal calendar, dated filings, indicators and guidance. Keep each decision frozen when actuals change. |

See the [policy studies](policy_studies.rs) for three causal examples.
The [comparison notes](../tests/golden/julia/README.md) explain which
settings to align before comparing to a Julia result.

## Rebuild a borrower quantile sample

Run this Python snippet from the checkout root after building the Python
extension. It reconstructs Juniper's historical predictors, training labels
and current row from the saved direct fit. A missing release raises a
`KeyError` naming the ID. Keep the original archive, including superseded
versions that no longer appear in the current snapshot.

```python
import json
from pathlib import Path

from finstack_quant import econ

spec = json.loads(Path("finstack-quant/econ/examples/quarterly_borrower.json").read_text())
day = next(d for d in spec["decisions"] if d["id"] == "2025-09-30")
spec.update(decisions=[dict(day, horizons=[1])], models=["quantile"],
            targets=[t for t in spec["targets"] if t["name"] == "fcf"],
            scenarios=[], simulation=None, combinations=[])
fit = econ.forecast(spec)["decisions"][0]["fits"][0]
evidence = fit["evidence"]
assert evidence["kind"] == "direct"
direct = evidence["lineage"]
archive = {r["id"]: r["value"] for r in spec["releases"]}
values = [archive[key] for key in direct["release_ids"]]
x = [[values[i] for i in row] for row in direct["features"]]
y = [values[i] for i in direct["labels"]]
current = [values[i] for i in direct["current"]]
assert len(x) == len(y) == fit["observations"]
assert len(current) == len(evidence["terms"]) - 1  # The intercept is implicit.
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
assert fit["names"] == ["intercept", "x"]
assert abs(fit["coefficients"][1] - 1.3) < 1e-12
payload = json.dumps(fit, allow_nan=False)
assert json.loads(econ.schema.validate("linear_fit.schema.json", payload)) == []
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
directory. The check recomputes both rows using the Python fit. It also
tests the second variance independently. With covariance matrix V in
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
    assert!((saved.std_errors[1].powi(2) - 0.0864).abs() < 1e-12);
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
