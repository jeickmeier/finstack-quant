"""Corkscrew articulation policy: the ``articulation`` option on ``CorkscrewConfig``."""

import json

import pytest

from finstack_quant.statements_analytics import CorkscrewConfig


def test_articulation_defaults_to_auto_and_round_trips() -> None:
    assert CorkscrewConfig().articulation == "auto"
    config = CorkscrewConfig(articulation="skip")
    assert json.loads(config.to_json())["articulation"] == "skip"
    assert CorkscrewConfig.from_json(config.to_json()).articulation == "skip"
    assert CorkscrewConfig.from_json("{}").articulation == "auto"


def test_articulation_rejects_an_unknown_policy() -> None:
    with pytest.raises(ValueError, match="articulation"):
        CorkscrewConfig(articulation="partial")  # type: ignore[arg-type]
