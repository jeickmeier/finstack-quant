# Offline publication of Econ responses

The [study](../../examples/publication.json) supplies one fixed two-equation VAR and
a second, explicitly tabulated uncertainty example. Every producer calls its public
`shocks` and `exhibit` APIs. Rust selects and orders the estimates. The Python
consumer uses `ExhibitFit.plot()` and the optional Matplotlib renderer for the
complete figure. The example owns the files, HTML and browser controls.

## Python plotting

The [replication notebook](../../../../finstack-quant-py/examples/notebooks/08_econometrics/quantitative_researchers/replication.ipynb)
composes the coefficient, prediction, fitted and residual charts on one
Matplotlib figure. Each report chart returns the axes it draws on. Supply
`ax=` to use an existing panel and `equation=` to select an outcome. The
[chart index](../../../../finstack-quant-py/finstack_quant/reporting/README.md#chart-index)
also links direct views for panel estimation, instruments, forecast errors
and dated signal premia.

For grouped exhibits, `fit.plot()` returns the full figure.
`fit.plot.panel(0, kind="bar", ax=ax)` draws just the first panel. Select
a label instead of an index to keep the selection stable when reordering.
Line, step, scatter and grouped bar charts accept stored intervals. A
heatmap requires matching coordinates and no bands. Its color scale
retains the measurement unit and marks gaps separately.

## Reproduce from the workspace root

Use the development Python environment with the plots extra. Build the Python
extension once and the web package before the Node example. No server, font
download, Julia process or browser automation service is needed.

```sh
mise run python-build
mise run wasm-pkg

consumer=finstack-quant-py/examples/scripts/publication.py
uv run --no-sync python "$consumer" --output target/econ-publication/python

cargo run --offline --quiet -p finstack-quant-econ --example publication |
  uv run --no-sync python "$consumer" --stdin --output target/econ-publication/rust

node finstack-quant-wasm/examples/publication.mjs |
  uv run --no-sync python "$consumer" --stdin --output target/econ-publication/node

mise run python-test-file -- finstack-quant-py/tests/test_plots_exhibit.py
```

The [Rust producer](../../examples/publication.rs) and
[Node producer](../../../../finstack-quant-wasm/examples/publication.mjs)
emit complete serialized exhibits. The
[Python consumer](../../../../finstack-quant-py/examples/scripts/publication.py)
rehydrates each through `ExhibitFit.from_json`, including its native validation.
These command lines use the same renderer for all three hosts. Rust and Node
need the Python environment for the rendering step.

| File in each output directory | What to inspect |
| --- | --- |
| `responses.pdf` | Two panels in model order, a shared horizontal and vertical scale, a closed frame, text and vector lines on an 11 × 5 inch page. |
| `single.svg` | Prices responding to a prices shock on an open frame, 6 × 4 inches on pale blue. |
| `intervals.svg` | Dark theme, annotations and searchable labels with literal angle brackets and ampersands. The second panel has a gap at quarter 2. |
| `intervals.png` | The same 10 × 5 inch page at 180 dpi, or 1800 × 900 pixels. |
| `differences.png` | The group contrast at two quantiles with percentile endpoints from resampling whole pairs. |
| `index.html` | Nine response and shock combinations, a signed interval example and the group contrasts with a model report. |

Open each local `index.html` in a browser supporting CSS `:has()` with the
network disabled. Select **prices** under Response and **output** under Shock.
Only the prices panel should remain, with responses 1, 0.5 and 0.25. Return both
selectors to **All** and expand the interval study. Each image is an embedded SVG.
The page denies network requests through its content security policy and runs
without JavaScript. Text labels are escaped for HTML and never inserted into CSS
selectors. The charts use the locally available IBM Plex Sans or DejaVu Sans.

## Controls and scope

The first series in the output panel is 2, 1 and 0.5 from impact to quarter
two. The fixed system, order and reference coordinates are those in the
[Stage 9.6 controls](../shocks.rs). The separate synthetic example directly
supplies the negative estimates, gap and 90% confidence endpoints. It makes
no inference claim about the VAR. The
[publication tests](../../../../finstack-quant-py/tests/test_plots_exhibit.py)
inspect the coordinates, broken ribbons, vertical bars, source order after
selection, annotation anchor, clipping, vector labels, raster size, resolution
and embedded assets. Both estimates and bands preserve their original units.
The plot helper pads display limits for markers and leaves native ranges intact.

Each producer estimates the same [paired quantile study](2026-12-30-shared.md#quantile-bootstrap-table-reference)
once. Both the report and the figure use that fit. Open **Group differences
across conditional quantiles** to see estimates of 3 and 12 USD at the
lower and upper quartiles. The 90% percentile limits are [2, 12] and
[3.45, 15]. These describe sampling uncertainty in the contrasts.
The five pairs and 24 bootstrap draws illustrate the interface and
provide a small reproducible control. They cannot establish coverage.

See the [model and view inventory](exhibits.md) for typed adapters and
explicit series. The plotting example illustrates lines and intervals. It
does not replicate Julia's full set of chart geometries or interactive tools.
Matplotlib uses its own layout and font metrics under the
[Matplotlib license](https://matplotlib.org/stable/project/license.html).
Figure size uses inches, raster density uses dpi, and interval styles are
`band`, `dashed`, `band_dashed` and `whisker`. The host chooses the output
path and calls Matplotlib's `savefig`. Browser selection switches between
prepared figures without submitting a model or recomputing uncertainty.
Quant neither bundles the Julia renderer nor promises identical pixels,
embedded fonts in SVG, Julia notebook fragments or a system-browser launcher.
