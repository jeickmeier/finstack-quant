"""
Typed covenant definitions, engine evaluation, templates and forecasting.

Bindings for ``finstack-quant-covenants``. Define covenants with
:class:`CovenantType` / :class:`Covenant` / :class:`CovenantSpec` (or build a
standard package with :func:`covenant_template` from a
:class:`CovenantTemplate`), collect them in a :class:`CovenantEngine`, and
evaluate against a ``dict`` of typed values (:class:`~finstack_quant.core.money.Money`,
``decimal.Decimal``, or ``float``) into :class:`CovenantReport` results.
Step-down schedules (:class:`ThresholdSchedule`), replacement windows
(:class:`CovenantWindow`), waivers (:class:`CovenantWaiver`), springing
conditions (:class:`SpringingCondition`), rounding (:class:`ComparisonRounding`),
cure evidence (:class:`CureRecord`), and conflict policies
(:class:`ConsequenceConflictPolicy`) are typed too. Forecast compliance from a
date-indexed DataFrame or Arrow table with :func:`forecast_covenant` /
:func:`forecast_breaches`.

Conventions
-----------
Ratio metrics and thresholds are in turns (``4.5`` means 4.5x); rate-style
ratios such as debt yield or LTV are decimal fractions (``0.08`` is 8%);
monetary covenants (``max_capex``, ``min_liquidity``) require exact
``Money`` or ``decimal.Decimal`` values. Every numeric covenant requires an
explicit ``metric_id`` and every built-in leverage or coverage ratio requires
an explicit ``denominator_metric_id``. Missing required observations yield
``outcome == "incomplete"`` rather than raising. Non-finite numbers and
invalid terms raise ``ValueError``.

To load or validate any covenant record held as JSON text, use its
``from_json`` constructor (for example ``CovenantEngine.from_json``).

Examples
--------
>>> from finstack_quant.covenants import Covenant, CovenantEngine, CovenantSpec, CovenantType
>>> covenant = Covenant(
...     CovenantType.custom("debt_to_ebitda", "maximum", 4.5),
...     "max_total_leverage",
...     "maintenance",
...     "3M",
...     True,
...     30,
... )
>>> spec = CovenantSpec.with_metric(covenant, "debt_to_ebitda").with_denominator_metric("ebitda")
>>> engine = CovenantEngine([spec])
>>> report = engine.evaluate({"debt_to_ebitda": 3.25, "ebitda": 100.0}, "2025-03-31", "maintenance")[
...     "max_total_leverage"
... ]
>>> report.outcome, report.passed, report.threshold
('passed', True, 4.5)
"""

from __future__ import annotations

import datetime
from decimal import Decimal

from finstack_quant.core.money import Money
from finstack_quant.covenants import schema as schema
from finstack_quant.covenants._engine import (
    CovenantBreach as CovenantBreach,
    CovenantEngine as CovenantEngine,
    CovenantTemplate as CovenantTemplate,
    CovenantWindow as CovenantWindow,
    covenant_template as covenant_template,
    reports_table as reports_table,
)
from finstack_quant.covenants._forecast import (
    BatchCovenantForecast as BatchCovenantForecast,
    CovenantForecast as CovenantForecast,
    CovenantForecastConfig as CovenantForecastConfig,
    FutureBreach as FutureBreach,
    breaches_table as breaches_table,
    forecast_breaches as forecast_breaches,
    forecast_covenant as forecast_covenant,
)
from finstack_quant.covenants._report import CovenantReport as CovenantReport
from finstack_quant.covenants._spec import (
    ComparisonRounding as ComparisonRounding,
    ConsequenceConflictPolicy as ConsequenceConflictPolicy,
    Covenant as Covenant,
    CovenantConsequence as CovenantConsequence,
    CovenantSpec as CovenantSpec,
    CovenantType as CovenantType,
    CovenantWaiver as CovenantWaiver,
    CureRecord as CureRecord,
    SpringingCondition as SpringingCondition,
    ThresholdSchedule as ThresholdSchedule,
)

__all__ = [
    "BatchCovenantForecast",
    "ComparisonRounding",
    "ConsequenceConflictPolicy",
    "Covenant",
    "CovenantBreach",
    "CovenantConsequence",
    "CovenantEngine",
    "CovenantForecast",
    "CovenantForecastConfig",
    "CovenantReport",
    "CovenantSpec",
    "CovenantTemplate",
    "CovenantType",
    "CovenantWaiver",
    "CovenantWindow",
    "CureRecord",
    "FutureBreach",
    "SpringingCondition",
    "ThresholdSchedule",
    "breaches_table",
    "covenant_template",
    "forecast_breaches",
    "forecast_covenant",
    "reports_table",
    "schema",
]

DateLike = datetime.date | str
CovenantValue = Money | Decimal | float
