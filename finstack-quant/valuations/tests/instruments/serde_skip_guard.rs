use std::fs;
use std::path::{Path, PathBuf};

const ALLOWED: &[(&str, usize)] = &[
    // `PrimitiveExposure::instrument` and `::metric_defaults` are runtime-only
    // decomposition state (the leg instrument and inherited metric defaults).
    ("core/src/results/composite.rs", 2),
    // `ValuationResult::metric_seed` is pricer state handed to the metric
    // evaluation of the same request; the registry drops it before returning.
    ("core/src/results/valuation_result.rs", 1),
    // `VarianceSwap::theta_observations` holds the opening volatility origin
    // and simulated closes from one held-market horizon roll.
    ("equity/src/variance_swap/types.rs", 1),
    // `Bond::curve_fit_spread` is the spread at which the default model
    // reproduces the bond's quote. Risk metrics set it on their own copy of the
    // bond and hold it while curves move. It is not a term of the bond.
    ("fixed-income/src/bond/types/definitions.rs", 1),
    // `FiIndexTotalReturnSwap::theta_fixings` holds opening index levels for
    // reset boundaries crossed during a single held-market horizon roll.
    ("fixed-income/src/fi_trs/types.rs", 1),
    // `TermLoan::curve_fit_spread` is the spread at which the default model
    // reproduces the loan's quote. Risk metrics set it on their own copy of the
    // loan and hold it while curves move. It is not a term of the loan.
    ("fixed-income/src/term_loan/types.rs", 1),
    // `FxVarianceSwap::theta_observations` holds the opening volatility origin
    // and simulated FX closes from one held-market horizon roll.
    ("fx/src/fx_variance_swap/types.rs", 1),
    // `QuantoOption::theta_volatilities` is the admitted pair of equity and
    // FX quotes for one carry roll. Ordinary pricing resolves its own inputs.
    ("fx/src/quanto_option/types.rs", 1),
    // `Swaption::theta_vol_source_date` qualifies the frozen opening cube or surface
    // for one synthetic theta reprice. A deserialized trade must obtain its
    // source clock through ordinary dated admission.
    ("rates/src/swaption/types/swaption.rs", 1),
    // `TrancheStructure::currency` is derived when the structure is assembled,
    // never read from the wire (`Tranche::payment_priority` is a wire field).
    (
        "structured-credit/src/structured_credit/types/tranches.rs",
        1,
    ),
];

fn rust_sources(root: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).expect("instrument source directory is readable") {
        let path = entry.expect("directory entry is readable").path();
        if path.is_dir() {
            rust_sources(&path, files);
        } else if path.extension().and_then(|extension| extension.to_str()) == Some("rs") {
            files.push(path);
        }
    }
}

#[test]
fn serde_skip_is_limited_to_documented_derived_artifacts() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    rust_sources(&manifest.join("src/instruments"), &mut files);
    rust_sources(&manifest.join("core/src/instruments"), &mut files);
    rust_sources(&manifest.join("core/src/results"), &mut files);
    for family in [
        "credit",
        "equity",
        "exotics",
        "fixed-income",
        "fx",
        "rates",
        "structured-credit",
    ] {
        rust_sources(&manifest.join(family).join("src"), &mut files);
    }

    let mut unexpected = Vec::new();
    let mut allowed_hits = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).expect("Rust source is readable");
        let skip_count = source.matches("#[serde(skip)]").count();
        if skip_count > 0 {
            let relative = file
                .strip_prefix(manifest)
                .expect("source is under manifest")
                .to_string_lossy()
                .replace('\\', "/");
            if ALLOWED.iter().any(|(path, _)| *path == relative) {
                allowed_hits.push((relative, skip_count));
            } else {
                unexpected.push((relative, skip_count));
            }
        }
    }

    assert!(
        unexpected.is_empty(),
        "undocumented #[serde(skip)] fields: {unexpected:?}"
    );
    allowed_hits.sort();
    assert_eq!(
        allowed_hits,
        ALLOWED
            .iter()
            .map(|(path, count)| ((*path).to_owned(), *count))
            .collect::<Vec<_>>(),
        "the allowlist must identify only documented derived-artifact skips"
    );
}
