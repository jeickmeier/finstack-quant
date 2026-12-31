"""Explicit illustrative inputs shared with the Rust and Node credit tests."""

from pathlib import Path

DATA = Path(__file__).resolve().parents[3] / "finstack-quant" / "models" / "tests" / "data"
FACTOR_TABLE = (DATA / "rating_factors.json").read_text(encoding="utf8")
SCALE_A = (DATA / "pd_scale.json").read_text(encoding="utf8")
SCALE_B = (DATA / "pd_scale_b.json").read_text(encoding="utf8")
BASIS = "corporate_1y_default_ttc"
SOURCE = {
    "id": "demo",
    "version": "1",
    "source": "Illustrative",
    "effective_date": "2026-11-11",
    "applicability": "Corporate",
}
