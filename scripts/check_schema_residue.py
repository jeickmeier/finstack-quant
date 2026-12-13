"""Reject obsolete or hand-maintained JSON/Serde contract machinery."""

from __future__ import annotations

from collections.abc import Iterator
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
SOURCE_ROOTS = (
    ROOT / "finstack-quant",
    ROOT / "finstack-quant-py/src",
    ROOT / "finstack-quant-py/finstack_quant",
    ROOT / "finstack-quant-wasm/src",
    ROOT / "scripts",
)
SOURCE_SUFFIXES = {".rs", ".py", ".pyi", ".js", ".mjs", ".ts"}
CONTRACT_ROOTS = (
    ROOT / "finstack-quant",
    ROOT / "finstack-quant-py",
    ROOT / "finstack-quant-wasm",
    ROOT / "scripts",
    ROOT / "docs",
)
CONTRACT_SUFFIXES = SOURCE_SUFFIXES | {".ipynb", ".json", ".md", ".toml"}
EXCLUDED_PARTS = {
    "tests",
    "benches",
    "examples",
    "target",
    "node_modules",
    "__pycache__",
}
CONTRACT_EXCLUDED_PARTS = {
    ".git",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".venv",
    "node_modules",
    "target",
    "__pycache__",
}
EXCLUDED_PREFIXES = (
    Path("docs/superpowers/plans"),
    Path("docs/superpowers/mockups"),
    # Audit evidence quotes the retired payloads it proved were rejected.
    Path("docs/audits"),
    Path("scripts/tests/fixtures"),
    Path("scripts/check_schema_residue.py"),
)
SCHEMA_REJECTION_MARKER = "schema-rejection-test"

# These enums intentionally use exact values that cannot be represented by a
# container-level snake_case rule. Every other persisted serde enum must state
# its naming policy mechanically; stale entries fail the check.
ENUM_NAMING_EXCEPTIONS = {
    ("finstack-quant/attribution/src/spec.rs", "AttributionSchema"): "exact namespaced schema marker",
    ("finstack-quant/core/src/dates/daycount/convention.rs", "DayCount"): "contractually fixed day-count spellings",
    ("finstack-quant/core/src/types/ratings.rs", "CreditRating"): "external agency rating codes",
    ("finstack-quant/curve_fit/src/publish.rs", "PublishedCurveSchema"): "exact namespaced schema marker",
    ("finstack-quant/curve_fit/src/spec.rs", "ModelSpecSchema"): "exact namespaced schema marker",
    (
        "finstack-quant/factor/src/credit/hierarchy/model.rs",
        "CreditFactorModelSchema",
    ): "exact namespaced schema marker",
    ("finstack-quant/factor/src/envelope.rs", "FactorModelConfigSchema"): "exact namespaced schema marker",
    ("finstack-quant/margin/src/schema.rs", "MarginSchema"): "exact namespaced schema marker",
    (
        "finstack-quant/portfolio/src/materialization/envelope.rs",
        "PortfolioMaterializationSchema",
    ): "exact namespaced schema marker",
    ("finstack-quant/scenarios/src/templates/json.rs", "ScenarioTemplateSchema"): "exact namespaced schema marker",
    ("finstack-quant/test-utils/src/golden/types.rs", "Tolerance"): "contractually fixed tolerance unit tags",
    (
        "finstack-quant/calibration/src/api/schema/envelope.rs",
        "CalibrationSchema",
    ): "exact namespaced schema marker",
    (
        "finstack-quant/valuations/core/src/instruments/envelope.rs",
        "InstrumentSchema",
    ): "exact namespaced schema marker",
}


@dataclass(frozen=True)
class ForbiddenPattern:
    """One forbidden production pattern and its diagnostic label.

    ``prefilter`` matches a piece that every match of ``expression`` contains,
    so a file it does not match cannot match ``expression`` either. Optional
    ``prefilter_all`` and ``prefilter_any`` tuples use fast C substring checks
    before invoking the regex engine.
    """

    label: str
    expression: re.Pattern[str]
    prefilter: re.Pattern[str] | None = None
    prefilter_all: tuple[str, ...] = ()
    prefilter_any: tuple[str, ...] = ()

    def finditer(self, contents: str) -> Iterator[re.Match[str]]:
        """Yield every match of ``expression``, skipping files the prefilter rules out."""
        if self.prefilter_all and not all(token in contents for token in self.prefilter_all):
            return iter(())
        if self.prefilter_any:
            if not any(token in contents for token in self.prefilter_any):
                return iter(())
        elif self.prefilter is not None and self.prefilter.search(contents) is None:
            return iter(())
        return self.expression.finditer(contents)


# Alternations shared by an expression and its prefilter.
_OBSOLETE_SCHEMA_HELPERS = (
    r"postprocess_schema|assemble_schema|fallback_instrument_schema|"
    r"PricingOverridesWire|rust_sync_schemas|sync_instrument_schema_overrides|"
    r"NormalizedEnum|parse_normalized_enum|parse_day_count_override|"
    r"value_portfolio_typed|parametric_var_decomposition_typed|"
    r"historical_var_decomposition_typed|evaluate_risk_budget_typed|"
    r"optimize_portfolio_typed"
)
_RETIRED_SCHEMA_SYMBOLS = (
    r"LegacyPanelTransformResult|spot_ids|add_spot_id|equity_instruments|"
    r"dual_values|cache_budget_mb|CacheStrategy|deprecated_ids|sp_empirical|"
    r"moodys_empirical|sp_assumptions_v1|moodys_assumptions_v1|bilateral_cva"
)
_MALFORMED_NAME_FRAGMENTS = (
    r"frequencyuenc|frequencys|currencyrenc|currencys|"
    r"conventionention|business_day_conventionf|countount|day_countf|"
    r"versionersion|surfaceface|spreads_preads|as_of_of|"
    r"credit_curve_curve|hazard_curve_curve|vol_surface_surface|bp_bp|"
    r"frequency_frequency|currency_currency|day_count_day_count|"
    r"business_day_convention_business_day_convention"
)
_MALFORMED_NAME_NEEDLES = tuple(_MALFORMED_NAME_FRAGMENTS.split("|"))

_RETIRED_CONTRACT_KEY_NAMES = (
    "freq|dc|bdc|asof_spreads|surface_ids|initial_market|rate_calibration_recipe|num_skipped|"
    "spot_ids|equity_instruments|dual_values|cache_budget_mb|deprecated_ids|bilateral_cva|"
    "rho_bump_decimal|vega_bump_decimal|ytm_bump_decimal|credit_bump_bp|"
    "hw_kappa|hw_sigma|hazard_volatility|quoted_clean_price|quoted_clean|"
    "time_steps_per_year|default_recovery_rate|"
    "margin_add_bp_by_date|pik_toggle_by_date|extra_cash_sweeps|draw_stop_date|"
    "margin_stepups|commitment_step_downs|commitment_schedule|"
    "behavior_overrides|credit_factors|cpr_annual|cdr_annual|reinvestment_price|"
    "annual_noi|annual_debt_service|trustee_fee_annual|prepayment_model|"
    "cds_aod_half_day_bias|cds_act360_include_last_day|recovery_01|real_estate::cap_rate_sensitivity|real_estate::discount_rate_sensitivity|"
    "spot_bump_pct|vol_bump_pct|scenario_price_shock_pct|spread_basis_points_id|cleanup_call_pct|"
    "share_pct|fixed_allocation_pct|senior_pct|pct_of_current|pct_of_original|floor_pct_of_original|trap_loss_pct|"
    "disposition_cost_pct|holdback_pct|avg_recovery_pct|pct_of_commitment|withheld_pct|separate_pct|"
    "servicing_fee_rate|guarantee_fee_rate|agency_guarantee_fee_rate|gnma_guarantee_fee_rate|"
    "pass_through_rate|current_factor|collateral_wam|lower_psa|upper_psa|psa_multiplier|average_life|weighted_avg_coupon|weighted_avg_rating_factor|"
    "upfront_pct|sweep_percentage|trap_percentage|interest_limit_pct|nol_utilization_cap_pct|"
    "max_period_growth_pct|max_decline_pct|admin_cost_pct|recovery_pct|total_recovery_pct|"
    "ebitda_cushion_pct|pct_var|addbacks_pct_of_adjusted|max_mtm_drawdown_pct|max_mtm_drawdown_pct_peak_date|"
    "max_mtm_drawdown_pct_trough_date|pct_of_tail_loss|target_var_pct|excess_percentage|"
    "repurchase_price_pct|opt_acceptance_pct|discount_capture_pct|remaining_holder_impact_pct|"
    "cash_pct|pik_pct|min_3m|max_price|"
    "settlement_lag_days|spot_lag_days|payment_delay_days|payment_lag_business_days|cash_settlement_date|"
    "settlement_fixing|delivery_end|"
    "hazard_curve_id|upfront_payment|standard_imm_dates|use_imm_dates|accumulated_loss|realized_index_loss|"
    "running_coupon_bp|running_spread_bp|fixed_coupon_bp|underlying_cds_coupon|attachment_point|detachment_point|"
    "fixing_rate|use_gobet_miri|spread_correlation|barrier_level|observed_touch|realized_fixings|past_fixings_in_range|"
    "swap_convention|swap_day_count|floating_index_id|price_curve_id|funding_curve_id|fixing_index_id|rate_index_id|floating_tenor|reference_tenor|"
    "underlying_equity_id|spot_rate_override|forward_rate_override|price_quote|fx_rate_id|fx_vol_id|underlying_quantity|settlement_discount_curve_id|equity_vol_surface_id|"
    "cms_spread|cms_fixing_dates|cms_payment_dates|cms_accrual_fractions|cms_day_count|equity_strike|lag_override|interpolation_override|margin_bp|base_index|coupon_dates|index_floor|"
    "accrual_start_date|underlying_effective_date|cds_maturity|swap_start|swap_end|bermudan_schedule|lockout_periods|commitment_date|payment_business_day_convention|"
    "commitment_amount|drawn_amount|commitment_limit|facility_limit|base_rate_spec|rate_bp|treasury_spread_bp|unused_fee_bp|unused_fees|draw_schedule|"
    "fixed_coupon|floating_coupon|percent_per_period|percent_of_original_notional|fixing_source_enum|"
    "irr_basis|catchup_mode|acquisition_cost|exit_date|hurdle|"
    "is_defaulted|credit_quality|factor_sensitivity|default_factor_sensitivity|hotel_mortgage|exposure_report|"
    "compounding_simple|overnight_compounding|rate_averaging"
)
_RETIRED_DAYCOUNT_NAMES = (
    "Act360|Actual360|Act365F|Act365L|Nl365|Thirty360|Thirty360::BondBasis|ThirtyE360|"
    "ThirtyE360Isda|ActAct|ActActIsma|Bus252|Actual365Fixed|"
    "actual_360|actual_365_fixed|thirty_360|30_360::BondBasis"
)
_NON_CANONICAL_ACRONYM_NAMES = "yo_y_inflation_swap|hull_white1_f|na_n_propagated"

FORBIDDEN = (
    ForbiddenPattern(
        "manual JsonSchema implementation",
        re.compile(r"\bimpl\s+(?:schemars::)?JsonSchema\s+for\b"),
        re.compile(r"JsonSchema\s+for\b"),
        prefilter_all=("JsonSchema", "impl", "for"),
    ),
    ForbiddenPattern(
        "handwritten json_schema macro",
        re.compile(r"\b(?:schemars::)?json_schema!\s*\("),
        re.compile(r"json_schema!"),
        prefilter_all=("json_schema!",),
    ),
    ForbiddenPattern(
        "schema_with override",
        re.compile(r"\bschema_with\b"),
        re.compile(r"schema_with"),
        prefilter_all=("schema_with",),
    ),
    ForbiddenPattern(
        "serde compatibility alias",
        re.compile(r"#\s*\[\s*serde\s*\([^\]]*\balias\s*="),
        re.compile(r"alias"),
        prefilter_all=("alias", "serde"),
    ),
    ForbiddenPattern(
        "serde_json::Value schema projection",
        re.compile(r"#\s*\[\s*schemars\s*\(\s*with\s*=\s*\"serde_json::Value\""),
        re.compile(r"serde_json::Value"),
        prefilter_all=("serde_json::Value", "schemars"),
    ),
    ForbiddenPattern(
        "schema-only single-instrument shadow enum",
        re.compile(r"\benum\s+SingleInstrumentJson\b"),
        re.compile(r"SingleInstrumentJson"),
        prefilter_all=("SingleInstrumentJson", "enum"),
    ),
    ForbiddenPattern(
        "obsolete schema assembly helper",
        re.compile(rf"\b(?:{_OBSOLETE_SCHEMA_HELPERS})\b"),
        re.compile(_OBSOLETE_SCHEMA_HELPERS),
        prefilter_any=tuple(_OBSOLETE_SCHEMA_HELPERS.split("|")),
    ),
    ForbiddenPattern(
        "retired skipped-path field",
        re.compile(r"\bnum_skipped\b"),
        re.compile(r"num_skipped"),
        prefilter_all=("num_skipped",),
    ),
    ForbiddenPattern(
        "retired scalar arbitrage-forward field",
        re.compile(r"\bforward\s*:\s*Option\s*<\s*f64\s*>"),
        re.compile(r"forward\s*:"),
        prefilter_all=("forward", "Option", "f64", ":"),
    ),
    ForbiddenPattern(
        "retired schema contract symbol",
        re.compile(rf"\b(?:{_RETIRED_SCHEMA_SYMBOLS})\b"),
        re.compile(_RETIRED_SCHEMA_SYMBOLS),
        prefilter_any=tuple(_RETIRED_SCHEMA_SYMBOLS.split("|")),
    ),
    ForbiddenPattern(
        "retired abbreviated contract identifier",
        re.compile(
            r"\b(?:freq|dc|bdc|asof_spreads|surface_ids|"
            r"[A-Za-z][A-Za-z0-9_]*_(?:ccy|bps))\b"
        ),
        re.compile(r"freq|dc|asof_spreads|surface_ids|_ccy|_bps"),
        prefilter_any=("freq", "dc", "asof_spreads", "surface_ids", "_ccy", "_bps"),
    ),
)
_FORBIDDEN_ABBREV_IDX = 10
_ABBREV_EXACT_RE = re.compile(r"\b(?:freq|dc|bdc|asof_spreads|surface_ids)\b")
_ABBREV_EXACT_TOKENS = ("freq", "dc", "asof_spreads", "surface_ids")
_ABBREV_SUFFIX_TOKENS = ("_ccy", "_bps")

DIRECT_CONSUMER_FORBIDDEN = (
    ForbiddenPattern(
        "bare instrument JSON serialization",
        re.compile(
            r'json\.dumps\s*\(\s*\{\s*(?:"|\\")type(?:"|\\")\s*:\s*'
            r'(?:"|\\")[^"\\]+(?:"|\\")\s*,\s*(?:"|\\")spec(?:"|\\")\s*:'
        ),
        re.compile(r"json\.dumps"),
        prefilter_all=("json.dumps", "type", "spec"),
    ),
    ForbiddenPattern(
        "bare InstrumentJson serialization",
        re.compile(r"serde_json::to_string(?:_pretty)?\s*\(\s*&\s*InstrumentJson::"),
        re.compile(r"InstrumentJson::"),
        prefilter_all=("InstrumentJson::", "serde_json::to_string"),
    ),
    ForbiddenPattern(
        "retired JSON contract key",
        re.compile(
            rf'(?:"|\\")'
            rf"(?:{_RETIRED_CONTRACT_KEY_NAMES}|[A-Za-z][A-Za-z0-9_]*_(?:ccy|bps))"
            rf'(?:"|\\")\s*:'
        ),
        re.compile(r":"),
        prefilter_all=(":",),
    ),
    ForbiddenPattern(
        "retired schema contract symbol",
        re.compile(rf"\b(?:{_RETIRED_SCHEMA_SYMBOLS})\b"),
        re.compile(_RETIRED_SCHEMA_SYMBOLS),
        prefilter_any=tuple(_RETIRED_SCHEMA_SYMBOLS.split("|")),
    ),
    ForbiddenPattern(
        "retired margin registry identifier",
        re.compile(r"\bvaluations\.margin_registry\.v1\b"),
        re.compile(r"margin_registry"),
        prefilter_all=("valuations.margin_registry.v1",),
    ),
    ForbiddenPattern(
        "retired persisted day-count spelling",
        re.compile(rf'(?:"|\\")(?:{_RETIRED_DAYCOUNT_NAMES})(?:"|\\")'),
        re.compile(
            r"Act360|Actual360|Act365F|Act365L|Nl365|Thirty360|ThirtyE360|"
            r"ActAct|Bus252|Actual365Fixed|actual_360|actual_365_fixed|thirty_360|30_360::BondBasis"
        ),
        prefilter_any=tuple(_RETIRED_DAYCOUNT_NAMES.split("|")),
    ),
    ForbiddenPattern(
        "non-canonical acronym splitting",
        re.compile(rf'(?:"|\\")(?:{_NON_CANONICAL_ACRONYM_NAMES})(?:"|\\")'),
        re.compile(_NON_CANONICAL_ACRONYM_NAMES),
        prefilter_any=tuple(_NON_CANONICAL_ACRONYM_NAMES.split("|")),
    ),
    ForbiddenPattern(
        "retired PascalCase convertible enum value",
        re.compile(
            r'(?:(?:"|\\")(?:policy|anti_dilution|dividend_adjustment)(?:"|\\")\s*:\s*)'
            r'(?:"|\\")(?:Voluntary|FullRatchet|WeightedAverage|AdjustPrice|AdjustRatio)(?:"|\\")'
        ),
        re.compile(r"policy|anti_dilution|dividend_adjustment"),
        prefilter_any=("policy", "anti_dilution", "dividend_adjustment"),
    ),
    ForbiddenPattern(
        "retired PascalCase type discriminator",
        re.compile(
            r'(?:(?:"|\\")type(?:"|\\")\s*:\s*)'
            r'(?:"|\\")[A-Z][A-Za-z0-9_]*(?:"|\\")'
        ),
        re.compile(r'"type'),
        prefilter_all=('"type',),
    ),
    ForbiddenPattern(
        "retired tranche behavior_type field",
        re.compile(r'(?:"|\\")behavior_type(?:"|\\")\s*:'),
        re.compile(r"behavior_type"),
        prefilter_all=("behavior_type",),
    ),
    ForbiddenPattern(
        "retired PascalCase tranche seniority",
        re.compile(
            r'(?:(?:"|\\")seniority(?:"|\\")\s*:\s*)'
            r'(?:"|\\")(?:Senior|Mezzanine|Subordinated|Equity)(?:"|\\")'
        ),
        re.compile(r"seniority"),
        prefilter_all=("seniority",),
    ),
    ForbiddenPattern(
        "retired PascalCase typed result value",
        re.compile(
            r'(?:(?:"|\\")'
            r"(?:instrument_type|model_key|pricing_mode|account_type)"
            r'(?:"|\\")\s*:\s*)'
            r'(?:"|\\")[A-Z][A-Za-z0-9_() ,-]*(?:"|\\")'
        ),
        re.compile(r"instrument_type|model_key|pricing_mode|account_type"),
        prefilter_any=("instrument_type", "model_key", "pricing_mode", "account_type"),
    ),
    ForbiddenPattern(
        "retired calibration marker",
        re.compile(r"(?:finstack_quant\.calibration|schemas/calibration)/(?:0|[2-9][0-9]*)\b"),
        re.compile(r"calibration/"),
        prefilter_all=("calibration/",),
    ),
    ForbiddenPattern(
        "retired numeric schema version",
        re.compile(r'(?:"|\\")schema_version(?:"|\\")\s*:\s*(?:0|[2-9][0-9]*)\b'),
        re.compile(r"schema_version"),
        prefilter_all=("schema_version",),
    ),
    ForbiddenPattern(
        "malformed repeated canonical name",
        re.compile(rf"\b[A-Za-z][A-Za-z0-9_]*(?:{_MALFORMED_NAME_FRAGMENTS})[A-Za-z0-9_]*\b"),
        re.compile(_MALFORMED_NAME_FRAGMENTS),
        prefilter_any=tuple(_MALFORMED_NAME_FRAGMENTS.split("|")),
    ),
)

# Unified zero-width-lookahead scanner for all 9 quoted DIRECT_CONSUMER_FORBIDDEN patterns.
# Positive lookahead on the closing delimiter prevents adjacent/escaped strings from
# consuming the opening quote of a following token.
_QUOTED_TOKEN = re.compile(r'"([A-Za-z0-9_:]+)(?=\\?")')
_FORBIDDEN_RETIRED_SYMBOL_IDX = 9
_CONTRACT_RETIRED_SYMBOL_IDX = 3
_CONTRACT_MALFORMED_NAME_IDX = 14
_CONTRACT_NON_QUOTED_INDICES = (0, 1, 3, 4, 12, 14)
_CONTRACT_RETIRED_KEY_IDX = 2
_QUOTED_TRIGGER_SPECS: tuple[tuple[int, tuple[str, ...]], ...] = (
    (_CONTRACT_RETIRED_KEY_IDX, tuple(_RETIRED_CONTRACT_KEY_NAMES.split("|"))),
    (5, tuple(_RETIRED_DAYCOUNT_NAMES.split("|"))),
    (6, tuple(_NON_CANONICAL_ACRONYM_NAMES.split("|"))),
    (7, ("policy", "anti_dilution", "dividend_adjustment")),
    (8, ("type",)),
    (9, ("behavior_type",)),
    (10, ("seniority",)),
    (11, ("instrument_type", "model_key", "pricing_mode", "account_type")),
    (13, ("schema_version",)),
)


def _build_quoted_trigger_map() -> dict[str, tuple[int, ...]]:
    mapping: dict[str, list[int]] = {}
    for pattern_index, tokens in _QUOTED_TRIGGER_SPECS:
        for token in tokens:
            mapping.setdefault(token, []).append(pattern_index)
    return {token: tuple(indices) for token, indices in mapping.items()}


_QUOTED_TRIGGER_MAP = _build_quoted_trigger_map()

BINDING_FORBIDDEN = (
    ForbiddenPattern(
        "binding bypasses canonical instrument envelope",
        re.compile(r"serde_json::from_(?:str|value)\s*::\s*<\s*InstrumentJson\s*>"),
        re.compile(r"InstrumentJson"),
        prefilter_all=("InstrumentJson", "serde_json::from_"),
    ),
    ForbiddenPattern(
        "binding bypasses canonical instrument envelope",
        re.compile(
            r"(?:let|const)\s+[A-Za-z_]\w*\s*:\s*InstrumentJson\s*=\s*"
            r"serde_json::from_(?:str|value)\s*\("
        ),
        re.compile(r"InstrumentJson"),
        prefilter_all=("InstrumentJson", "serde_json::from_"),
    ),
)


RETIRED_PATHS = (
    ROOT / "scripts/sync_instrument_schema_overrides.py",
    ROOT / "scripts/golden/migrate_v1_to_v2.py",
    ROOT / "finstack-quant/calibration/schemas/calibration/2",
    ROOT / "finstack-quant/calibration/schemas/calibration/3",
    ROOT / "finstack-quant/calibration/schemas/calibration/4",
)


def _walk_files(
    roots: tuple[Path, ...],
    suffixes: set[str],
    excluded_parts: set[str],
) -> list[Path]:
    """Return files below ``roots`` with a listed suffix, outside every exclusion.

    A file is excluded when any component of its repository-relative path is in
    ``excluded_parts`` or the path lies under ``EXCLUDED_PREFIXES``. Excluded
    directories are pruned instead of walked, so ``target/`` and
    ``node_modules/`` cost nothing.
    """
    excluded_prefixes = tuple(prefix.parts for prefix in EXCLUDED_PREFIXES)

    def excluded(parts: tuple[str, ...]) -> bool:
        return any(part in excluded_parts for part in parts) or any(
            parts[: len(prefix)] == prefix for prefix in excluded_prefixes
        )

    files: set[Path] = set()
    for root in roots:
        if root.is_file():
            if root.suffix in suffixes and not excluded(root.relative_to(ROOT).parts):
                files.add(root)
            continue
        for directory, subdirectories, names in os.walk(root):
            directory_path = Path(directory)
            directory_parts = directory_path.relative_to(ROOT).parts
            subdirectories[:] = [name for name in subdirectories if not excluded((*directory_parts, name))]
            for name in names:
                path = directory_path / name
                if path.suffix in suffixes and not excluded((*directory_parts, name)) and path.is_file():
                    files.add(path)
    return sorted(files)


def source_files() -> list[Path]:
    """Return deterministic production and direct-consumer source files."""
    return _walk_files(SOURCE_ROOTS, SOURCE_SUFFIXES, EXCLUDED_PARTS)


def contract_files() -> list[Path]:
    """Return every text artifact that can carry or document a JSON contract."""
    return _walk_files(CONTRACT_ROOTS, CONTRACT_SUFFIXES, CONTRACT_EXCLUDED_PARTS)


def line_number(contents: str, offset: int) -> int:
    """Convert a character offset to a one-based line number."""
    return contents.count("\n", 0, offset) + 1


def matching_attribute_open(contents: str, close_index: int) -> int | None:
    """Return the opening bracket matching one attribute's closing bracket."""
    depth = 0
    for index in range(close_index, -1, -1):
        if contents[index] == "]":
            depth += 1
        elif contents[index] == "[":
            depth -= 1
            if depth == 0:
                return index
    return None


def preceding_attributes(contents: str, declaration_start: int) -> tuple[str, ...]:
    """Collect contiguous Rust attributes immediately before a declaration."""
    ranges: list[tuple[int, int]] = []
    cursor = declaration_start - 1
    while cursor >= 0:
        while cursor >= 0 and contents[cursor].isspace():
            cursor -= 1
        if cursor < 0 or contents[cursor] != "]":
            break
        open_index = matching_attribute_open(contents, cursor)
        if open_index is None:
            break
        hash_index = open_index - 1
        while hash_index >= 0 and contents[hash_index].isspace():
            hash_index -= 1
        if hash_index < 0 or contents[hash_index] != "#":
            break
        ranges.append((hash_index, cursor + 1))
        cursor = hash_index - 1
    ranges.reverse()
    return tuple(contents[start:end] for start, end in ranges)


_RUST_ENUM_PATTERN = re.compile(r"\b(?:pub(?:\([^)]*\))?\s+)?enum\s+(?P<name>[A-Za-z_]\w*)")
_RUST_FIELD_PATTERN = re.compile(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?(?P<name>[A-Za-z_]\w*)\s*:")
_RENAME_ALL_SNAKE = re.compile(r'rename_all\s*=\s*"snake_case"')
_UNTAGGED = re.compile(r"\buntagged\b")
_TRY_FROM = re.compile(r"\btry_from\s*=")
_INTO = re.compile(r"\binto\s*=")
_OPTIONAL_WIRE_ADAPTER = re.compile(r'wire::optional_[A-Za-z0-9_]+(?:"|\b)')
_SERDE_DEFAULT = re.compile(r"serde\s*\([^\]]*\bdefault\b")
_BOUNDED_ADAPTER_PAIRS = {
    "deserialize_positive_f64": "serialize_positive_f64",
    "deserialize_non_negative_f64": "serialize_non_negative_f64",
    "deserialize_closed_unit_interval_f64": "serialize_closed_unit_interval_f64",
    "deserialize_open_unit_interval_f64": "serialize_open_unit_interval_f64",
    "deserialize_correlation": "serialize_correlation",
    "deserialize_optional_positive_f64": "serialize_optional_positive_f64",
}
_BOUNDED_ADAPTER_PATTERNS = tuple(
    (
        deserialize_name,
        serialize_name,
        re.compile(rf"\b{re.escape(deserialize_name)}\b"),
        re.compile(rf"\b{re.escape(serialize_name)}\b"),
    )
    for deserialize_name, serialize_name in _BOUNDED_ADAPTER_PAIRS.items()
)


def _serde_enum_naming_in_contents(relative: str, contents: str) -> tuple[list[str], set[tuple[str, str]]]:
    if "enum" not in contents or "Serialize" not in contents or "Deserialize" not in contents:
        return [], set()
    findings: list[str] = []
    reviewed: set[tuple[str, str]] = set()
    for match in _RUST_ENUM_PATTERN.finditer(contents):
        attributes = " ".join(preceding_attributes(contents, match.start()))
        if "Serialize" not in attributes or "Deserialize" not in attributes:
            continue

        identity = (relative, match.group("name"))
        has_snake_case = _RENAME_ALL_SNAKE.search(attributes) is not None
        is_untagged = _UNTAGGED.search(attributes) is not None
        uses_wire_type = _TRY_FROM.search(attributes) is not None and _INTO.search(attributes) is not None
        canonical = has_snake_case or is_untagged or uses_wire_type

        if identity in ENUM_NAMING_EXCEPTIONS:
            if canonical:
                findings.append(
                    f"{relative}:{line_number(contents, match.start())}: "
                    f"stale serde enum naming exception for {identity[1]}"
                )
            else:
                reviewed.add(identity)
            continue
        if canonical:
            continue

        findings.append(
            f"{relative}:{line_number(contents, match.start())}: "
            f"serde enum {identity[1]} lacks canonical snake_case naming"
        )
    return findings, reviewed


def serde_enum_naming_findings(files: list[Path]) -> list[str]:
    """Reject persisted enums without an explicit, reviewed wire naming rule."""
    findings: list[str] = []
    reviewed: set[tuple[str, str]] = set()
    for path in files:
        if path.suffix != ".rs":
            continue
        contents = path.read_text(encoding="utf-8")
        relative = path.relative_to(ROOT).as_posix()
        file_findings, file_reviewed = _serde_enum_naming_in_contents(relative, contents)
        findings.extend(file_findings)
        reviewed.update(file_reviewed)

    for relative, name in sorted(ENUM_NAMING_EXCEPTIONS.keys() - reviewed):
        findings.append(f"stale serde enum naming exception: {relative}:{name}")
    return findings


def _optional_wire_adapter_in_contents(relative: str, contents: str) -> list[str]:
    if "wire::optional_" not in contents:
        return []
    findings: list[str] = []
    for match in _RUST_FIELD_PATTERN.finditer(contents):
        attributes = " ".join(preceding_attributes(contents, match.start()))
        if _OPTIONAL_WIRE_ADAPTER.search(attributes) is None:
            continue
        if _SERDE_DEFAULT.search(attributes) is not None:
            continue
        findings.append(
            f"{relative}:{line_number(contents, match.start())}: optional wire adapter "
            f"for {match.group('name')} lacks a serde default"
        )
    return findings


def optional_wire_adapter_findings(files: list[Path]) -> list[str]:
    """Reject optional serde adapters that accidentally require omitted fields."""
    findings: list[str] = []
    for path in files:
        if path.suffix != ".rs":
            continue
        contents = path.read_text(encoding="utf-8")
        relative = path.relative_to(ROOT).as_posix()
        findings.extend(_optional_wire_adapter_in_contents(relative, contents))
    return findings


def _asymmetric_bounded_adapter_in_contents(relative: str, contents: str) -> list[str]:
    if "deserialize_" not in contents or not any(name in contents for name in _BOUNDED_ADAPTER_PAIRS):
        return []
    findings: list[str] = []
    for match in _RUST_FIELD_PATTERN.finditer(contents):
        attributes = " ".join(preceding_attributes(contents, match.start()))
        for deserialize_name, serialize_name, deserialize_pattern, serialize_pattern in _BOUNDED_ADAPTER_PATTERNS:
            if deserialize_pattern.search(attributes) is None or serialize_pattern.search(attributes) is not None:
                continue
            findings.append(
                f"{relative}:{line_number(contents, match.start())}: bounded numeric adapter "
                f"for {match.group('name')} uses {deserialize_name} without {serialize_name}"
            )
    return findings


def asymmetric_bounded_adapter_findings(files: list[Path]) -> list[str]:
    """Reject bounded numeric fields that validate only while deserializing."""
    findings: list[str] = []
    for path in files:
        if path.suffix != ".rs":
            continue
        contents = path.read_text(encoding="utf-8")
        relative = path.relative_to(ROOT).as_posix()
        findings.extend(_asymmetric_bounded_adapter_in_contents(relative, contents))
    return findings


def schema_artifacts() -> list[Path]:
    """Return every checked-in generated JSON Schema artifact, sorted."""
    return sorted(ROOT.glob("finstack-quant/*/schemas/**/*.schema.json"))


def _positional_schema_name_findings_one(path: Path, document: dict) -> list[str]:
    findings: list[str] = []
    names = set(document.get("$defs", {}))
    for name in sorted(names):
        stem = name.rstrip("0123456789")
        if stem != name and stem in names:
            findings.append(
                f"{path.relative_to(ROOT)}: positional `$defs` name {name!r} collides "
                f"with {stem!r}; rename one with #[schemars(rename = ...)]"
            )
    return findings


def positional_schema_name_findings(artifacts: list[tuple[Path, dict]]) -> list[str]:
    """Reject `$defs` names that schemars disambiguated with a positional digit.

    Two Rust types sharing a name make schemars emit `Foo` and `Foo2`. Which
    one gets the suffix depends on visit order, so the name is unstable across
    unrelated edits and a cached tool schema silently starts describing the
    other type. Give one of the two an explicit `#[schemars(rename = "...")]`.

    Only a trailing digit whose stem is *also* a definition in the same
    artifact is a collision, so genuine names such as `Iso4217` or `Sha256`
    stay legal.
    """
    findings: list[str] = []
    for path, document in artifacts:
        findings.extend(_positional_schema_name_findings_one(path, document))
    return findings


def _collect_accepted_string_values(document: object, values: set[str]) -> None:
    if isinstance(document, dict):
        constant = document.get("const")
        if isinstance(constant, str):
            values.add(constant)
        enumeration = document.get("enum")
        if isinstance(enumeration, list):
            for entry in enumeration:
                if isinstance(entry, str):
                    values.add(entry)
        for value in document.values():
            if isinstance(value, (dict, list)):
                _collect_accepted_string_values(value, values)
    elif isinstance(document, list):
        for value in document:
            if isinstance(value, (dict, list)):
                _collect_accepted_string_values(value, values)


def _accepted_string_values(document: object) -> set[str]:
    """Collect every string an artifact accepts via `const` or `enum`."""
    values: set[str] = set()
    _collect_accepted_string_values(document, values)
    return values


# A backticked literal in a description that matches an accepted value once
# separators are removed, but is not itself accepted. Case is significant so
# that prose citing a Rust variant name (`ZSpread` for the wire's `z_spread`)
# stays legal; only separator spellings are treated as typos.
_DOC_LITERAL = re.compile(r"`([A-Za-z0-9][A-Za-z0-9_/.\-]{1,40})`")
_FOLD_TRANS = str.maketrans("", "", "/_.-")


def _fold_separators(value: str) -> str:
    return value.translate(_FOLD_TRANS)


def _misspelled_literals(
    node: object, accepted: set[str], by_folded: dict[str, str], reported: set[tuple[str, str]]
) -> None:
    """Collect backticked literals that differ from an accepted value by separators alone."""
    if isinstance(node, dict):
        description = node.get("description")
        if isinstance(description, str) and "`" in description:
            for literal in _DOC_LITERAL.findall(description):
                if literal in accepted:
                    continue
                match = by_folded.get(literal.translate(_FOLD_TRANS))
                if match is not None and match != literal:
                    reported.add((literal, match))
        for value in node.values():
            if isinstance(value, (dict, list)):
                _misspelled_literals(value, accepted, by_folded, reported)
    elif isinstance(node, list):
        for value in node:
            if isinstance(value, (dict, list)):
                _misspelled_literals(value, accepted, by_folded, reported)


def _undeclared_enum_spelling_findings_one(path: Path, document: dict) -> list[str]:
    accepted = _accepted_string_values(document)
    by_folded: dict[str, str] = {}
    for value in sorted(accepted):
        by_folded.setdefault(value.translate(_FOLD_TRANS), value)

    reported: set[tuple[str, str]] = set()
    _misspelled_literals(document, accepted, by_folded, reported)
    return [
        f"{path.relative_to(ROOT)}: description advertises {literal!r} but the artifact only accepts {match!r}"
        for literal, match in sorted(reported)
    ]


def undeclared_enum_spelling_findings(artifacts: list[tuple[Path, dict]]) -> list[str]:
    """Reject descriptions that advertise a value the same artifact rejects.

    A schema whose prose promises `act/360` while its `const` set only holds
    `act_360` is self-contradicting: a reader — human or model — copies the
    documented spelling and is rejected at the door.
    """
    findings: list[str] = []
    for path, document in artifacts:
        findings.extend(_undeclared_enum_spelling_findings_one(path, document))
    return findings


def _reference_blind(node: object) -> object:
    """Structural signature that ignores every `$ref` target.

    Artifacts differ in whether shared definitions are externalized, so the same
    definition legitimately appears with local and published references. Blanking
    the target compares meaning rather than reference style.
    """
    if isinstance(node, dict):
        return {key: ("<ref>" if key == "$ref" else _reference_blind(value)) for key, value in node.items()}
    if isinstance(node, list):
        return [_reference_blind(value) for value in node]
    return node


def _schema_signature(node: object) -> object:
    """Hashable structural signature isomorphic to canonical reference-blind JSON."""
    if isinstance(node, dict):
        return (
            "D",
            tuple(
                sorted(
                    (key, (str, "<ref>") if key == "$ref" else _schema_signature(value)) for key, value in node.items()
                )
            ),
        )
    if isinstance(node, list):
        return ("L", tuple(_schema_signature(value) for value in node))
    if isinstance(node, float):
        return (float, repr(node))
    return (type(node), node)


def _format_conflicting_definitions(bodies: dict[str, dict[object, list[str]]]) -> list[str]:
    findings: list[str] = []
    for name, signatures in sorted(bodies.items()):
        if len(signatures) < 2:
            continue
        owners = "; ".join(sorted(files[0] for files in signatures.values()))
        findings.append(
            f"`$defs` name {name!r} describes {len(signatures)} different types "
            f"({owners}): rename all but one with #[schemars(rename = ...)]"
        )
    return findings


def conflicting_schema_definition_findings(artifacts: list[tuple[Path, dict]]) -> list[str]:
    """Reject one `$defs` name standing for two different types across artifacts.

    A consumer that caches `Severity` from one artifact and applies it to
    another gets a silently wrong contract.
    """
    bodies: dict[str, dict[object, list[str]]] = {}
    for path, document in artifacts:
        relative = path.relative_to(ROOT).as_posix()
        for name, body in document.get("$defs", {}).items():
            signature = _schema_signature(body)
            bodies.setdefault(name, {}).setdefault(signature, []).append(relative)
    return _format_conflicting_definitions(bodies)


def is_explicit_rejection_test(contents: str, match: re.Match[str]) -> bool:
    """Return whether a retired spelling is intentionally tested for rejection."""
    line_start = contents.rfind("\n", 0, match.start()) + 1
    line_end = contents.find("\n", match.end())
    if line_end == -1:
        line_end = len(contents)
    if SCHEMA_REJECTION_MARKER in contents[line_start:line_end]:
        return True

    rust_test_start = contents.rfind("#[test]", 0, match.start())
    if rust_test_start == -1:
        return False
    return SCHEMA_REJECTION_MARKER in contents[rust_test_start : match.start()]


def _has_malformed_name_fragment(contents: str) -> bool:
    return any(needle in contents for needle in _MALFORMED_NAME_NEEDLES)


def _single_pattern_findings(
    relative: Path,
    contents: str,
    forbidden: ForbiddenPattern,
    *,
    skip_rejection_tests: bool,
) -> list[str]:
    findings: list[str] = []
    for match in forbidden.finditer(contents):
        if skip_rejection_tests and is_explicit_rejection_test(contents, match):
            continue
        findings.append(f"{relative}:{line_number(contents, match.start())}: {forbidden.label}: {match.group(0)!r}")
    return findings


def _pattern_findings(
    path: Path,
    contents: str,
    patterns: tuple[ForbiddenPattern, ...],
    *,
    skip_rejection_tests: bool,
) -> list[str]:
    """Return one diagnostic per match of ``patterns`` in one file's contents."""
    relative = path.relative_to(ROOT)
    findings: list[str] = []
    for forbidden in patterns:
        findings.extend(
            _single_pattern_findings(relative, contents, forbidden, skip_rejection_tests=skip_rejection_tests)
        )
    return findings


def _source_contents_findings(path: Path, contents: str) -> tuple[list[str], list[str]]:
    relative = path.relative_to(ROOT)
    findings: list[str] = []
    retired_symbol_findings: list[str] = []
    for index, forbidden in enumerate(FORBIDDEN):
        if index == _FORBIDDEN_ABBREV_IDX:
            has_suffix = any(token in contents for token in _ABBREV_SUFFIX_TOKENS)
            if has_suffix:
                hits = _single_pattern_findings(relative, contents, forbidden, skip_rejection_tests=True)
            elif any(token in contents for token in _ABBREV_EXACT_TOKENS):
                hits = [
                    f"{relative}:{line_number(contents, match.start())}: {forbidden.label}: {match.group(0)!r}"
                    for match in _ABBREV_EXACT_RE.finditer(contents)
                    if not is_explicit_rejection_test(contents, match)
                ]
            else:
                hits = []
        else:
            hits = _single_pattern_findings(relative, contents, forbidden, skip_rejection_tests=True)
            if index == _FORBIDDEN_RETIRED_SYMBOL_IDX:
                retired_symbol_findings = hits
        findings.extend(hits)
    if path.is_relative_to(ROOT / "finstack-quant-py/src") or path.is_relative_to(ROOT / "finstack-quant-wasm/src"):
        findings.extend(_pattern_findings(path, contents, BINDING_FORBIDDEN, skip_rejection_tests=False))
    return findings, retired_symbol_findings


def _contract_contents_findings(
    path: Path,
    contents: str,
    *,
    shared_retired_symbols: list[str] | None = None,
) -> list[str]:
    relative = path.relative_to(ROOT)
    per_pattern: list[list[str]] = [[] for _ in DIRECT_CONSUMER_FORBIDDEN]

    for pattern_index in _CONTRACT_NON_QUOTED_INDICES:
        if pattern_index == _CONTRACT_RETIRED_SYMBOL_IDX and shared_retired_symbols is not None:
            per_pattern[pattern_index] = shared_retired_symbols
            continue
        forbidden = DIRECT_CONSUMER_FORBIDDEN[pattern_index]
        if pattern_index == _CONTRACT_MALFORMED_NAME_IDX:
            if not _has_malformed_name_fragment(contents):
                continue
            for match in forbidden.expression.finditer(contents):
                if is_explicit_rejection_test(contents, match):
                    continue
                per_pattern[pattern_index].append(
                    f"{relative}:{line_number(contents, match.start())}: {forbidden.label}: {match.group(0)!r}"
                )
        else:
            per_pattern[pattern_index] = _single_pattern_findings(
                relative, contents, forbidden, skip_rejection_tests=True
            )

    if '"' in contents:
        last_end = [0] * len(DIRECT_CONSUMER_FORBIDDEN)
        for token_match in _QUOTED_TOKEN.finditer(contents):
            token = token_match.group(1)
            indices = _QUOTED_TRIGGER_MAP.get(token)
            suffix_match = token.endswith(("_ccy", "_bps"))
            if indices is None and not suffix_match:
                continue
            pos = token_match.start()
            start = pos - 1 if pos > 0 and contents[pos - 1] == "\\" else pos
            candidate_indices: tuple[int, ...]
            if indices is None:
                candidate_indices = (_CONTRACT_RETIRED_KEY_IDX,)
            elif suffix_match and _CONTRACT_RETIRED_KEY_IDX not in indices:
                candidate_indices = (_CONTRACT_RETIRED_KEY_IDX, *indices)
            else:
                candidate_indices = indices
            for pattern_index in candidate_indices:
                if start < last_end[pattern_index]:
                    continue
                forbidden = DIRECT_CONSUMER_FORBIDDEN[pattern_index]
                exact = forbidden.expression.match(contents, start)
                if exact is None:
                    continue
                last_end[pattern_index] = exact.end()
                if is_explicit_rejection_test(contents, exact):
                    continue
                per_pattern[pattern_index].append(
                    f"{relative}:{line_number(contents, exact.start())}: {forbidden.label}: {exact.group(0)!r}"
                )

    findings: list[str] = []
    for bucket in per_pattern:
        findings.extend(bucket)
    return findings


def source_file_findings(path: Path) -> list[str]:
    """Return the forbidden production patterns in one source file."""
    contents = path.read_text(encoding="utf-8")
    findings, _ = _source_contents_findings(path, contents)
    return findings


def contract_file_findings(path: Path) -> list[str]:
    """Return the forbidden direct-consumer patterns in one contract-bearing file."""
    contents = path.read_text(encoding="utf-8")
    return _contract_contents_findings(path, contents)


def _scan_batch_worker(
    batch: list[tuple[int, Path, bool, bool, bool]],
) -> tuple[
    list[tuple[int, list[str]]],
    list[tuple[int, list[str]]],
    set[tuple[str, str]],
    list[tuple[int, list[str]]],
    list[tuple[int, list[str]]],
    list[tuple[int, list[str]]],
    list[tuple[int, list[str]]],
    list[tuple[int, list[str]]],
    dict[str, dict[bytes, str]],
]:
    """Scan a batch of unique paths from one UTF-8 read each, minimizing IPC overhead."""
    src_out: list[tuple[int, list[str]]] = []
    enum_out: list[tuple[int, list[str]]] = []
    enum_reviewed: set[tuple[str, str]] = set()
    opt_out: list[tuple[int, list[str]]] = []
    bnd_out: list[tuple[int, list[str]]] = []
    con_out: list[tuple[int, list[str]]] = []
    pos_out: list[tuple[int, list[str]]] = []
    spell_out: list[tuple[int, list[str]]] = []
    defs_bodies: dict[str, dict[bytes, str]] = {}

    for idx, path, is_source, is_contract, is_schema in batch:
        contents = path.read_text(encoding="utf-8")
        relative = path.relative_to(ROOT).as_posix()

        shared_retired_symbols: list[str] | None = None
        if is_source:
            src_findings, shared_retired_symbols = _source_contents_findings(path, contents)
            if src_findings:
                src_out.append((idx, src_findings))
            if path.suffix == ".rs":
                enum_findings, reviewed = _serde_enum_naming_in_contents(relative, contents)
                if enum_findings:
                    enum_out.append((idx, enum_findings))
                if reviewed:
                    enum_reviewed.update(reviewed)
                opt_findings = _optional_wire_adapter_in_contents(relative, contents)
                if opt_findings:
                    opt_out.append((idx, opt_findings))
                bnd_findings = _asymmetric_bounded_adapter_in_contents(relative, contents)
                if bnd_findings:
                    bnd_out.append((idx, bnd_findings))

        if is_contract:
            con_findings = _contract_contents_findings(path, contents, shared_retired_symbols=shared_retired_symbols)
            if con_findings:
                con_out.append((idx, con_findings))

        if is_schema:
            document = json.loads(contents)
            pos_findings = _positional_schema_name_findings_one(path, document)
            if pos_findings:
                pos_out.append((idx, pos_findings))
            spell_findings = _undeclared_enum_spelling_findings_one(path, document)
            if spell_findings:
                spell_out.append((idx, spell_findings))
            for name, body in document.get("$defs", {}).items():
                digest = hashlib.sha256(
                    json.dumps(_reference_blind(body), sort_keys=True, separators=(",", ":")).encode("utf-8")
                ).digest()
                by_sig = defs_bodies.setdefault(name, {})
                prev = by_sig.get(digest)
                if prev is None or relative < prev:
                    by_sig[digest] = relative

    return src_out, enum_out, enum_reviewed, opt_out, bnd_out, con_out, pos_out, spell_out, defs_bodies


def _flatten_indexed(buckets: list[tuple[int, list[str]]]) -> list[str]:
    if not buckets:
        return []
    buckets.sort(key=lambda item: item[0])
    return [line for _, lines in buckets for line in lines]


def main() -> int:
    """Report every forbidden residue and fail if any remains."""
    source_set = set(source_files())
    contract_set = set(contract_files())
    schema_set = set(schema_artifacts())
    all_paths = sorted(source_set | contract_set | schema_set)
    tasks = [
        (idx, path, path in source_set, path in contract_set, path in schema_set) for idx, path in enumerate(all_paths)
    ]

    workers = min(len(tasks), max(1, os.cpu_count() or 1))
    # Interleave sorted paths across workers so clustered large directories balance evenly.
    batches = [tasks[offset::workers] for offset in range(workers)] if workers > 1 else [tasks]

    src_buckets: list[tuple[int, list[str]]] = []
    enum_buckets: list[tuple[int, list[str]]] = []
    enum_reviewed: set[tuple[str, str]] = set()
    opt_buckets: list[tuple[int, list[str]]] = []
    bnd_buckets: list[tuple[int, list[str]]] = []
    con_buckets: list[tuple[int, list[str]]] = []
    pos_buckets: list[tuple[int, list[str]]] = []
    spell_buckets: list[tuple[int, list[str]]] = []
    defs_bodies: dict[str, dict[object, list[str]]] = {}

    if len(batches) <= 1:
        batch_results = [_scan_batch_worker(batch) for batch in batches]
    else:
        with ProcessPoolExecutor(max_workers=len(batches)) as pool:
            batch_results = list(pool.map(_scan_batch_worker, batches))

    for src_b, enum_b, reviewed_b, opt_b, bnd_b, con_b, pos_b, spell_b, defs_b in batch_results:
        src_buckets.extend(src_b)
        enum_buckets.extend(enum_b)
        enum_reviewed.update(reviewed_b)
        opt_buckets.extend(opt_b)
        bnd_buckets.extend(bnd_b)
        con_buckets.extend(con_b)
        pos_buckets.extend(pos_b)
        spell_buckets.extend(spell_b)
        for name, by_sig in defs_b.items():
            merged = defs_bodies.setdefault(name, {})
            for digest, rel in by_sig.items():
                owners = merged.setdefault(digest, [])
                if not owners or rel < owners[0]:
                    owners.insert(0, rel)

    enum_all = _flatten_indexed(enum_buckets)
    for relative, name in sorted(ENUM_NAMING_EXCEPTIONS.keys() - enum_reviewed):
        enum_all.append(f"stale serde enum naming exception: {relative}:{name}")

    findings: list[str] = [
        *_flatten_indexed(src_buckets),
        *enum_all,
        *_flatten_indexed(opt_buckets),
        *_flatten_indexed(bnd_buckets),
        *_flatten_indexed(con_buckets),
        *_flatten_indexed(pos_buckets),
        *_flatten_indexed(spell_buckets),
        *_format_conflicting_definitions(defs_bodies),
    ]

    findings.extend(f"retired path still exists: {path.relative_to(ROOT)}" for path in RETIRED_PATHS if path.exists())
    manifest = (ROOT / "scripts/generated-artifacts.txt").read_text(encoding="utf-8")
    if any(line.startswith("finstack-quant/") and "/schemas/" in line for line in manifest.splitlines()):
        findings.append("scripts/generated-artifacts.txt duplicates schema registry ownership")

    if findings:
        raise SystemExit("JSON/Serde residue check failed:\n" + "\n".join(findings))
    print("JSON/Serde production and direct-consumer residue check passed.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
