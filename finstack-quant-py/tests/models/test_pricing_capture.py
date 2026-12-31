"""Behavioral contracts for host-visible observations of a single pricing run."""

from collections.abc import Awaitable, Iterator
import json
import pickle
import sys

import numpy as np
import pytest

from finstack_quant.models.capture import PathDataset, PricingCapture, with_path_chunks
from finstack_quant.models.monte_carlo import EuropeanPricer, LsmcPricer, MonteCarloResult, PathDependentPricer

CALL = {
    "spot": 100.0,
    "strike": 92.0,
    "rate": 0.04,
    "dividend_yield": 0.01,
    "volatility": 0.25,
    "time_to_expiry": 1.0,
    "option_type": "call",
}
GRID = {"type": "times", "times": [0.0, 0.2, 0.35, 1.0]}
ASIAN = {
    "time_grid": GRID,
    "averaging": "arithmetic",
    "fixings": [{"step": i, "multiplier": 1.0} for i in range(1, 4)],
    "history": [],
}
SAMPLE = {"mode": "sample", "seed": "17", "count": 3, "payoffs": True}


@pytest.mark.parametrize("parallel", [True, False])
def test_sample_matches_all_for_same_pricing_stream(parallel: bool) -> None:
    pricer = EuropeanPricer(10, 71, use_parallel=parallel, antithetic=False)
    ordinary = pricer.price_gbm(CALL, GRID, currency="USD")
    assert ordinary.capture is None
    assert ordinary.replay == {"type": "exact_gbm_european", "market": CALL}
    assert MonteCarloResult.from_json(ordinary.to_json()).replay == ordinary.replay
    result = pricer.price_gbm(CALL, GRID, capture=SAMPLE, currency="USD")
    all_paths = pricer.price_gbm(CALL, GRID, capture={"mode": "all", "payoffs": True}, currency="USD").capture.paths
    assert isinstance(result, MonteCarloResult)
    assert result.estimate.to_json() == ordinary.estimate.to_json()
    assert result.run == ordinary.run
    assert isinstance(result.capture, PricingCapture)
    assert result.capture.error is None
    assert result.capture.source is None
    assert result.capture.events == []
    paths = result.capture.paths
    assert isinstance(paths, PathDataset)
    assert "num_simulated_paths=10, capture=True" in repr(result)
    assert repr(result.capture) == "PricingCapture(paths=3, streamed_paths=0, nodes=0, events=0)"
    assert "retained=3, num_paths_total=10" in repr(paths)
    assert paths.num_paths_total == 10
    assert paths.as_of is None
    assert paths.simulation_factors == []
    assert paths.simulation_table().num_rows == 0
    assert not paths.is_complete()
    assert all_paths.is_complete()
    ids = [2, 3, 5]  # Pinned integer ranking for seed 17, population 10.
    outcomes = paths.outcomes_table().to_pandas()
    assert list(outcomes.path_id) == ids
    assert list(paths.points_table().to_pandas().path_id.unique()) == ids
    assert paths.path(0) is None
    for path_id in ids:
        path = paths.path(path_id)
        assert path == all_paths.path(path_id)
        assert path["times"] == GRID["times"]
        assert path["states"][0] == CALL["spot"]
        assert path["settlement"]["currency"] == "USD"
        assert path["payoffs"][-1] == float(path["settlement"]["amount"])
    assert np.array_equal(paths.to_numpy(), all_paths.to_numpy()[ids])
    assert paths.mask().all()
    assert paths.mask().shape == (3, 4)
    assert np.array_equal(paths.terminal_values(paths.factors[0]["name"]), paths.to_numpy()[:, -1, 0])
    assert paths.distribution["count"] == 3
    assert paths.distribution["population"] == "retained_paths"
    assert paths.distribution["currency"] == paths.currency == "USD"
    # Independent NumPy replay of Philox4x32-10 (seed 71, counters 0..9),
    # midpoint Box-Muller normals and exact GBM on GRID. USD PVs, linear
    # quantiles on retained paths 2, 3 and 5, and full-population mean.
    assert all_paths.outcomes_table().to_pandas().pv.tolist() == pytest.approx(
        [
            8.638136160473167,
            1.4764425672388275,
            4.8894021528710025,
            13.311123337210816,
            13.04494406819325,
            23.977861270638936,
            0.0,
            16.407721408066628,
            36.72891676972739,
            21.941704796655678,
        ],
        abs=1e-11,
    )
    assert paths.distribution["median"] == pytest.approx(13.311123337210816, abs=1e-11)
    assert paths.distribution["percentile_25"] == pytest.approx(9.10026274504091, abs=1e-11)
    assert paths.distribution["percentile_75"] == pytest.approx(18.644492303924876, abs=1e-11)
    assert result.estimate.mean.amount == pytest.approx(14.041625253107568, abs=1e-11)
    assert MonteCarloResult.from_json(result.to_json()).to_json() == result.to_json()
    assert pickle.loads(pickle.dumps(paths)).to_json() == paths.to_json()  # noqa: S301 - trusted round trip

    wire = json.loads(paths.to_json())
    wire["distribution"]["median"] = wire["distribution"]["max"] + 1.0
    with pytest.raises(ValueError, match="distribution"):
        PathDataset.from_json(json.dumps(wire))


def test_capture_and_dataset_views_share_frozen_parents() -> None:
    result = EuropeanPricer(10, seed=71, use_parallel=False, antithetic=False).price_gbm(
        CALL, GRID, capture=SAMPLE, currency="USD"
    )
    refs = sys.getrefcount(result)
    capture = result.capture
    again = result.capture
    assert sys.getrefcount(result) == refs + 2
    assert capture.to_json() == again.to_json()
    del again
    assert sys.getrefcount(result) == refs + 1
    del result

    restored = pickle.loads(pickle.dumps(capture))  # noqa: S301 - trusted in-process round trip
    refs = sys.getrefcount(capture)
    views = [capture.paths for _ in range(3)]
    assert sys.getrefcount(capture) == refs + len(views)
    del capture
    for view in views:
        assert view.to_json() == restored.paths.to_json()
        assert np.array_equal(view.to_numpy(), restored.paths.to_numpy())
    detached = pickle.loads(pickle.dumps(views[0]))  # noqa: S301 - trusted in-process round trip
    del views
    assert detached.outcomes_table().num_rows == SAMPLE["count"]


@pytest.mark.parametrize("change", ["initial_spot", "last_payoff", "group", "event_step", "column_name"])
def test_monte_carlo_result_rejects_inconsistent_nested_capture(change: str) -> None:
    result = EuropeanPricer(10, seed=71, use_parallel=False, antithetic=False).price_gbm(
        CALL, GRID, capture=SAMPLE, currency="USD"
    )
    wire = json.loads(result.to_json())
    path = wire["capture"]["paths"]["paths"][0]
    if change == "initial_spot":
        path["states"][0] += 1
    elif change == "last_payoff":
        path["payoffs"][-1] = None
    elif change == "group":
        path["group"] = result.estimate.num_paths
    elif change == "event_step":
        path["events"][0]["step"] = len(path["times"])
    else:
        path["outcomes"]["path_id"] = 0.0
    with pytest.raises(ValueError, match="path"):
        MonteCarloResult.from_json(json.dumps(wire))


@pytest.mark.parametrize("change", ["swap_pvs", "cash_amount", "discount", "scalar_pv"])
def test_restoration_reconciles_each_gbm_path_to_its_settlement(change: str) -> None:
    request = SAMPLE
    if change == "scalar_pv":
        request = {"mode": "all", "states": False, "events": False, "cashflows": False}
    result = EuropeanPricer(10, seed=71, use_parallel=False, antithetic=False).price_gbm(
        CALL, GRID, capture=request, currency="USD"
    )
    wire = json.loads(result.to_json())
    dataset = wire["capture"]["paths"]
    assert MonteCarloResult.from_json(result.to_json()).capture.paths.to_json() == result.capture.paths.to_json()
    assert PathDataset.from_json(json.dumps(dataset)).to_json() == result.capture.paths.to_json()
    first, second = dataset["paths"][:2]
    if change in {"swap_pvs", "scalar_pv"}:
        if change == "scalar_pv":
            assert not first["states"]
            assert not first["cashflows"]
        # Swapping two distinct PVs leaves the distribution and estimator intact.
        assert first["pv"] != second["pv"]
        first["pv"], second["pv"] = second["pv"], first["pv"]
    else:
        (payment,) = first["cashflows"]
        assert payment["component"] == "option"
        if change == "cash_amount":
            payment["amount"]["amount"] = "1.25"
        else:
            payment["discount_factor"] *= 0.95
    with pytest.raises(ValueError, match="invalid PathDataset JSON"):
        PathDataset.from_json(json.dumps(dataset))
    with pytest.raises(ValueError, match="invalid MonteCarloResult JSON"):
        MonteCarloResult.from_json(json.dumps(wire))


def test_projection_choices_preserve_missing_values_and_reject_invalid_selectors() -> None:
    pricer = EuropeanPricer(10, seed=71, use_parallel=False, antithetic=False)
    scalar = {"mode": "all", "states": False, "events": False, "cashflows": False}
    paths = pricer.price_gbm(CALL, GRID, capture=scalar, currency="USD").capture.paths
    assert paths.is_complete()
    assert paths.outcomes_table().num_rows == 10
    assert paths.points_table().num_rows == paths.cashflows_table().num_rows == paths.events_table().num_rows == 0
    with pytest.raises(ValueError, match="states"):
        paths.to_numpy()
    with pytest.raises(ValueError, match="state"):
        paths.terminal_values()
    with pytest.raises(TypeError):
        paths.path(True)
    with pytest.raises(TypeError):
        paths.terminal_values(False)
    with pytest.raises(IndexError):
        paths.terminal_values(1)
    with pytest.raises(KeyError):
        paths.terminal_values("unknown")
    with pytest.raises(ValueError, match="seed"):
        pricer.price_gbm(CALL, GRID, capture={"mode": "sample", "count": 1}, currency="USD")


def test_arrow_projections_share_ids_and_preserve_missing_legs() -> None:
    pytest.importorskip("pyarrow")
    paths = (
        EuropeanPricer(10, seed=71, use_parallel=False, antithetic=False)
        .price_gbm(CALL, GRID, capture=SAMPLE, currency="USD")
        .capture.paths
    )
    outcomes = paths.outcomes_table()
    arrow = outcomes.to_pyarrow()
    assert arrow.column("path_id").to_pylist() == outcomes.to_polars()["path_id"].to_list()
    assert arrow.column("partner").null_count == len(outcomes.to_pandas())


def test_pair_membership_and_sobol_replicates_use_physical_ids() -> None:
    pricer = PathDependentPricer(5, seed=7, antithetic=True, use_parallel=False)
    price = pricer.price_asian(CALL, ASIAN, capture=SAMPLE, currency="USD")
    assert price.estimate.num_paths == 5
    assert price.estimate.num_simulated_paths == 10
    frame = price.capture.paths.outcomes_table().to_pandas()
    assert list(frame.path_id) == [2, 3, 5]
    assert list(frame.partner) == [3, 2, 4]
    assert list(frame.group) == [1, 1, 2]
    assert list(frame.antithetic) == [False, True, True]
    sobol = PathDependentPricer(
        sobol={"replicates": 3, "points_per_replicate": 4, "construction": "chronological", "seed": "9"}
    )
    result = sobol.price_asian(CALL, ASIAN, capture={"mode": "all"}, currency="USD")
    assert result.estimate.stderr is None
    assert result.capture.paths.points_per_replicate == 4
    groups = result.capture.paths.outcomes_table().to_pandas()
    assert list(groups.replicate) == [i // 4 for i in range(12)]
    assert list(groups.group) == list(groups.replicate)
    assert groups.group.nunique() == result.estimate.num_paths
    assert list(groups.point_index) == [i % 4 for i in range(12)]


def test_stream_callback_failure_does_not_change_the_estimate_or_leak_scope() -> None:
    def reject(_block: PathDataset) -> None:
        raise ValueError("reject this block")

    pricer = EuropeanPricer(16, 71, False, False)
    result = with_path_chunks(reject, lambda: pricer.price_gbm(CALL, GRID, capture={"mode": "all"}, currency="USD"))
    assert "reject this block" in result.capture.error
    assert result.capture.paths is None
    after = pricer.price_gbm(CALL, GRID, capture={"mode": "all"}, currency="USD")
    assert after.capture.paths.is_complete()
    assert result.estimate.to_json() == after.estimate.to_json()


@pytest.mark.filterwarnings("error::RuntimeWarning")
def test_chunk_delivery_rejects_async_results_without_running_or_leaking_coroutines() -> None:
    pricer = EuropeanPricer(8, 71, False, False)
    seen = []

    def price() -> MonteCarloResult:
        return pricer.price_gbm(CALL, GRID, capture={"mode": "all"}, currency="USD")

    async def consume(block: PathDataset) -> None:
        seen.append(block)

    async def async_price() -> MonteCarloResult:
        return price()

    def wrapped_consumer(block: PathDataset) -> Awaitable[None]:
        return consume(block)

    def wrapped_price() -> Awaitable[MonteCarloResult]:
        return async_price()

    class Deferred:
        def __await__(self) -> Iterator[None]:
            raise AssertionError("An awaitable must never be polled during synchronous export")

    baseline = price()
    for callback in (consume, wrapped_consumer, lambda _b: Deferred()):
        result = with_path_chunks(callback, price)
        assert "on_chunk must be synchronous" in result.capture.error
        assert result.capture.streamed_paths == 0
        assert result.capture.paths is None
        assert result.estimate.to_json() == baseline.estimate.to_json()
    for deferred_price in (async_price, wrapped_price, Deferred):
        with pytest.raises(TypeError, match="price must be synchronous"):
            with_path_chunks(seen.append, deferred_price)
    assert not seen
    assert price().capture.paths.is_complete()


def test_chunk_delivery_rejects_generators_without_advancing_them() -> None:
    pricer = EuropeanPricer(8, 71, False, False)
    received = []

    def price() -> MonteCarloResult:
        return pricer.price_gbm(CALL, GRID, capture={"mode": "all"}, currency="USD")

    def consume(block: PathDataset) -> Iterator[int]:
        received.append(block)
        yield block.num_paths_total

    def deferred_price() -> Iterator[MonteCarloResult]:
        received.append("price")
        yield price()

    def wrapped_consumer(block: PathDataset) -> Iterator[int]:
        return consume(block)

    def wrapped_price() -> Iterator[MonteCarloResult]:
        return deferred_price()

    baseline = price()
    for callback in (consume, wrapped_consumer):
        result = with_path_chunks(callback, price)
        assert "on_chunk must be synchronous" in result.capture.error
        assert "generator" in result.capture.error
        assert result.capture.streamed_paths == 0
        assert result.capture.paths is None
        assert result.estimate.to_json() == baseline.estimate.to_json()
    for callback in (deferred_price, wrapped_price):
        with pytest.raises(TypeError, match=r"price must be synchronous.*generator"):
            with_path_chunks(received.append, callback)
    assert not received
    assert price().capture.paths.is_complete()


def test_nested_chunk_consumer_is_owned_by_one_pricing_call() -> None:
    outer = EuropeanPricer(10, 71, False, False)
    inner = EuropeanPricer(6, 1, False, False)
    received = []
    nested = []

    def price_inner() -> MonteCarloResult:
        return inner.price_gbm(CALL, GRID, capture={"mode": "all"}, currency="USD")

    def consume(block: PathDataset) -> None:
        received.append(block)
        assert price_inner().capture.paths.is_complete()
        result = with_path_chunks(nested.append, price_inner)
        assert result.capture.streamed_paths == 6
        assert result.capture.error is None

    result = with_path_chunks(consume, lambda: outer.price_gbm(CALL, GRID, capture={"mode": "all"}, currency="USD"))
    assert result.capture.error is None
    assert result.capture.streamed_paths == 10
    assert [item.outcomes_table().num_rows for item in received] == [10]
    assert [item.outcomes_table().num_rows for item in nested] == [6]
    assert PathDataset.from_json(received[0].to_json()).chunk_start == 0


def test_lsmc_exercise_today_has_no_physical_delivery() -> None:
    pricer = LsmcPricer({
        "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 8},
        "exercise_at_start": True,
        "training_paths": 2048,
        "num_paths": 2048,
        "seed": "42",
        "antithetic": True,
        "use_parallel": False,
        "basis_degree": 2,
        "rank_tolerance": 1e-10,
        "max_iterations": 100,
        "currency": "USD",
    })
    put = {**CALL, "option_type": "put", "spot": 10.0, "strike": 100.0, "rate": 0.05, "dividend_yield": 0.0}
    blocks = []
    result = with_path_chunks(blocks.append, lambda: pricer.price_american(put, capture={"mode": "all"}))
    assert result.exercised_at_start
    assert result.estimate.mean.amount == 90.0
    assert result.capture.error is None
    assert result.capture.streamed_paths == 0
    assert result.capture.paths is None
    assert not blocks
    (decision,) = result.capture.events
    assert decision["kind"] == "exercise"
    assert decision["step"] == 0
    assert decision["exercise"] == 90.0
    assert decision["continuation"] < decision["exercise"]
    assert type(result).from_json(result.to_json()).capture.events == [decision]


def test_large_outcome_only_export_keeps_every_id_once() -> None:
    count = 100_001
    pricer = EuropeanPricer(count, 1, use_parallel=False, antithetic=False)
    request = {"mode": "all", "states": False, "events": False, "cashflows": False}
    with pytest.raises(ValueError, match=r"100000|budget"):
        pricer.price_gbm(CALL, GRID, capture=request, currency="USD")
    size = 0

    def receive(chunk: PathDataset) -> None:
        nonlocal size
        assert chunk.chunk_start == size
        assert chunk.num_paths_total == count
        assert chunk.points_table().num_rows == 0
        rows = chunk.outcomes_table().to_pandas()
        assert list(rows.path_id) == list(range(size, size + len(rows)))
        size += len(rows)

    result = with_path_chunks(receive, lambda: pricer.price_gbm(CALL, GRID, capture=request, currency="USD"))
    assert result.capture.error is None
    assert result.capture.paths is None
    assert size == result.capture.streamed_paths == count
    assert result.estimate.num_simulated_paths == count
