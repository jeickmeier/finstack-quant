# /// script
# requires-python = "==3.13.14"
# dependencies = ["numpy==2.5.5", "rdrobust==2.1.2"]
# ///
"""Cross-check rd.json with an isolated Python environment, outside normal CI.

Run from the Quant root with
uv run --no-project --script finstack-quant/econ/tests/golden/rd_check.py
"""

import json
import logging
from pathlib import Path

import numpy as np
from rdrobust import rdrobust

logger = logging.getLogger(__name__)


def main() -> None:
    """Check conventional and bias-corrected jumps, HC0 errors and intervals."""
    suite = json.loads(Path(__file__).with_name("rd.json").read_text(encoding="utf-8"))
    meta = suite["meta"]["extra"]
    sample = meta["sample"]
    x = np.asarray(sample["score"], dtype=float)
    y = np.asarray(sample["outcome"], dtype=float)
    d = np.asarray(sample["treatment"], dtype=float)
    if len(suite["cases"]) != 6:
        raise ValueError("Expected three sharp and three fuzzy cases")
    for case in suite["cases"]:
        spec = case["spec"]
        options = {
            "c": spec["cutoff"],
            "h": spec["bandwidth"],
            "b": spec["bias_bandwidth"],
            "level": spec["level"] * 100,
            "p": meta["p"],
            "q": meta["q"],
            "kernel": meta["kernel"],
            "vce": meta["vce"],
        }
        model = rdrobust(y, x, fuzzy=d if case["fuzzy"] else None, **options)
        # Rows 0 and 2 pair conventional and bias-corrected estimates with
        # their respective conventional and robust standard errors.
        actual = [
            model.coef.iloc[0, 0],
            model.coef.iloc[2, 0],
            model.se.iloc[0, 0],
            model.se.iloc[2, 0],
            *model.ci.iloc[0],
            *model.ci.iloc[2],
        ]
        expected = [
            case["estimate"],
            case["bias_corrected"],
            case["std_error"],
            case["robust_std_error"],
            *case["ci"],
            *case["robust_ci"],
        ]
        if case["fuzzy"]:
            first_stage = rdrobust(d, x, **options)
            actual.extend([first_stage.coef.iloc[0, 0], first_stage.se.iloc[0, 0]])
            expected.extend([case["treatment_jump"], case["treatment_std_error"]])
        np.testing.assert_allclose(
            actual,
            expected,
            atol=meta["abs_tolerance"],
            rtol=meta["rel_tolerance"],
            equal_nan=False,
            err_msg=case["id"],
        )
        error = np.max(np.abs(np.subtract(actual, expected)))
        logger.info("%s max absolute error %.3g", case["id"], error)


if __name__ == "__main__":
    logging.basicConfig(level=logging.INFO, format="%(message)s")
    main()
