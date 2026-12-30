"""Native QuantLib fixture generators and engine-backed references.

Two generator families share ``generate.py``:

- **pricing** — ``finstack_quant.golden/1`` fixtures under
  ``valuations/tests/golden/data/pricing/quantlib/``
  (``uv run python -m goldens.generators.quantlib.generate --family pricing --product all [--check]``)
- **attribution** — T0/T1 + expected attribution JSON under
  ``valuations/tests/data/quantlib_parity/``
  (``uv run python -m goldens.generators.quantlib.generate --family attribution --product all [--check]``)

Single-purpose QuantLib-engine scripts live beside it:
``lr_quantlib_reference.py``, ``implied_vol_reference.py``, and
``bermudan_hw1f_greeks.py``.

Schemas and scenarios differ on purpose; do not merge the fixture sets.
"""
