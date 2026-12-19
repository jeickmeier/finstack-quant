# finstack-quant-calibration

Quote ingestion, market construction, calibration execution, explicit model
fitting, and cached quote-space recalibration for `finstack-quant`.

Shared calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

The dependency direction is one-way:

```text
calibration -> valuations-core + valuations-rates + valuations-credit -> core/models/cashflows
```

`finstack-quant-valuations-core` owns the object-safe recalibration contract
and the pricing framework; the rates and credit family crates own the
instruments this crate builds from quotes (deposits, FRAs, futures, swaps,
swaptions, inflation swaps, CDS, tranches). This crate implements the
recalibration contract with `CachedRecalibrationProvider`; no valuations
crate depends on it. The umbrella `finstack-quant-valuations` is a
dev-dependency only (its tests round-trip `InstrumentJson` envelopes), so a
structured-credit, equity, FX or exotics edit never rebuilds calibration.

Public modules:

- `api`: calibration envelopes, engine configuration, reports, and validation.
- `quotes`: raw market quote contracts.
- `recalibration`: cached implementations of the valuations replay port.
- `hull_white`: explicit Hull-White parameter calibration.
- `validation`: curve/surface validators and validation policy types.
- `schema`: published schema registry.

The crate root exports `calibrate_bermudan_lmm_base_vol`.
Its implementation module and methodology-version constants are private.

Quote-to-instrument construction lives in crate-private `build/`.

Host APIs live at `finstack_quant.calibration` in Python and `calibration` in
the WASM facade. There are no compatibility exports under valuations.

Calibration acceptance uses the caller's configured tolerance and parameter
bounds. Parametric NS/NSS fits use the discount-curve tolerance in PV per unit
notional; an approximate least-squares fit needs an explicitly appropriate
tolerance. Distressed CDS quotes do not widen hazard bounds or tolerances.
Strict quote replay rejects failed fits before returning curves to risk callers.

Parametric calibration fits a single discount curve identified by `curve_id`;
the unsupported separate `discount_curve_id` option has been removed. Hull–White swaption steps
accept ATM quotes only: strikes must match the contractual forward within
`1e-8` in decimal rate units (0.0001 bp).

A joint Hull–White mean-reversion and volatility fit requires two independent
quote sensitivities at the fitted parameters. A cap/floor fit stores one
`cap_floor_hw1f_models` entry per discount curve, projection curve and
contractual index. A new fit replaces the entire entry, including its valuation
date and scalar or piecewise volatility. Set a cap/floor instrument's
`index_id` explicitly when the projection curve has a different identifier.
Piecewise breakpoints are ACT/365F model times from the stored fit date.

Bermudan LMM loading calibration uses a two-dimensional observed Black surface
with an absolute-strike axis and a dated expiry clock anchored on the valuation
date. The first future exercise and its ATM swap rate must lie on or inside
the source grid. The calibration preserves the quote's total variance when
the source and model year fractions differ.

SABR/SVI reports contain signed residuals keyed by original quote IDs, evaluated
through the published surface interpolation. Target grids must cover the dated
input quotes and meet the configured fit tolerance. Surface expiries use ACT/365F;
equity discounting and dividend PVs use each curve's day count and are normalized
to the surface base date.
