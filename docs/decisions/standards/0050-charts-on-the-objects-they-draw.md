# ADR 0050: Charts belong to the object they draw

**Status:** Accepted

**Decision date:** 2026-12-27

**Category:** Code standards

## Decision

A Python chart that draws one engine object is reached from that object as
`obj.plot`. A chart of several objects, a plain dictionary or a generic table
is a function in `finstack_quant.reporting.plots`. Each input has one route, so
no chart is offered both ways.

- `obj.plot` returns a helper that lists only the charts the object can draw.
- `obj.plot(...)` draws the main chart: the one that answers "show me this
  object". A class with no such chart has named charts only, and calling its
  helper raises `TypeError`.
- `obj.plot.<name>(...)` draws the others.
- Every chart draws into one Matplotlib axes, accepts `ax=` and returns it.

## Names

1. The main chart is the call itself and has no second name.
2. A name leaves out what the object already says: `payoffs`, not
   `path_payoffs`, on a set of paths.
3. A chart that moves otherwise keeps its name.
4. A helper method takes only the options that apply to its class.

## Boundaries

- **Rust stays free of charts.** The binding's getter only looks up the helper
  class. Helpers read engine results and calculate nothing
  ([ADR 0001](../architecture/0001-rust-owned-financial-behavior.md)).
- **Matplotlib stays optional.** Reading `obj.plot` does not import it. Drawing
  does.
- **Python only.** `plot` is excluded from Python/WASM parity by one rule, like
  the pandas and Arrow exports. A chart is presentation, so this hides no
  missing calculation
  ([ADR 0005](0005-python-wasm-parity.md)).
- **Econometrics results** with charts now have typed owners. A single
  regression uses `fit.plot()`. A labelled comparison uses `plots.coefficients`.

## Rationale and alternatives

A reader who holds a curve or a result finds its charts by tab completion,
instead of choosing among some 190 functions that mostly do not apply to it.

- **Functions only:** one import and one place to look, but the reader must
  know the chart's name first, and an unsuitable object fails only when drawn.
- **`obj.plot_<name>()` methods on the engine class:** no helper class, but
  every chart name sits among the financial methods of the class.
- **Both routes:** keeps old code working, but doubles the public surface and
  the documentation ([ADR 0035](0035-deliberate-public-api.md)).

## Verification criteria

- Each helper class belongs to exactly one engine class, whose stub and runtime
  documentation name it.
- Reading `obj.plot` leaves Matplotlib unloaded.
- The documentation checks treat the main chart as a public method.
- A full run of the example notebooks draws every public chart.

## References

- [Parity ledger](../../../finstack-quant-py/parity_contract.toml):
  `python_rule_excluded_members`.
- [Helper classes](../../../finstack-quant-py/finstack_quant/reporting/accessors.py).
