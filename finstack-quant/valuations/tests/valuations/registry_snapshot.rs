//! Pins the standard pricer and metric registries.
//!
//! The snapshot (`tests/data/registry_snapshot.json`) lists, per instrument
//! type, the registered model keys and the applicable metric identifiers. It is
//! the one pinned list of models and metrics per instrument type. The
//! `gen_registry_snapshot` binary renders it: `mise run gen-write` runs it with
//! `--write` after an intentional registration change, and this test runs it
//! with `--check`.

#[test]
fn standard_registries_match_the_pinned_snapshot() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_gen_registry_snapshot"))
        .arg("--check")
        .output()
        .expect("run gen_registry_snapshot");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A registration may scale a standard key differently from its canonical
/// declaration only where the economics differ. Each such case is listed here,
/// so a new one is a deliberate change.
#[test]
fn only_listed_registrations_override_a_keys_canonical_basis() {
    use finstack_quant_valuations::pricer::STANDARD;

    let metrics = STANDARD.metrics();
    let mut overrides = Vec::new();
    for instrument_type in STANDARD.pricers().all_models_grouped().into_keys() {
        for id in metrics.metrics_for_instrument(instrument_type) {
            if id.is_custom() {
                continue;
            }
            if metrics.declared_basis(&id, instrument_type) != id.basis() {
                overrides.push(format!("{instrument_type}/{id}"));
            }
        }
    }
    overrides.sort();
    // Spot delta is a share quantity. CDS option theta shortens a model integral.
    // Bond expected loss is a benchmark-relative fraction. The five cash
    // producers scale with holdings but have different loss horizons and bases.
    // Tranche correlation moves and the signed residual premium PV01
    // are position amounts on the existing trade.
    assert_eq!(
        overrides,
        [
            "cds_index/expected_loss",
            "cds_option/theta",
            "cds_tranche/bucketed_correlation01",
            "cds_tranche/correlation01",
            "cds_tranche/expected_loss",
            "cds_tranche/risky_pv01",
            "credit_default_swap/expected_loss",
            "equity/delta",
            "revolving_credit/expected_loss",
            "structured_credit/expected_loss",
        ]
    );
}
