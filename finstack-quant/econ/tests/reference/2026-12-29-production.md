# Production network studies · 29 December 2026

The [inventory](INVENTORY.md) links 23 Stage 11 rows to examples. These
cases cover specific conventions and inputs. The [provider studies](providers.md) separate annual file checks
from full-size layout checks with synthetic flows.

| Stage | Evidence and scope |
| --- | --- |
| 11.1 | [National accounts](national.md) distinguish demand impacts, three price and value responses, two concentration denominators and explicit household closure. |
| 11.2 | [Margin and switching controls](national.md#balancing-and-change-attribution) cover signed flows, tiny feasible bridges, infeasible support and isolated destination changes. |
| 11.3 | [Regions](regional.md), [physical accounts](footprint.md) and [sparse solves](sparse_io.md) cover aggregation, extraction, intensity decomposition, demand and transpose responses. |
| 11.4 | [Value chains](value_chain.md) reconcile nine terms with exports, including returning value, double counting and absent shares for a closed economy. |
| 11.5 | [File controls](io_reader.md) cover text, ZIP and workbooks. [Release controls](providers.md) cover OECD and WIOD layouts, signed flows, annual data and pinned file identities. |
| 11.6 | [Nonlinear equilibrium](network_equilibrium.md) compares the two price methods with a separate R solve of the joint price and wage system. |
| 11.7 | [Incidence](incidence.md) covers local derivatives, exact shock curves, distortion losses, efficient output and a wide directional example. |

## From sales to real output

The [Rust study](../macro_econ/accounts.rs), [Python cases](../../../../finstack-quant-py/tests/test_econ_io.py)
and [shared browser and Node cases](../../../../finstack-quant-wasm/tests/facade/econ_io.mjs)
start with the same ASCII CSV. Each line ends in LF, including the last.
SHA-256 is `ef76a79f7d8ff3cd7f053a92ec0438e38f78a5a02e837e0e9846fa042b1d7c25`.

```csv
20,5,70,5
20,0,10,20
```

The [notebook](../../../../finstack-quant-py/examples/notebooks/08_econometrics/risk_analysts/production_networks.ipynb)
labels A's goods and B's services in millions of CAD at basic prices.
The first two columns are intermediate purchases. The last two columns
are household demand in A and B. Each host supplies its own labels and
currency metadata. The reader performs no currency conversion.

- Sales are 100 and 50. Primary income is 60 and 45. A sells 5 in
  intermediates and 5 in final goods to B. B sells 20 and 10 to A.
- A household order of 7.8 in A raises sector output by 10 and 2.
  At 0.1 and 0.2 tonnes per monetary unit, the order adds 1.4 tonnes.
  Direct household emissions stay at one tonne in each region. The
  original consumption footprint is 22 tonnes.
- Return to the original accounts before changing productivity. Under
  perfect competition with one fixed factor and unit elasticities,
  nominal GDP remains 105 and the cost and sales weights are 100/105 and
  50/105. In this case the log GDP response is linear and the efficient
  output gap is zero.

The following offline calculation in R 4.6.1 produced the targets shared
by Rust, Python, Node and the browser for a 10 percent productivity gain
in A alone. With fixed shares the transposed technical system gives log
price reductions. The base factor price is one.

```r
options(digits = 17)
A <- matrix(c(0.2, 0.2, 0.1, 0), 2)
growth <- log(1.1) * 100 / 105
print(c(growth, 105 * exp(growth), exp(-solve(t(diag(2) - A), c(log(1.1), 0)))))
```

Log GDP growth is 0.09077159981364279. Real GDP is 114.97698178886147
and relative prices are 0.8849779600251736 and 0.9878550981110708.
All four hosts check the real GDP level within 1e−8 and both prices,
exact and linear log growth and the zero output gap within 1e−10.
The [Python example](network_equilibrium.md#independent-controls)
also covers a log gain of 0.078 in A. A second WASM scenario multiplies
each producer's primary cost share by log(1.1) for its own log gain.
Both prices then fall to 1/1.1 and real GDP rises to 115.5.
The Python replay checks the very same WASM requests field by field.

## Reproduction and limits

Run from the repository root with matching native and WASM builds.
The [30 December manifest](2026-12-30-stages11-12.sha256) identifies
the Stage 11 and 12 test inputs, comparison scripts and host cases.
Annual data pins are recorded in the individual source studies.

```sh
shasum -a 256 -c finstack-quant/econ/tests/reference/2026-12-30-stages11-12.sha256
mise run rust-test-crate -- finstack-quant-econ
mise run econ-julia-test --stage 11
mise run econ-r-test --stage 11
mise run python-test-file -- finstack-quant-py/tests/test_econ_io.py
node --test finstack-quant-wasm/tests/facade/econ*.test.mjs
node finstack-quant-wasm/tests/facade/econ_export.mjs --full | uv run --no-sync python finstack-quant/econ/tests/reference/host_check.py
```

The [pinned Julia run](../../../../goldens/data/econ/julia/io.md) passed 180 comparisons with maximum
absolute error 1.284e−13. The [browser page](../../../../finstack-quant-wasm/tests/browser/econ.html)
uses the same public facade and requests the three binary fixtures over
HTTP. See the [serving instructions](../../../../finstack-quant-wasm/tests/README.md).

Applications supply the original files and keep their own byte cache.
The catalogue verifies digests and returns an updated manifest. No
provider archive is redistributed. The [OECD scale check](official_io.md)
uses indexed CSV records for the [2020 table](oecd_2020.md).
Sparse selected-column solves accept sparse coefficients directly.
They do not increase file or dense-model limits.

## Host and resource checks

On 30 December the Econ Node suite passed 294 tests. The unbundled Chrome
page passed 174 facade cases and its ZIP, XLSX and XLS studies. The timed
facade section took 468.0 ms on replay and linear-memory capacity grew from
13,893,632 to 17,760,256 bytes. One worker and two concurrent workers
returned identical vintage results. This measures the shared suite,
excluding startup and worker execution. See the [native measurements](sparse_io.md#native-replay--29-december-2026)
for the sparse benchmarks and the [file controls](io_reader.md) for WASM sizes.

The [pymrio study](footprint.md#independent-package-replay--29-december-2026)
checks bilateral flows and embodied emissions independently. The
[native acquisition example](../../examples/README.md#acquire-a-pinned-input-output-file)
uses the same catalogue with offline input or an HTTPS source. The
[annual reader](../../examples/io_import.rs) accepts a directory or
an explicitly selected document.

The [full Python replay](host_check.py) matched 2,147 calls across 239
operations. The maximum absolute difference across the entire Econ suite
was 6.70552e−8 under the existing scale-aware tolerance. The 71 Stage 11
calls across 12 operations had zero maximum numeric difference. This
checks agreement across bindings sharing the Rust engine. Independent
numerical evidence comes from the hand tables and external studies.

The [Stage 12 rebuild](2026-12-30-structural.md#host-checks) repeated the
same 71 comparisons with zero maximum discrepancy. Counts include valid
calls with repeated calibrations. Host-specific invalid inputs are checked
separately because JSON cannot preserve all such values.

| Milestone | Replayed operations and counts |
| --- | --- |
| 11.1 | `leontief` 6 |
| 11.2 | `balance` 3, `decompose` 3 |
| 11.3 | `regional` 9, `footprint` 5, `sparse_io` 5 |
| 11.4 | `value_chain` 3 |
| 11.5 | `io_catalogue` 2, `inspect_io` 2, `read_io` 12 |
| 11.6 | `network_equilibrium` 10 |
| 11.7 | `incidence` 11 |

The native examples passed the offline acquisition, byte-cache replay,
wrong digest, annual selection, duplicate year and explicit file checks.
The directory and explicit file gave identical JSON with output 5 and
value added 3. The [WIOD replay](wiod.md) inspected every annual workbook from 1995 to 2011.
