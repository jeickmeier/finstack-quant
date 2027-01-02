"""Pickle support across the binding surface.

Pickling is what makes `multiprocessing`, `joblib`, and `dask` usable: a result
object that cannot cross a process boundary forces quants back to raw JSON for
any fan-out. Every wrapper that can already round-trip through JSON reconstructs
via that same strict serde path, so there is no second state format to drift.
"""

from __future__ import annotations

import copy
import datetime
import importlib.util
import inspect
import json
from operator import attrgetter
from pathlib import Path
import pickle
import tomllib
from types import ModuleType
from typing import Any

from jsonschema import Draft202012Validator
import pytest

from finstack_quant import finstack_quant
from finstack_quant.core.dates import StubKind
from finstack_quant.models.factor.risk import StressAttribution
from finstack_quant.models.liquidity import ExecutionTrajectory, ImpactEstimate, LiquidationHorizon, LvarBangiaScalar
from tests.pickle_statement_fixtures import statement_pickle_values
from tests.pickle_value_fixtures import EXTRA_PICKLE_FACTORIES, RESULT_GETTERS


def _walk_classes() -> list[tuple[str, type]]:
    """Yield every exported class reachable from the compiled module tree."""
    seen_modules: set[int] = set()
    out: list[tuple[str, type]] = []

    def walk(module: ModuleType) -> None:
        if id(module) in seen_modules:
            return
        seen_modules.add(id(module))
        for name in module.__all__:
            obj = getattr(module, name)
            if inspect.ismodule(obj):
                walk(obj)
            elif inspect.isclass(obj):
                out.append((f"{module.__name__}.{name}", obj))

    walk(finstack_quant)
    return out


ROOT = Path(__file__).resolve().parents[2]
_VALUE_OPERATIONS = ("__eq__", "__lt__", "__le__", "__gt__", "__ge__", "__hash__", "to_json", "from_json")
# Computed liquidity outputs require their original inputs to establish financial
# consistency. Their export-only contract is tested in test_models_liquidity.
_OUTPUT_ONLY = frozenset({ExecutionTrajectory, ImpactEstimate, LiquidationHorizon, LvarBangiaScalar})


def _value_classes() -> dict[str, type]:
    """Collect owned data values from the wire contracts and native value protocols."""
    python = ROOT / "finstack-quant-py"
    parity = tomllib.loads((python / "parity_contract.toml").read_text(encoding="utf-8"))["parity"]["modules"]
    wire_hosts = tomllib.loads((python / "wire_host_types.toml").read_text(encoding="utf-8"))["host_types"]
    schema_types = json.loads((ROOT / "finstack-quant-wasm/wire-type-fields.json").read_text(encoding="utf-8"))
    wire_classes = {f"{module}.{name}" for module, entry in parity.items() for name in entry.get("types", {})}
    wire_classes.update(wire_hosts.values())

    values = {}
    for export, cls in _walk_classes():
        if cls in _OUTPUT_ONLY:
            continue
        if (
            export in wire_classes
            or cls.__name__ in schema_types
            or cls in EXTRA_PICKLE_FACTORIES
            or "__reduce__" in vars(cls)
            or any(operation in vars(cls) for operation in _VALUE_OPERATIONS)
        ):
            values[f"{cls.__module__}.{cls.__name__}"] = cls
    return values


def test_every_value_class_is_picklable() -> None:
    """A native value must supply a reducer; exceptions use Python's own reducer."""
    values = _value_classes()
    assert values
    missing = sorted(
        name
        for name, cls in values.items()
        if not callable(cls.__reduce__ if issubclass(cls, BaseException) else vars(cls).get("__reduce__"))
    )
    assert missing == []


def _load_wire_examples() -> ModuleType:
    """Reuse the fixture discovery used to prove the published wire host types."""
    spec = importlib.util.spec_from_file_location(
        "prove_python_wire_host_types", ROOT / "scripts/codegen/prove_python_wire_host_types.py"
    )
    assert spec is not None
    assert spec.loader is not None
    proof = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(proof)
    return proof


def _assert_pickle_state(value: object) -> None:
    payload = pickle.dumps(value, protocol=pickle.HIGHEST_PROTOCOL)
    restored = pickle.loads(payload)  # noqa: S301 - locally generated pickle
    owner = f"{type(value).__module__}.{type(value).__name__}"
    assert type(restored) is type(value), owner
    if callable(getattr(value, "to_json", None)):
        encoded = value.to_json()
        assert json.loads(restored.to_json()) == json.loads(encoded), owner
        if getter := RESULT_GETTERS.get(owner):
            decoded = type(value).from_json(encoded)
            assert type(decoded) is type(value), owner
            read = attrgetter(getter)
            assert read(decoded) == read(value), f"{owner}.{getter}"
    elif isinstance(value, BaseException):
        assert restored.args == value.args, owner
    elif type(value).__eq__ is not object.__eq__:
        assert restored == value, owner
    else:
        assert pickle.dumps(restored, protocol=pickle.HIGHEST_PROTOCOL) == payload, owner


def test_tail_breakdown_pickle_preserves_position_order() -> None:
    """An extracted tail row keeps its position IDs and usable table after pickle."""
    wire = (
        '{"n_scenarios":8,"confidence":0.75,'
        '"portfolio_tail_mean":-5.0,"var_threshold":-5.0,"n_tail_scenarios":2,"tail_mass":2.0,"position_ids":["P2","P1"],'
        '"position_contributions":['
        '{"position_id":"P2","avg_tail_pnl":-3.0,"tail_loss_share":0.6,"worst_scenario_pnl":-3.0},'
        '{"position_id":"P1","avg_tail_pnl":-2.0,"tail_loss_share":0.4,"worst_scenario_pnl":-2.0}],"tail_scenarios":['
        '{"scenario_index":1,"weight":1.0,"portfolio_pnl":-5.0,"position_pnls":[-3.0,-2.0]},'
        '{"scenario_index":0,"weight":1.0,"portfolio_pnl":-5.0,"position_pnls":[-3.0,-2.0]}]}'
    )
    # Equal unnamed losses must be in source-index order. The reversed
    # indices are valid for named scenarios ordered by their identifiers.
    with pytest.raises(ValueError, match="stress tail order"):
        StressAttribution.from_json(wire)
    labeled = json.loads(wire)
    labeled["tail_scenarios"][0]["scenario_id"] = "a"
    labeled["tail_scenarios"][1]["scenario_id"] = "b"
    attribution = StressAttribution.from_json(json.dumps(labeled))
    breakdown = attribution.tail_scenarios[0]
    restored = pickle.loads(pickle.dumps(breakdown, protocol=pickle.HIGHEST_PROTOCOL))  # noqa: S301
    assert restored.position_ids == breakdown.position_ids == ["P2", "P1"]
    assert restored.position_pnls == [-3.0, -2.0]
    assert restored.to_arrow().column_names() == ["position_id", "pnl"]


def test_value_class_examples_round_trip(monkeypatch: pytest.MonkeyPatch) -> None:
    """Round-trip executable examples and assert every value class has a sample."""
    monkeypatch.chdir(ROOT)
    proof = _load_wire_examples()
    registry, refs, examples, nested = proof.load_definitions()
    statement_samples = {type(value): value for value in statement_pickle_values()}
    missing = []
    classes = _value_classes()
    assert RESULT_GETTERS.keys() <= classes.keys()
    for name, cls in sorted(classes.items()):
        if issubclass(cls, BaseException):
            samples = [cls("pickle example")]
        elif cls in statement_samples:
            samples = [statement_samples[cls]]
        elif cls in EXTRA_PICKLE_FACTORIES:
            samples = [EXTRA_PICKLE_FACTORIES[cls]()]
        elif callable(getattr(cls, "example", None)):
            samples = [cls.example()]
        else:
            samples = [value for value in proof.instances(cls, examples.get(cls.__name__, [])) if type(value) is cls]
            if not samples and hasattr(cls, "from_json") and cls.__name__ in refs:
                definition = refs[cls.__name__][0][1]
                validator = Draft202012Validator({"$ref": definition}, registry=registry)
                samples = proof.instances(
                    cls, [value for value in nested if validator.is_valid(value)][: proof.MAX_INSTANCES]
                )
        if not samples:
            missing.append(name)
        for value in samples:
            assert type(value) is cls, name
            _assert_pickle_state(value)
    assert missing == [], f"Missing executable pickle examples: {missing}"


class TestRoundTrips:
    """Behavioural checks on representative types from several domains."""

    @staticmethod
    def _assert_round_trip(obj: Any) -> None:
        restored = pickle.loads(pickle.dumps(obj))  # noqa: S301
        assert type(restored) is type(obj)
        assert json.loads(restored.to_json()) == json.loads(obj.to_json())

    def test_method_enum_round_trips(self) -> None:
        """Every unit-enum constant reconstructs through pickle."""
        from finstack_quant.portfolio import (
            Inequality,
            MissingMetricPolicy,
            TradeDirection,
            TradeType,
            WeightingScheme,
        )
        from finstack_quant.scenarios import CurveKind, TenorMatchMode, TimeRollMode

        variants = (
            CurveKind.DISCOUNT,
            CurveKind.FORWARD,
            CurveKind.PAR_CDS,
            CurveKind.INFLATION,
            CurveKind.COMMODITY,
            TenorMatchMode.EXACT,
            TenorMatchMode.INTERPOLATE,
            TimeRollMode.WEEKENDS_ONLY_MODIFIED_FOLLOWING,
            TimeRollMode.CALENDAR_DAYS,
            WeightingScheme.VALUE_WEIGHT,
            WeightingScheme.NOTIONAL_WEIGHT,
            WeightingScheme.UNIT_SCALING,
            MissingMetricPolicy.ZERO,
            MissingMetricPolicy.EXCLUDE,
            MissingMetricPolicy.STRICT,
            Inequality.LE,
            Inequality.GE,
            Inequality.EQ,
            TradeDirection.BUY,
            TradeDirection.SELL,
            TradeDirection.HOLD,
            TradeType.EXISTING,
            TradeType.NEW_POSITION,
            TradeType.CLOSE_OUT,
        )
        for original in variants:
            restored = pickle.loads(pickle.dumps(original))  # noqa: S301
            assert type(restored) is type(original)
            assert restored == original
            assert hash(restored) == hash(original)
            assert str(restored) == str(original)
            assert repr(restored) == repr(original)

    def test_fx_pair_convention_reconstructs_ordered_pair(self) -> None:
        """Preserve base/quote orientation and the resulting forward-point conversion."""
        from finstack_quant.core.market_data import FxPairConvention

        original = FxPairConvention("USD", "JPY", 0.01)
        restored = pickle.loads(pickle.dumps(original))  # noqa: S301
        assert type(restored) is FxPairConvention
        assert (restored.base, restored.quote, restored.pip_size) == (
            original.base,
            original.quote,
            original.pip_size,
        )
        assert restored.rate_points(-10.0) == original.rate_points(-10.0)

    def test_correlated_bernoulli_reconstructs_distribution(self) -> None:
        """Preserve both marginals and recompute their joint distribution."""
        from finstack_quant.models.correlation import CorrelatedBernoulli

        original = CorrelatedBernoulli(0.05, 0.03, 0.3)
        restored = pickle.loads(pickle.dumps(original))  # noqa: S301
        assert type(restored) is CorrelatedBernoulli
        assert (restored.get_p1(), restored.get_p2(), restored.get_correlation()) == (
            original.get_p1(),
            original.get_p2(),
            original.get_correlation(),
        )
        assert restored.get_joint() == original.get_joint()

        deterministic = CorrelatedBernoulli(0.0, 0.5, None)
        restored = pickle.loads(pickle.dumps(deterministic))  # noqa: S301
        assert restored.get_correlation() is None
        assert restored.get_p2_given_x1() is None

    def test_latent_factor_spec_round_trips_and_rejects_unknown_fields(self) -> None:
        """Rebuild the tagged spec through its strict Rust decoder."""
        from finstack_quant.models.correlation import LatentFactorSpec

        spec = LatentFactorSpec.two_factor(0.15, 0.1, -0.2)
        self._assert_round_trip(spec)
        invalid = json.loads(spec.to_json())
        invalid["unknown_field"] = 0
        with pytest.raises(ValueError, match="unknown field"):
            LatentFactorSpec.from_json(json.dumps(invalid))

    def test_money(self) -> None:
        from finstack_quant.core.money import Money

        self._assert_round_trip(Money(1234.56, "USD"))

    def test_money_preserves_decimal_amount(self) -> None:
        """Money is Decimal-backed; a lossy hop would show up here first."""
        from decimal import Decimal

        from finstack_quant.core.money import Money

        original = Money.from_decimal(Decimal("1234.56"), "USD")
        restored = pickle.loads(pickle.dumps(original))  # noqa: S301
        assert restored.amount_decimal == original.amount_decimal
        assert restored == original

    def test_currency(self) -> None:
        from finstack_quant.core.currency import Currency

        self._assert_round_trip(Currency("EUR"))

    def test_typed_instrument(self) -> None:
        from finstack_quant.core.currency import Currency
        from finstack_quant.core.money import Money
        from finstack_quant.core.types import Rate
        from tests._bond_factory import make_fixed_bond

        bond = make_fixed_bond(
            "BOND-1",
            Money(1_000_000.0, Currency("USD")),
            Rate(0.05),
            datetime.date(2024, 1, 1),
            datetime.date(2034, 1, 1),
            StubKind.SHORT_FRONT,
            "USD-OIS",
        )
        self._assert_round_trip(bond)

    def test_statement_result(self) -> None:
        from finstack_quant.statements import Evaluator, ModelBuilder

        model = (
            ModelBuilder("pickle")
            .periods("2025Q1..Q2")
            .value("revenue", [("2025Q1", 100.0), ("2025Q2", 110.0)])
            .compute("cogs", "revenue * 0.4")
            .build()
        )
        result = Evaluator().evaluate(model)
        restored = pickle.loads(pickle.dumps(result))  # noqa: S301
        assert restored.node_count == result.node_count
        assert restored.num_periods == result.num_periods
        assert restored.get_scalar("cogs", "2025Q1") == result.get_scalar("cogs", "2025Q1")

    def test_valuation_result(self) -> None:
        from finstack_quant.core.currency import Currency
        from finstack_quant.core.market_data import MarketContext
        from finstack_quant.core.money import Money
        from finstack_quant.core.types import Rate
        from finstack_quant.valuations.instruments import price_instrument
        from tests._bond_factory import make_fixed_bond

        market_json = json.dumps({
            "schema_version": 1,
            "curves": [
                {
                    "type": "discount",
                    "id": "USD-OIS",
                    "base": "2024-01-01",
                    "day_count": "act_360",
                    "knot_points": [[0.0, 1.0], [5.0, 0.90], [10.0, 0.80]],
                    "interp_style": "monotone_convex",
                    "extrapolation": "extend",
                }
            ],
            "fx": None,
            "surfaces": [],
            "prices": {},
            "series": [],
            "inflation_indices": [],
            "dividends": [],
            "credit_indices": [],
            "fx_delta_vol_surfaces": [],
            "vol_cubes": [],
            "hierarchy": None,
        })
        bond = make_fixed_bond(
            "BOND-1",
            Money(1_000_000.0, Currency("USD")),
            Rate(0.05),
            datetime.date(2024, 1, 1),
            datetime.date(2034, 1, 1),
            StubKind.SHORT_FRONT,
            "USD-OIS",
        )
        market = MarketContext.from_json(market_json)
        result = price_instrument(bond, market, datetime.date(2024, 1, 1))
        restored = pickle.loads(pickle.dumps(result))  # noqa: S301
        assert restored.price == result.price
        assert restored.currency == result.currency


class TestCopySemantics:
    """`copy` is built on the same protocol, so it comes along for free."""

    def test_deepcopy_is_independent(self) -> None:
        """A frozen value type must not alias its source after a deep copy."""
        from finstack_quant.core.money import Money

        original = Money(999.99, "GBP")
        clone = copy.deepcopy(original)
        assert clone is not original
        assert clone == original


class TestMultiprocessing:
    """The reason pickle matters: results must survive a process boundary."""

    def test_result_survives_a_process_pool(self) -> None:
        import multiprocessing as mp

        from finstack_quant.core.money import Money

        # "spawn" re-imports the module in the child, which is the strict case
        # (and the default on macOS); "fork" can mask pickling bugs.
        ctx = mp.get_context("spawn")
        with ctx.Pool(1) as pool:
            out = pool.map(_double_money, [Money(10.0, "USD"), Money(20.0, "USD")])
        assert [m.amount for m in out] == pytest.approx([20.0, 40.0])
        assert all(str(m.currency) == "USD" for m in out)


def _double_money(m: Any) -> Any:
    """Top-level so the child process can import it (spawn pickles by name)."""
    return m * 2.0


def test_statement_enum_pickle_uses_the_public_variant_factory() -> None:
    from finstack_quant.statements import ForecastMethod, NodeType

    for value in (ForecastMethod.OVERRIDE, ForecastMethod.SEASONAL, NodeType.MIXED):
        restored = pickle.loads(pickle.dumps(value))  # noqa: S301
        assert type(restored) is type(value)
        assert restored == value


def test_small_wire_values_pickle_preserves_native_payloads() -> None:
    from finstack_quant.core.math import Compounding
    from finstack_quant.core.money import Money
    from finstack_quant.statements import NodeId
    from finstack_quant.valuations.instruments import CdsIndexParams, CdsTrancheParams, PriceExtras

    values = (
        NodeId("borrower.net-debt"),
        Compounding.from_json('{"periodic":5}'),
        CdsIndexParams.cdx_na_ig(42, 1, 100),
        CdsTrancheParams.gaussian_equity_tranche(
            "CDX.NA.IG", 42, Money(1000000, "USD"), datetime.date(2030, 6, 20), 500
        ),
        PriceExtras(explain=True, metric_pricing_overrides={"bump_config": {"rate_bump_bp": None}}),
    )
    for value in values:
        restored = pickle.loads(pickle.dumps(value))  # noqa: S301
        assert type(restored) is type(value)
        assert json.loads(restored.to_json()) == json.loads(value.to_json())

    serialized = json.loads(values[-1].to_json())
    assert serialized["metric_pricing_overrides"]["bump_config"]["rate_bump_bp"] is None
