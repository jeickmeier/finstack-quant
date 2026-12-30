"""Publish an offline response explorer and print figures from native Econ exhibits.

Run with no inputs for the Python study or pass --stdin for the Rust or Node study.
The producers select each view before rendering. The browser needs no network or script.
"""

from __future__ import annotations

import argparse
from base64 import b64encode
from html import escape
from io import BytesIO
import json
from pathlib import Path
import sys
from typing import TYPE_CHECKING, NamedTuple

from matplotlib import rc_context

from finstack_quant import econ

if TYPE_CHECKING:
    from matplotlib.figure import Figure

_ROOT = Path(__file__).resolve().parents[3]
_STUDY = _ROOT / "finstack-quant/econ/examples/publication.json"


class _Views(NamedTuple):
    names: list[str]
    responses: list[econ.ExhibitFit]
    intervals: econ.ExhibitFit
    differences: econ.ExhibitFit
    summary: str


def _python_views() -> _Views:
    study = json.loads(_STUDY.read_text(encoding="utf-8"))
    names = study["model"]["spec"]["names"]
    fit = econ.shocks(study["model"])
    choices = [None, *([name] for name in names)]
    responses = [
        econ.exhibit({
            **study["response"],
            "data": {"shocks": {"fit": fit, "units": study["units"], "view": "response"}},
            "variables": variables,
            "shocks": shocks,
        })
        for variables in choices
        for shocks in choices
    ]
    d = study["distribution"]
    # The shared input contains one flat predictor. Python takes one row per observation.
    estimates = econ.quantile([[group] for group in d["x"]], d["y"], d["spec"])
    differences = econ.exhibit({
        **d["figure"],
        "data": {"quantile": {"fit": estimates, "units": ["USD", "USD"]}},
    })
    summary = econ.report({"model": {"kind": "quantile", "fit": estimates, "response": "Amount"}})
    return _Views(names, responses, econ.exhibit(study["intervals"]), differences, summary.text)


def _read_views(document: str) -> _Views:
    study = json.loads(document)
    return _Views(
        study["names"],
        [econ.ExhibitFit.from_json(json.dumps(record)) for record in study["responses"]],
        econ.ExhibitFit.from_json(json.dumps(study["intervals"])),
        econ.ExhibitFit.from_json(json.dumps(study["differences"])),
        study["summary"],
    )


def _image(figure: Figure, title: str, classes: str) -> str:
    svg = BytesIO()
    figure.savefig(svg, format="svg")
    encoded = b64encode(svg.getvalue()).decode("ascii")
    return f'<img class="{classes}" alt="{escape(title)}" src="data:image/svg+xml;base64,{encoded}">'


def _offline(publication: _Views) -> str:
    names, views, intervals, differences, summary = publication
    # Numeric IDs keep model text out of CSS. Each pair selects a precomputed native view.
    labels = ["All", *names]
    if len(views) != len(labels) ** 2:
        raise ValueError("Expected one view for every response and shock choice")
    styles = []
    groups = []
    for key, caption in (("v", "Response"), ("s", "Shock")):
        controls = []
        for i, name in enumerate(labels):
            selected = " checked" if i == 0 else ""
            controls.append(f'<label><input type="radio" name="{key}" id="{key}{i}"{selected}>{escape(name)}</label>')
            styles.append(f"main:has(#{key}{i}:checked) .plots img:not(.{key}{i}) {{ display: none }}")
        groups.append(f"<fieldset><legend>{caption}</legend>{''.join(controls)}</fieldset>")
    images = []
    for index, view in enumerate(views):
        variable, shock = divmod(index, len(labels))
        images.append(_image(view.plot(), view.title, f"v{variable} s{shock}"))
    note = _image(intervals.plot(interval="whisker", theme="dark"), intervals.title, "intervals")
    slopes = _image(differences.plot(interval="whisker"), differences.title, "differences")
    return f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(views[0].title)}</title>
<style>
body {{ font: 1rem system-ui; color: #051c32; margin: 2rem auto; max-width: 65rem; padding: 0 1rem }}
fieldset {{ display: inline-block; border: 1px solid #dbe5f0; margin: 0 .8rem 1rem 0 }}
legend, summary {{ font-weight: 600 }}
summary, label {{ cursor: pointer; padding: .4rem }}
pre {{ overflow-x: auto }}
img {{ display: block; max-width: 100%; margin: 1rem auto }}
{" ".join(styles)}
</style></head>
<body><main><h1>Impulse responses</h1>{"".join(groups)}
<div class="plots">{"".join(images)}</div>
<details><summary>{escape(intervals.title)}</summary>{note}</details>
<details><summary>{escape(differences.title)}</summary>{slopes}<pre>{escape(summary)}</pre></details>
</main></body></html>"""


def _publish(output: Path, publication: _Views) -> None:
    views, intervals = publication.responses, publication.intervals
    output.mkdir(parents=True, exist_ok=True)
    # Keep searchable labels in SVG. Let Matplotlib embed PDF font subsets.
    with rc_context({"svg.fonttype": "none", "pdf.fonttype": 42, "text.usetex": False}):
        views[0].plot(figsize=(11, 5), frame="box").savefig(output / "responses.pdf")
        views[-1].plot(figsize=(6, 4), background="#F3F7FF").savefig(output / "single.svg")
        chart = intervals.plot(interval="band_dashed", figsize=(10, 5), theme="dark")
        chart.savefig(output / "intervals.svg")
        chart.savefig(output / "intervals.png", dpi=180)
        publication.differences.plot(interval="whisker").savefig(output / "differences.png", dpi=180)
        (output / "index.html").write_text(_offline(publication), encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stdin", action="store_true", help="read exhibits from the Rust or WASM example")
    parser.add_argument("--output", type=Path, default=_ROOT / "target/econ-publication")
    args = parser.parse_args()
    _publish(args.output, _read_views(sys.stdin.read()) if args.stdin else _python_views())
