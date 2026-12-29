"""Render compile-time Rust default tables from embedded JSON registry assets.

Run by ``mise run gen-write`` (``--check`` by ``mise run gen-check``). The JSON
assets under ``finstack-quant/{margin,models,statements-analytics}/data/`` remain
the single source of truth; this script emits typed Rust constants so ``Default``
implementations and infallible constructors do not parse JSON or panic at runtime.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[2]

CCP_VARIANTS: list[tuple[str, str]] = [
    ("LchSwapClear", "lch_swapclear"),
    ("LchCdsClear", "lch_cdsclear"),
    ("Cme", "cme"),
    ("IceClearCredit", "ice_clear_credit"),
    ("IceClearUs", "ice_clear_us"),
    ("Jscc", "jscc"),
    ("Eurex", "eurex"),
    ("GenericProxy", "generic_proxy"),
]

COLLATERAL_VARIANTS: list[tuple[str, str]] = [
    ("Cash", "cash"),
    ("GovernmentBonds", "government_bonds"),
    ("AgencyBonds", "agency_bonds"),
    ("CoveredBonds", "covered_bonds"),
    ("CorporateBonds", "corporate_bonds"),
    ("Equity", "equity"),
    ("Gold", "gold"),
    ("MutualFunds", "mutual_funds"),
]

LGD_TYPE_MAP = {
    "point_in_time": "LgdType::PointInTime",
    "through_the_cycle": "LgdType::ThroughTheCycle",
    "downturn": "LgdType::Downturn",
}

CECL_METHODOLOGY_MAP = {
    "pd_lgd_ead": "CeclMethodology::PdLgdEad",
    "warm": "CeclMethodology::Warm",
}


def _fmt_f64(value: float) -> str:
    """Format a finite JSON number as a valid Rust `f64` literal."""
    text = repr(float(value))
    if "." not in text and "e" not in text and "E" not in text:
        text += ".0"
    return text


def _fmt_bool(value: bool) -> str:
    """Format a JSON boolean as a Rust `bool` literal."""
    return "true" if value else "false"


def _fmt_usize(value: int) -> str:
    """Format a non-negative integer with rustfmt-friendly grouping."""
    if value >= 10_000:
        return f"{value:_}"
    return str(value)


def _fmt_opt_f64(value: float | None) -> str:
    """Format an optional float as a Rust `Option<f64>` expression."""
    if value is None:
        return "None"
    return f"Some({_fmt_f64(value)})"


def _fmt_reversion_method(value: Any) -> str:
    """Format a CECL `ReversionMethod` JSON value as a Rust expression."""
    if value == "immediate":
        return "ReversionMethod::Immediate"
    if isinstance(value, dict) and "linear" in value:
        years = _fmt_f64(value["linear"]["reversion_years"])
        lookback = _fmt_f64(value["linear"]["lookback_years"])
        return f"ReversionMethod::Linear {{ reversion_years: {years}, lookback_years: {lookback} }}"
    raise ValueError(f"unsupported CECL reversion_method: {value!r}")


def _group_arms(items: list[tuple[str, tuple[Any, ...]]]) -> list[tuple[list[str], tuple[Any, ...]]]:
    """Group enum patterns that share an identical value while preserving first-seen order."""
    grouped: dict[tuple[Any, ...], list[str]] = {}
    for pattern, key in items:
        grouped.setdefault(key, []).append(pattern)
    return [(patterns, key) for key, patterns in grouped.items()]


def _fmt_arm_header(patterns: list[str], body_prefix: str) -> list[str]:
    """Format a rustfmt-compatible match arm header for one or more enum patterns."""
    joined = " | ".join(patterns)
    single = f"        {joined} => {body_prefix}"
    if len(single) <= 100:
        return [single]
    lines = [f"        {patterns[0]}"]
    for pattern in patterns[1:-1]:
        lines.append(f"        | {pattern}")
    lines.append(f"        | {patterns[-1]} => {body_prefix}")
    return lines


def render_margin_defaults(root: Path) -> str:
    """Render compile-time CCP and collateral defaults for `finstack-quant-margin`."""
    ccp_path = root / "finstack-quant/margin/data/margin/ccp_methodologies.v1.json"
    coll_path = root / "finstack-quant/margin/data/margin/collateral_schedules.v1.json"

    ccp_data = json.loads(ccp_path.read_text(encoding="utf-8"))
    if (
        ccp_data.get("schema", "finstack_quant.margin.ccp.v1") != "finstack_quant.margin.ccp.v1"
        or ccp_data.get("version", 1) != 1
    ):
        raise ValueError(f"{ccp_path}: expected schema finstack_quant.margin.ccp.v1 version 1")
    ccp_by_id: dict[str, dict[str, Any]] = {}
    ccp_default: dict[str, Any] | None = None
    for entry in ccp_data["entries"]:
        record = entry["record"]
        rate = record["conservative_rate"]
        if not isinstance(rate, (int, float)) or not 0.0 <= rate < float("inf"):
            raise ValueError(f"{ccp_path}: conservative_rate must be finite and non-negative, got {rate!r}")
        if not isinstance(record["mpor_days"], int) or record["mpor_days"] < 0:
            raise ValueError(f"{ccp_path}: mpor_days must be a non-negative integer, got {record['mpor_days']!r}")
        if record.get("is_default"):
            if ccp_default is not None:
                raise ValueError(f"{ccp_path}: duplicate default CCP entry")
            if not entry["ids"]:
                raise ValueError(f"{ccp_path}: default CCP entry requires at least one id")
            ccp_default = record
        for entry_id in entry["ids"]:
            if entry_id in ccp_by_id:
                raise ValueError(f"{ccp_path}: duplicate CCP id {entry_id!r}")
            ccp_by_id[entry_id] = record
    if ccp_default is None:
        raise ValueError(f"{ccp_path}: missing default CCP entry")

    coll_data = json.loads(coll_path.read_text(encoding="utf-8"))
    coll_by_class: dict[str, dict[str, Any]] = {row["asset_class"]: row for row in coll_data["asset_class_defaults"]}

    ccp_items: list[tuple[str, tuple[int, float]]] = []
    for variant, key in CCP_VARIANTS:
        rec = ccp_by_id.get(key, ccp_default)
        ccp_items.append((f"CcpMethodology::{variant}", (int(rec["mpor_days"]), float(rec["conservative_rate"]))))

    coll_items: list[tuple[str, tuple[float, float, float | None]]] = []
    for variant, key in COLLATERAL_VARIANTS:
        if key not in coll_by_class:
            raise ValueError(f"{coll_path}: missing asset_class_defaults entry for {key!r}")
        rec = coll_by_class[key]
        limit = rec.get("concentration_limit")
        coll_items.append((
            f"CollateralAssetClass::{variant}",
            (float(rec["standard_haircut"]), float(rec["fx_addon"]), None if limit is None else float(limit)),
        ))

    lines = [
        "// Generated by scripts/codegen/generate_embedded_defaults.py from",
        "// finstack-quant/margin/data/margin/{ccp_methodologies,collateral_schedules}.v1.json - DO NOT EDIT",
        "",
        "use super::types::{AssetClassDefault, CcpParams};",
        "use crate::calculators::im::CcpMethodology;",
        "use crate::types::CollateralAssetClass;",
        "",
        "/// Compile-time CCP conservative fallback parameters from `ccp_methodologies.v1.json`.",
        "pub(crate) const fn default_ccp_params(methodology: &CcpMethodology) -> CcpParams {",
        "    match methodology {",
    ]
    for patterns, (mpor_days, conservative_rate) in _group_arms(ccp_items):
        lines += _fmt_arm_header(patterns, "CcpParams {")
        lines += [
            f"            mpor_days: {mpor_days},",
            f"            conservative_rate: {_fmt_f64(conservative_rate)},",
            "        },",
        ]
    lines += [
        "    }",
        "}",
        "",
        "/// Compile-time BCBS-IOSCO collateral asset-class defaults from `collateral_schedules.v1.json`.",
        "pub(crate) const fn default_collateral_asset_class(",
        "    asset_class: CollateralAssetClass,",
        ") -> AssetClassDefault {",
        "    match asset_class {",
    ]
    for patterns, (standard_haircut, fx_addon, concentration_limit) in _group_arms(coll_items):
        lines += _fmt_arm_header(patterns, "AssetClassDefault {")
        lines += [
            f"            standard_haircut: {_fmt_f64(standard_haircut)},",
            f"            fx_addon: {_fmt_f64(fx_addon)},",
            f"            concentration_limit: {_fmt_opt_f64(concentration_limit)},",
            "        },",
        ]
    lines += [
        "    }",
        "}",
        "",
    ]
    return "\n".join(lines)


def _validate_mc_section(path: Path, label: str, section: dict[str, Any], keys: set[str], positive: set[str]) -> None:
    """Reject unknown or missing keys and non-positive counts in a generator-owned MC section."""
    if set(section) != keys:
        raise ValueError(f"{path}: {label} keys {sorted(section)} != expected {sorted(keys)}")
    for key in sorted(positive):
        value = section[key]
        if isinstance(value, bool) or not isinstance(value, (int, float)) or not 0 < value < float("inf"):
            raise ValueError(f"{path}: {label}.{key} must be positive and finite, got {value!r}")


def render_models_mc_defaults(root: Path) -> str:
    """Render compile-time Rust Monte Carlo defaults for `finstack-quant-models`."""
    path = root / "finstack-quant/models/data/defaults/pricer_defaults.v1.json"
    data = json.loads(path.read_text(encoding="utf-8"))
    rust = data["rust"]
    engine = rust["engine"]
    euro = rust["european_pricer"]
    pd = rust["path_dependent_pricer"]
    hw1f = rust["hw1f"]
    lsmc = rust["lsmc"]
    _validate_mc_section(
        path, "rust.european_pricer", euro, {"num_paths", "seed", "use_parallel"}, positive={"num_paths"}
    )
    _validate_mc_section(
        path,
        "rust.path_dependent_pricer",
        pd,
        {
            "num_paths",
            "seed",
            "use_parallel",
            "chunk_size",
            "steps_per_year",
            "min_steps",
            "antithetic",
        },
        positive={"num_paths", "chunk_size", "steps_per_year", "min_steps"},
    )
    _validate_mc_section(
        path,
        "rust.hw1f",
        hw1f,
        {"num_paths", "seed", "antithetic", "min_steps_between_events", "basis_degree"},
        positive={"num_paths", "min_steps_between_events", "basis_degree"},
    )
    _validate_mc_section(
        path,
        "rust.lsmc",
        lsmc,
        {
            "training_paths",
            "num_paths",
            "seed",
            "antithetic",
            "use_parallel",
            "basis_degree",
            "rank_tolerance",
            "max_iterations",
        },
        positive={"training_paths", "num_paths", "basis_degree", "rank_tolerance", "max_iterations"},
    )

    lines = [
        "// Generated by scripts/codegen/generate_embedded_defaults.py from",
        "// finstack-quant/models/data/defaults/pricer_defaults.v1.json - DO NOT EDIT",
        "",
        "use super::registry::{",
        "    EngineDefaults, Hw1fRuntimeDefaults, LsmcRuntimeDefaults, PathDependentPricerDefaults,",
        "    PricerRuntimeDefaults,",
        "};",
        "",
        "/// Compile-time generic Monte Carlo engine defaults.",
        "pub(crate) const ENGINE_DEFAULTS: EngineDefaults = EngineDefaults {",
        f"    use_parallel: {_fmt_bool(engine['use_parallel'])},",
        f"    antithetic: {_fmt_bool(engine['antithetic'])},",
        "};",
        "",
        "/// Compile-time European Monte Carlo pricer defaults.",
        "pub(crate) const EUROPEAN_PRICER_DEFAULTS: PricerRuntimeDefaults = PricerRuntimeDefaults {",
        f"    num_paths: {_fmt_usize(euro['num_paths'])},",
        f"    seed: {int(euro['seed'])},",
        f"    use_parallel: {_fmt_bool(euro['use_parallel'])},",
        "};",
        "",
        "/// Compile-time path-dependent Monte Carlo pricer defaults.",
        "pub(crate) const PATH_DEPENDENT_PRICER_DEFAULTS: PathDependentPricerDefaults =",
        "    PathDependentPricerDefaults {",
        f"        num_paths: {_fmt_usize(pd['num_paths'])},",
        f"        seed: {int(pd['seed'])},",
        f"        use_parallel: {_fmt_bool(pd['use_parallel'])},",
        f"        chunk_size: {_fmt_usize(pd['chunk_size'])},",
        f"        steps_per_year: {_fmt_f64(pd['steps_per_year'])},",
        f"        min_steps: {_fmt_usize(pd['min_steps'])},",
        f"        antithetic: {_fmt_bool(pd['antithetic'])},",
        "    };",
        "",
        "/// Compile-time Hull-White 1F Monte Carlo / LSMC defaults.",
        "pub(crate) const HW1F_DEFAULTS: Hw1fRuntimeDefaults = Hw1fRuntimeDefaults {",
        f"    num_paths: {_fmt_usize(hw1f['num_paths'])},",
        f"    seed: {int(hw1f['seed'])},",
        f"    antithetic: {_fmt_bool(hw1f['antithetic'])},",
        f"    min_steps_between_events: {_fmt_usize(hw1f['min_steps_between_events'])},",
        f"    basis_degree: {_fmt_usize(hw1f['basis_degree'])},",
        "};",
        "",
        "/// Compile-time defaults of the American-option LSMC settings.",
        "pub(crate) const LSMC_DEFAULTS: LsmcRuntimeDefaults = LsmcRuntimeDefaults {",
        f"    training_paths: {_fmt_usize(lsmc['training_paths'])},",
        f"    num_paths: {_fmt_usize(lsmc['num_paths'])},",
        f"    seed: {int(lsmc['seed'])},",
        f"    antithetic: {_fmt_bool(lsmc['antithetic'])},",
        f"    use_parallel: {_fmt_bool(lsmc['use_parallel'])},",
        f"    basis_degree: {_fmt_usize(lsmc['basis_degree'])},",
        f"    rank_tolerance: {_fmt_f64(lsmc['rank_tolerance'])},",
        f"    max_iterations: {_fmt_usize(lsmc['max_iterations'])},",
        "};",
        "",
    ]
    return "\n".join(lines)


def render_ecl_defaults(root: Path) -> str:
    """Render compile-time IFRS 9 and CECL default configs for `finstack-quant-statements-analytics`."""
    path = root / "finstack-quant/statements-analytics/data/accounting/ecl_policy.v1.json"
    data = json.loads(path.read_text(encoding="utf-8"))

    ifrs9_id = data["default_ifrs9_policy_id"]
    ifrs9 = next(
        (rec for rec in data["ifrs9_policies"] if ifrs9_id in rec["ids"]),
        None,
    )
    if ifrs9 is None:
        raise ValueError(f"{path}: missing default IFRS 9 policy {ifrs9_id!r}")

    cecl_id = data["default_cecl_policy_id"]
    cecl = next(
        (rec for rec in data["cecl_policies"] if cecl_id in rec["ids"]),
        None,
    )
    if cecl is None:
        raise ValueError(f"{path}: missing default CECL policy {cecl_id!r}")

    staging = ifrs9["staging"]
    ecl = ifrs9["ecl"]
    lgd_type = LGD_TYPE_MAP[ecl["lgd_type"]]
    methodology = CECL_METHODOLOGY_MAP[cecl["methodology"]]
    reversion = _fmt_reversion_method(cecl["reversion_method"])
    scale_labels = staging.get("rating_scale_labels")
    if scale_labels is None:
        scale_labels_expr = "None"
    else:
        items = ", ".join(f"{json.dumps(label)}.to_string()" for label in scale_labels)
        scale_labels_expr = f"Some(vec![{items}])"

    lines = [
        "// Generated by scripts/codegen/generate_embedded_defaults.py from",
        "// finstack-quant/statements-analytics/data/accounting/ecl_policy.v1.json - DO NOT EDIT",
        "",
        "use super::{CeclConfig, CeclMethodology, EclConfig, LgdType, ReversionMethod, StagingConfig};",
        "",
        "/// Default IFRS 9 staging configuration from `ecl_policy.v1.json`.",
        "pub(crate) fn default_staging_config() -> StagingConfig {",
        "    StagingConfig {",
        f"        pd_delta_absolute: {_fmt_f64(staging['pd_delta_absolute'])},",
        f"        pd_delta_relative: {_fmt_opt_f64(staging.get('pd_delta_relative'))},",
        f"        rating_downgrade_notches: {int(staging['rating_downgrade_notches'])},",
        f"        rating_scale_labels: {scale_labels_expr},",
        f"        dpd_stage2_threshold: {int(staging['dpd_stage2_threshold'])},",
        f"        dpd_stage3_threshold: {int(staging['dpd_stage3_threshold'])},",
        f"        qualitative_triggers_enabled: {_fmt_bool(staging['qualitative_triggers_enabled'])},",
        f"        stage3_qualitative_triggers_enabled: {_fmt_bool(staging['stage3_qualitative_triggers_enabled'])},",
        f"        cure_periods_stage2_to_1: {int(staging['cure_periods_stage2_to_1'])},",
        f"        cure_periods_stage3_to_2: {int(staging['cure_periods_stage3_to_2'])},",
        "    }",
        "}",
        "",
        "/// Default IFRS 9 ECL configuration from `ecl_policy.v1.json`.",
        "pub(crate) fn default_ecl_config() -> EclConfig {",
        "    EclConfig {",
        f"        bucket_width_years: {_fmt_f64(ecl['bucket_width_years'])},",
        f"        lgd_type: {lgd_type},",
        "        ttc_lgd: None,",
        "        downturn_lgd: None,",
        "    }",
        "}",
        "",
        "/// Default CECL configuration from `ecl_policy.v1.json`.",
        "pub(crate) fn default_cecl_config() -> CeclConfig {",
        "    CeclConfig {",
        f"        bucket_width_years: {_fmt_f64(cecl['bucket_width_years'])},",
        f"        forecast_horizon_years: {_fmt_f64(cecl['forecast_horizon_years'])},",
        f"        reversion_method: {reversion},",
        f"        historical_annual_pd: {_fmt_f64(cecl['historical_annual_pd'])},",
        f"        impaired_dpd_threshold: {int(cecl['impaired_dpd_threshold'])},",
        f"        impaired_qualitative_triggers_enabled: {_fmt_bool(cecl['impaired_qualitative_triggers_enabled'])},",
        f"        impaired_time_to_recovery_years: {_fmt_f64(cecl['impaired_time_to_recovery_years'])},",
        f"        discount_expected_losses: {_fmt_bool(cecl['discount_expected_losses'])},",
        f"        methodology: {methodology},",
        "        warm_annual_loss_rate: None,",
        "    }",
        "}",
        "",
    ]
    return "\n".join(lines)


TARGETS = (
    (Path("finstack-quant/margin/src/registry/generated_defaults.rs"), render_margin_defaults),
    (Path("finstack-quant/models/src/monte_carlo/generated_defaults.rs"), render_models_mc_defaults),
    (
        Path("finstack-quant/statements-analytics/src/analysis/ecl/generated_defaults.rs"),
        render_ecl_defaults,
    ),
)


def main(argv: list[str] | None = None) -> int:
    """Write or verify all generated compile-time default Rust modules."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=REPO_ROOT)
    parser.add_argument(
        "--check",
        action="store_true",
        help="fail if any generated file is missing or differs from its JSON source",
    )
    args = parser.parse_args(argv)
    root = args.root.resolve()

    stale: list[str] = []
    for rel_path, renderer in TARGETS:
        rendered_bytes = renderer(root).encode("utf-8")
        destination = root / rel_path
        if destination.is_file() and destination.read_bytes() == rendered_bytes:
            continue
        if args.check:
            stale.append(rel_path.as_posix())
        else:
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(rendered_bytes)

    if stale:
        for path in stale:
            print(
                f"out of date: {path} (rerun `uv run --no-project python scripts/codegen/generate_embedded_defaults.py`)"
            )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
