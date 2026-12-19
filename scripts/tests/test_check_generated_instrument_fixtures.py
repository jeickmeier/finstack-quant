"""Exercise the same fixture inventory checker as gen-check-sources."""

from pathlib import Path

import pytest

from scripts.codegen.check_generated_instrument_fixtures import MANIFEST, generated_fixtures_are_valid


def test_generated_fixture_inventory(tmp_path: Path) -> None:
    """Require one valid JSON envelope for every distinct manifest tag."""
    manifest = tmp_path / MANIFEST
    examples = manifest.parent / "json_examples"
    examples.mkdir(parents=True)
    entry = '[[instrument]]\ntag = "bond"\n'
    manifest.write_text(entry)
    bond = examples / "bond.json"
    valid = '{"schema":"finstack_quant.instrument/1","instrument":{"type":"bond"}}'

    assert not generated_fixtures_are_valid(tmp_path)
    bond.write_text(valid)
    assert generated_fixtures_are_valid(tmp_path)

    extra = examples / "auxiliary.json"
    extra.write_text(valid)
    assert not generated_fixtures_are_valid(tmp_path)
    extra.unlink()

    for bad in ("{", "{}", valid.replace("/1", "/2"), valid.replace("bond", "deposit")):
        bond.write_text(bad)
        assert not generated_fixtures_are_valid(tmp_path), bad

    bond.write_text(valid)
    manifest.write_text(entry * 2)
    with pytest.raises(ValueError, match="exactly once"):
        generated_fixtures_are_valid(tmp_path)
