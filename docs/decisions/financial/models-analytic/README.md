# Analytic model methodology inventory

All **28 decisions** are accepted. Each record separates the adopted method,
its implementation and the available numerical evidence. Observations from the
original audit describe the code reviewed on **2026-11-05** at
`7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Source inventory

The [coverage ledger](coverage.json) maps every Rust file in the source
locations below to its decision records. The **2026-12-30** inventory uses the
working tree based on `c1a87e4780e5e2a2ae58e50ec070fb30190ff1b3`. Its file
hashes identify the reviewed contents, including changes after that revision.
The ledger retains the original audit date and source revision separately.

| Source | Algorithm | Support | Test only | Total |
|---|---:|---:|---:|---:|
| [Closed forms](../../../../finstack-quant/models/src/closed_form/) | 14 | 3 | 6 | 23 |
| [Fourier](../../../../finstack-quant/models/src/fourier/) | 2 | 2 | 0 | 4 |
| [Volatility](../../../../finstack-quant/models/src/volatility/) | 21 | 4 | 7 | 32 |
| [Rates](../../../../finstack-quant/models/src/rates/) | 14 | 3 | 1 | 18 |
| [Normal adapters](../../../../finstack-quant/models/src/gaussian.rs) | 0 | 1 | 0 | 1 |
| **Total** | **51** | **13** | **14** | **78** |

Files with production algorithms and inline tests count once as algorithm
files. Support files include module exports and shared error constructors.
Integration tests, external fixtures, consumer crates and host bindings are
linked from the records where relevant and excluded from the source counts.

## Decision index

Follow a record for its contract, evidence and limitations. The source column
links to one implementation per record. The ledger includes shared helpers,
additional engines and separate test modules.

| Decision | Source | Current implementation |
|---|---|---|
| [MODELS-ANALYTIC-01 · Spot Black–Scholes](spot-vanilla-and-greeks.md) | [`vanilla.rs`](../../../../finstack-quant/models/src/closed_form/vanilla.rs) | Checked prices and native derivatives. The composite calculator reports whether Greeks are available. |
| [MODELS-ANALYTIC-02 · Forward options](forward-normal-shifted.md) | [`forward.rs`](../../../../finstack-quant/models/src/closed_form/forward.rs) | Undiscounted unit premiums and matching native sensitivities under Black, shifted Black and normal conventions. |
| [MODELS-ANALYTIC-03 · Volatility inversion](implied-volatility-solvers.md) | [`implied_vol.rs`](../../../../finstack-quant/models/src/closed_form/implied_vol.rs) | Explicit model, annual volatility bracket and solver controls with final premium replay. |
| [MODELS-ANALYTIC-04 · Discrete Asians](asian-moments.md) | [`asian.rs`](../../../../finstack-quant/models/src/closed_form/asian.rs) | Prepared historical and future fixings, exact geometric law and future-only arithmetic moment match. |
| [MODELS-ANALYTIC-05 · Continuous barriers](barriers-and-rebates.md) | [`pricing.rs`](../../../../finstack-quant/models/src/closed_form/barrier/pricing.rs) | Inclusive first passage, direct terminal premium and separately timed rebate cash. |
| [MODELS-ANALYTIC-06 · Lookbacks](lookback-extrema.md) | [`lookback.rs`](../../../../finstack-quant/models/src/closed_form/lookback.rs) | Checked observed extrema and carry limits for fixed and floating strikes. |
| [MODELS-ANALYTIC-07 · Quanto options](quanto-drift.md) | [`quanto.rs`](../../../../finstack-quant/models/src/closed_form/quanto.rs) | Oriented FX covariance, foreign carry and domestic payment discount. |
| [MODELS-ANALYTIC-08 · Heston law](heston-characteristic-function.md) | [`heston.rs`](../../../../finstack-quant/models/src/volatility/heston.rs) | Checked parameters, inclusive Feller diagnostic and affine logarithms on the cash and share contours. |
| [MODELS-ANALYTIC-09 · Heston integration](heston-fourier-integration.md) | [`fourier_prices.rs`](../../../../finstack-quant/models/src/closed_form/heston/fourier_prices.rs) | Analytic cutoff, bounded panel refinement, deterministic variance and final time-value checks. |
| [MODELS-ANALYTIC-10 · COS inversion](cos-inversion.md) | [`cos.rs`](../../../../finstack-quant/models/src/fourier/cos.rs) | Bounded payoffs and independent window and series searches with explicit work limits. |
| [MODELS-ANALYTIC-11 · Jump laws](jump-characteristic-laws.md) | [`law.rs`](../../../../finstack-quant/models/src/fourier/law.rs) | Forward-normalized Black, compensated Merton and variance-gamma laws with checked moment domains. |
| [MODELS-ANALYTIC-12 · Rough Heston](rough-heston-riccati.md) | [`rough_heston.rs`](../../../../finstack-quant/models/src/volatility/rough_heston.rs) | Implicit fractional Riccati roots, Lewis tail bound and separate time and frequency refinements. |
| [MODELS-ANALYTIC-13 · SABR quotes](sabr-expansions.md) | [`expansion.rs`](../../../../finstack-quant/models/src/volatility/sabr/expansion.rs) | Exact CEV distance, Hagan time correction and explicit normal, Black or shifted quote convention. |
| [MODELS-ANALYTIC-14 · SABR fit](sabr-calibration.md) | [`calibrator.rs`](../../../../finstack-quant/models/src/volatility/sabr/calibration/calibrator.rs) | Nine ordered starts, explicit displacement and solver controls, observed-ATM pin when requested and native quote replay. |
| [MODELS-ANALYTIC-15 · SABR smile](sabr-smile-repair.md) | [`smile.rs`](../../../../finstack-quant/models/src/volatility/sabr/smile.rs) | ATM proxy delta inversion and down-only premium repair with final grid and move checks. |
| [MODELS-ANALYTIC-16 · Surface and cube lookup](volatility-source-interpolation.md) | [`source.rs`](../../../../finstack-quant/models/src/volatility/source.rs) | Explicit support policy, checked SABR cube rows, traceable slice sampling and comparable quote moves. |
| [MODELS-ANALYTIC-17 · FX delta smiles](fx-delta-smiles.md) | [`fx.rs`](../../../../finstack-quant/models/src/volatility/fx.rs) | Labelled wings, delivery forwards, strict expiry support and exact union of represented pillars. |
| [MODELS-ANALYTIC-18 · Raw SVI](svi-fit-and-density.md) | [`svi.rs`](../../../../finstack-quant/models/src/volatility/svi.rs) | Shape bounds, one supplied fit seed, native quote replay and required sampled density check. |
| [MODELS-ANALYTIC-19 · Dupire local volatility](dupire-local-volatility.md) | [`dupire.rs`](../../../../finstack-quant/models/src/volatility/dupire.rs) | Matched-moneyness time slopes and nonuniform strike stencils. Pointwise extraction is separate from normalized-call calibration. |
| [MODELS-ANALYTIC-20 · Surface diagnostics](surface-arbitrage-diagnostics.md) | [`engine.rs`](../../../../finstack-quant/models/src/volatility/arbitrage/engine.rs) | Sampled call bounds, calendar overlap and separate coverage of Dupire density and time slope. |
| [MODELS-ANALYTIC-21 · Variance replication](variance-replication.md) | [`variance_replication.rs`](../../../../finstack-quant/models/src/volatility/variance_replication.rs) | Forward-split Black strip, mesh comparison and explicit finite or flat-Black wings under the December amendment. |
| [MODELS-ANALYTIC-22 · ATM conversion](atm-volatility-conversion.md) | [`convert.rs`](../../../../finstack-quant/models/src/volatility/convert.rs) | Analytic price-equivalent inversion across conventions and absolute and relative replay checks. |
| [MODELS-ANALYTIC-23 · Hull–White kernels](hull-white-analytic-kernels.md) | [`hull_white.rs`](../../../../finstack-quant/models/src/rates/hull_white.rs) | Scheduled variance, affine bonds, rate options, term and continuous payment corrections. |
| [MODELS-ANALYTIC-24 · Clocks and projection](rate-clock-and-projection.md) | [`curve.rs`](../../../../finstack-quant/models/src/rates/hw1f/curve.rs) | Rebased curve clock, fitted shift, conditional bond ratios, gross basis and known fixings. |
| [MODELS-ANALYTIC-25 · Hull–White paths](hw1f-monte-carlo-discounting.md) | [`fitted.rs`](../../../../finstack-quant/models/src/rates/hw1f/fitted.rs) | Joint Gaussian state and integrated rate, log-bank discounting and uncertainty across independent stream groups. |
| [MODELS-ANALYTIC-26 · Issuer exercise](hw1f-issuer-lsmc.md) | [`lsmc.rs`](../../../../finstack-quant/models/src/rates/hw1f/lsmc.rs) | Dated branch cash, checked continuation regression and independent pricing of the frozen policy. |
| [MODELS-ANALYTIC-27 · Diebold–Li](diebold-li-var.md) | [`diebold_li.rs`](../../../../finstack-quant/models/src/rates/dtsm/diebold_li.rs) | Explicit cadence, factor extraction, stationary VAR dynamics and conditional marginal intervals. |
| [MODELS-ANALYTIC-28 · Yield PCA](yield-pca.md) | [`pca.rs`](../../../../finstack-quant/models/src/rates/dtsm/pca.rs) | Centered change SVD, retained numerical rank, fitted reconstruction and standardized shocks. |

## Evidence boundaries

The [Rust golden runner](../../../../goldens/rust/tests/models/volatility.rs)
and [reference generator](../../../../goldens/data/models/gen_vol_golden.py)
identify independent comparisons for selected scalar cases. An inverse round
trip or a fit replay establishes consistency with its own model. Neither
establishes market accuracy. Only checks with execution results in the records
or shared verification report should be treated as run.

- **01–07 and 22.** Native kernel evidence leaves dated settlement, reporting
  units and complete host and product paths to be verified at their callers.
- **08–12.** Selected transform and price references leave extreme phase and
  branch behavior, uniform floating-point error bounds and full dated risk
  qualification open.
- **13–21.** Repair, density and arbitrage results cover the stated sample and
  support. Interpolation, full market calibration, simulation consumers and
  host replay require their own evidence.
- **23–28.** Scalar, Gaussian and statistical references cover the stated laws.
  End-to-end product pricing and risk, exercise-policy quality, restored model
  behavior and host qualification need separate checks.

Product selection is covered by [ADR 0027](../valuations-equity-and-composition/0027-vanilla-option-model-selection.md),
[ADR 0028](../valuations-bonds/0028-callable-bond-model-selection.md) and
[ADR 0029](../valuations-rates/0029-rate-option-exercise-and-volatility.md).
