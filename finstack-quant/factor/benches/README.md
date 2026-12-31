# Factor-model benchmarks

Three Criterion targets and a `memory` target for `finstack-quant-factor`,
registered in [`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate
sets `autobenches = false`, so a new file here is inert until it is added as a
`[[bench]]` target.

| Target | Measures | Sizes |
| --- | --- | --- |
| `factor_model` | Single covariance lookups and matcher calls; the change between two decompositions; restoring and reading a calibrated model | 50 factors, 200 matcher issuers, books of 25, 100 and 500 issuers |
| `factor_model_scale` | Growth of construction, batch lookups, matching, calibration, level decomposition and the sensitivity matrix | See below |
| `credit_factor_calibration` | Calibration paths that an ordinary book does not take, and streams of four requests | 25, 100 and 500 issuers |

```sh
mise run rust-bench-crate -- finstack-quant-factor factor_model_scale
```

Every input is built in the bench. The results are checked in the crate's tests
and in [`goldens/`](../../../goldens/README.md).

## `factor_model`

| Group | Measures |
| --- | --- |
| `covariance_lookups` | One variance, covariance or correlation by factor id |
| `mapping_table_matcher` | 50 rules: first rule, last rule and no match |
| `hierarchical_matcher` | Three tree shapes, on a tag that matches and one that falls back |
| `cascade_matcher` | Two mapping tables in a row: first stage, second stage and no match |
| `credit_hierarchical_matcher` | One credit dependency in a 200-issuer configuration |
| `credit_decomposition` | The factor and issuer changes between two dates |
| `credit_validate` | Restoring a model with its full check, and asking a checked model again |
| `credit_lifecycle` | Serializing a model, first and repeated reads of a new and a restored one, and reads after an edit |
| `credit_readers` | Four threads that read one model, checked before or checked again |

The matchers scan their rules in order. If `hit_last` moves away from
`hit_first` faster than the rule count grows, the scan gained a cost per rule.

## `factor_model_scale`

| Group | Sizes |
| --- | --- |
| `scaling_covariance_construction` | 20, 50, 100 and 200 factors, with the symmetry and definiteness checks |
| `scaling_covariance_batch_lookups` | 20, 50 and 100 factors: every variance, every pair |
| `scaling_mapping_table` | 50, 200 and 500 rules |
| `scaling_credit_matcher` | 50, 200 and 1,000 issuers |
| `scaling_calibration` | 25, 100 and 500 issuers over 36 months, by covariance, weighting, volatility and beta choice. The diagonal case also runs 100 issuers over 24 and 60 months |
| `scaling_calibration_json` | The same books, from a JSON request |
| `scaling_decompose_levels` | The same books |
| `scaling_sensitivity_matrix` | 100 by 10, 1,000 by 50 and 5,000 by 50 positions by factors |

A credit id gives issuers, months and hierarchy levels, as in `500x36x3`. Read
the time per element across sizes. Flat is linear, and rising means a
super-linear term.

## `credit_factor_calibration`

| Case | Path |
| --- | --- |
| `repeated_buckets` | One region per rating, so the second level needs exact totals |
| `dominant_dts` | One issuer outweighs all others, so its peers need an exact leave-one-out total |
| `sparse_peers` | One issuer takes its residual volatility from two peers |
| `missing_dates` | A panel with a gap is rejected |
| `stream_primary`, `stream_holdout` | Four requests in a row, one of them rejected |

## Memory

The `memory` target reports the peak heap bytes and the number of allocations of
one call, for the largest size of five `factor_model_scale` groups. Each line
has the id of the timed case.

```sh
mise run rust-bench-memory -- finstack-quant-factor
```

| Case | Measured call |
| --- | --- |
| `scaling_covariance_construction/200` | `FactorCovarianceMatrix::new` with its checks, 200 factors |
| `scaling_calibration/full_sample_globally_off/500x36x3` | `calibrate`, 500 issuers over 36 months |
| `scaling_calibration_json/500x36x3` | The same book, decoded from JSON first |
| `scaling_decompose_levels/500x36x3` | `decompose_levels` on a checked model |
| `scaling_sensitivity_matrix/zeros/5000x50` | `SensitivityMatrix::zeros` and its ids, 5,000 positions by 50 factors |

The first two cases take ownership of their input, so its memory is not counted.

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-factor > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-factor > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.

## Fixtures

| File | Contents |
| --- | --- |
| [`support/credit_book.rs`](support/credit_book.rs) | Seeded monthly spreads that move by a common factor, a rating, a region, a sector and issuer noise, and the base calibration |
| [`support/covariance.rs`](support/covariance.rs) | Factor ids and a positive definite covariance |
| [`support/sensitivity.rs`](support/sensitivity.rs) | A zero sensitivity matrix |
| [`support/fixtures.rs`](support/fixtures.rs) | Matcher rules, dependencies and attributes |
| [`support/credit_lifecycle.rs`](support/credit_lifecycle.rs) | The `credit_lifecycle` and `credit_readers` groups |
| [`support/bench_utils.rs`](support/bench_utils.rs) | `bench_iter`, a short form of `bench_function` |

## Adding a case

- Give a new matcher the same three cases as the others: first match, last match
  and no match.
- Build matchers, matrices and models outside `b.iter`.
- Give a case whose work depends on size at least three sizes, each one a desk
  would meet.

Benches are measurements, not gates. No gate stage compiles them, so lint them
after a change:

```sh
mise run rust-lint-crate -- finstack-quant-factor --benches
```
