# Draw the paths and tree behind a price

Use Node 24 or later with the built web package. From the repository root, run

```sh
mise run wasm-pkg
node finstack-quant-wasm/examples/render-pricing.mjs > /tmp/finstack-pricing.html
```

Open the local HTML file in a browser. The report is self-contained.

[pricing-capture.ts](pricing-capture.ts) uses the public TypeScript facade.
Reuse `trajectories(paths, 'spot', 'Spot (USD)')` with any captured dataset
that includes a spot coordinate. Each series ends at its last observation.
A series with a single observation appears as a point. The Heston histogram
uses all physical trajectories, while the American put uses a seeded display
sample of the pricing paths.

The revolver example joins dates and amounts from `paths.cashflowsTable()` to
one utilization path by ID. The plot shows model time at each contractual date.
For intermediate model states, use `paths.simulationTable()` and read model
years from its `time` column relative to `paths.as_of`. The two grids can
have different origins and step counts.

The lattice example joins the parent and child IDs from each edge to the
corresponding levels.

## Publish an Econ study

[publication.mjs](publication.mjs) uses the local WASM facade to select
responses to each shock in a two-equation VAR and to fit a paired
quantile study for a figure and coefficient report. Pipe its JSON into the
[offline publication example](../../finstack-quant/econ/tests/reference/publication.md)
to export interactive HTML and print figures with the shared Python renderer.
