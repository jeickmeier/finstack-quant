# finstack-quant-econ benchmarks

One Criterion target, `econ`, and one heap target, `memory`, registered in
[`../Cargo.toml`](../Cargo.toml) with `harness = false`. The crate sets
`autobenches = false`, so a new file here is inert until it is added as a
`[[bench]]` target.

```sh
mise run rust-bench-crate -- finstack-quant-econ econ
mise run rust-bench-crate -- finstack-quant-econ econ --filter '^sparse_io/'
```

[`econ.rs`](econ.rs) holds the panel, bootstrap and factor cases. Each file in
`econ/` holds one other group of cases. `support/` holds the inputs that `memory`
also uses.

Every input is built in code. The results are checked in the crate's tests and in
[`goldens/`](../../../goldens/README.md).

No gate stage compiles the benches, so lint them after a change:

```sh
mise run rust-lint-crate -- finstack-quant-econ --benches
```

## Memory

`memory` reports the peak heap bytes and the number of allocations of five large
cases. Each has the id and the input of the timed case.

| Case | Measured call |
| --- | --- |
| `balanced_fe` | `fixed_effects`, 100,000 rows and ten predictors |
| `wide_pca` | `pca`, 120 months of 512 series |
| `sparse_io/dense_accounts_128` | `leontief`, 128 sectors with both inverse matrices |
| `sparse_io/grouped_price_8002` | `sparse_io`, grouped price multipliers of 8,002 sectors |
| `structural/household/news_24_513` | `household`, 513 asset points and 24 dated transfers |

To compare two revisions, save the output of each and compare the files:

```sh
mise run rust-bench-memory -- finstack-quant-econ > before.txt
# change the code
mise run rust-bench-memory -- finstack-quant-econ > after.txt
diff before.txt after.txt
```

The peak includes the result of the call but not its input. The task runs on one
thread, so an unchanged revision prints the same numbers again. The target's
allocator is slow, so it measures no time.
