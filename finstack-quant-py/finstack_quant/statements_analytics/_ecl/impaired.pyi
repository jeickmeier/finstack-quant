"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/ecl/impaired.rs``."""

from __future__ import annotations

from collections.abc import Sequence
from decimal import Decimal
import datetime
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.statements_analytics import ImpairedEclOutcome
from finstack_quant.core.dates import DayCount
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from typing import Any
import pandas as pd
import polars as pl

class ImpairedExposure:
    """Carry the sourced and dated exposure for an impaired recovery assessment.

    Examples
    --------
    >>> from decimal import Decimal
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements_analytics import ImpairedExposure
    >>> exposure = ImpairedExposure(
    ...     exposure_id="loan",
    ...     carrying_amount_source="ledger",
    ...     carrying_amount=Money(100, "USD"),
    ...     reporting_date="2025-01-01",
    ...     effective_interest_rate=Decimal("0.10"),
    ...     recovery_day_count="act_365f",
    ... )
    """

    def __init__(
        self,
        *,
        exposure_id: str,
        carrying_amount_source: str,
        carrying_amount: Money,
        reporting_date: datetime.date | str,
        effective_interest_rate: Decimal | str,
        recovery_day_count: str,
    ) -> None:
        """Record the approved carrying basis and original EIR policy.

        Parameters
        ----------
        exposure_id : str
            Reporting population identifier for the credit-impaired exposure.
        carrying_amount_source : str
            Approved ledger or carrying-value source identifier.
        carrying_amount : Money
            Nonnegative carrying amount in reporting currency.
        reporting_date : date or str
            Dated measurement and discount base, or ISO YYYY-MM-DD.
        effective_interest_rate : Decimal or str
            Exact annual effective original discount rate in decimal units, above -1.
        recovery_day_count : str
            Canonical wire day count, such as act_365f, for the recovery horizon.

        Raises
        ------
        ValueError
            If the input cannot be decoded as the native exposure.
        """
        ...

    @property
    def exposure_id(self) -> str:
        """Return the reporting population exposure identifier.

        This property does not raise.

        Returns
        -------
        str
            Approved identifier for this credit-impaired exposure.
        """
        ...

    @property
    def carrying_amount_source(self) -> str:
        """Return the source of the carrying amount.

        This property does not raise.

        Returns
        -------
        str
            Approved ledger or carrying-value observation identifier.
        """
        ...

    @property
    def carrying_amount(self) -> Money:
        """Return the carrying amount at the reporting cut.

        This property does not raise.

        Returns
        -------
        Money
            Nonnegative amount in the reporting currency.
        """
        ...

    @property
    def reporting_date(self) -> datetime.date:
        """Return the measurement and discount base date.

        Returns
        -------
        date
            Effective date of the carrying amount.

        Raises
        ------
        ValueError
            If this date is outside the range supported by Python.
        """
        ...

    @property
    def effective_interest_rate(self) -> Decimal:
        """Return the original effective interest rate.

        This property does not raise.

        Returns
        -------
        Decimal
            Exact annual effective discount rate in decimal units, above -1.
        """
        ...

    @property
    def recovery_day_count(self) -> DayCount:
        """Return the clock for discounting the recovery.

        This property does not raise.

        Returns
        -------
        DayCount
            Year-fraction convention applied from the reporting date to the recovery date.
        """
        ...

    def to_json(self) -> str:
        """Serialize the sourced carrying exposure in the canonical Rust wire format.

        Returns
        -------
        str
            Compact JSON accepted by ``ImpairedExposure.from_json``.

        Raises
        ------
        ValueError
            If a field cannot be represented in the JSON wire format.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ImpairedExposure:
        """Load the sourced carrying exposure from the canonical Rust wire format.

        Parameters
        ----------
        json : str
            JSON object with the fields of ``ImpairedExposure`` and their native units.

        Returns
        -------
        ImpairedExposure
            The value decoded from the native wire record.

        Raises
        ------
        ValueError
            If the JSON is malformed or a field cannot be decoded.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ImpairedExposure
        >>> try:
        ...     ImpairedExposure.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Reconstruct this record for pickle using its canonical JSON."""
        ...

class RecoveryEvidence:
    """Sourced cash recovery with one expected receipt date.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements_analytics import RecoveryEvidence
    >>> recovery = RecoveryEvidence(source_id="workout", amount=Money(88, "USD"), date="2026-01-01")
    """

    def __init__(self, *, source_id: str, amount: Money, date: datetime.date | str) -> None:
        """Record projected recovery cash on the carrying exposure's basis.

        Parameters
        ----------
        source_id : str
            Approved workout or recovery estimate identifier.
        amount : Money
            Nonnegative recovery in the carrying amount's currency.
        date : date or str
            Expected receipt date, or ISO YYYY-MM-DD.

        Raises
        ------
        ValueError
            If the input cannot be decoded as the native recovery.
        """
        ...

    @property
    def source_id(self) -> str:
        """Return the source of the expected recovery.

        This property does not raise.

        Returns
        -------
        str
            Approved recovery estimate or cash-recovery record identifier.
        """
        ...

    @property
    def amount(self) -> Money:
        """Return the expected recovery cash.

        This property does not raise.

        Returns
        -------
        Money
            Nonnegative projected recovery in the exposure currency.
        """
        ...

    @property
    def date(self) -> datetime.date:
        """Return the expected receipt date.

        Returns
        -------
        date
            Date on which the recovery cash is expected to be received.

        Raises
        ------
        ValueError
            If this date is outside the range supported by Python.
        """
        ...

    def to_json(self) -> str:
        """Serialize the approved recovery evidence in the canonical Rust wire format.

        Returns
        -------
        str
            Compact JSON accepted by ``RecoveryEvidence.from_json``.

        Raises
        ------
        ValueError
            If a field cannot be represented in the JSON wire format.
        """
        ...

    @staticmethod
    def from_json(json: str) -> RecoveryEvidence:
        """Load the approved recovery evidence from the canonical Rust wire format.

        Parameters
        ----------
        json : str
            JSON object with the fields of ``RecoveryEvidence`` and their native units.

        Returns
        -------
        RecoveryEvidence
            The value decoded from the native wire record.

        Raises
        ------
        ValueError
            If the JSON is malformed or a field cannot be decoded.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import RecoveryEvidence
        >>> try:
        ...     RecoveryEvidence.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Reconstruct this record for pickle using its canonical JSON."""
        ...

class ImpairedEclResult(_FactoryOnly):
    """Dated credit-impaired discount and signed loss bridge.

    Examples
    --------
    >>> from decimal import Decimal
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements_analytics import ImpairedExposure, RecoveryEvidence, compute_impaired_ecl
    >>> exposure = ImpairedExposure(
    ...     exposure_id="loan",
    ...     carrying_amount_source="ledger",
    ...     carrying_amount=Money(100, "USD"),
    ...     reporting_date="2025-01-01",
    ...     effective_interest_rate=Decimal("0.10"),
    ...     recovery_day_count="act_365f",
    ... )
    >>> recovery = RecoveryEvidence(source_id="workout", amount=Money(88, "USD"), date="2026-01-01")
    >>> abs(compute_impaired_ecl(exposure, recovery).allowance.amount - 20.0) < 1e-12
    True
    """

    @property
    def present_value_recovery(self) -> Money:
        """Return recovery cash discounted once to the reporting date.

        This property does not raise.

        Returns
        -------
        Money
            Sourced recovery proceeds discounted to the reporting date in the carrying currency.
        """
        ...

    @property
    def signed_shortfall(self) -> Money:
        """Return carrying value less discounted recovery before the zero floor.

        This property does not raise.

        Returns
        -------
        Money
            Carrying value less the present value of recovery, in reporting currency.
        """
        ...

    @property
    def allowance(self) -> Money:
        """Return the nonnegative signed loss portion in reporting currency.

        This property does not raise.

        Returns
        -------
        Money
            Positive portion of the signed recovery shortfall, in reporting currency.
        """
        ...

    @property
    def time_to_recovery_years(self) -> float:
        """Return the fraction of a year to receipt on the declared discount clock.

        This property does not raise.

        Returns
        -------
        float
            Nonnegative year fraction from report date until expected receipt.
        """
        ...

    @property
    def discount_factor(self) -> float:
        """Return the annual effective original EIR factor applied to recovery.

        This property does not raise.

        Returns
        -------
        float
            Annual effective EIR factor at the specified recovery horizon.
        """
        ...

    def to_json(self) -> str:
        """Return the allowance and its full source evidence as native JSON.

        Returns
        -------
        str
            Serialized credit-impaired evidence and the reconciled recovery bridge.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ImpairedEclResult:
        """Rebuild the native ImpairedEclResult from its JSON record.

        Parameters
        ----------
        json : str
            JSON object with the dated evidence and fields of this record.

        Returns
        -------
        ImpairedEclResult
            Decoded native value.

        Raises
        ------
        ValueError
            If the JSON syntax or field values are invalid.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ImpairedEclResult
        >>> try:
        ...     ImpairedEclResult.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and native JSON arguments for pickle."""
        ...

    @property
    def exposure(self) -> ImpairedExposure:
        """Return the carrying basis used for this measurement.

        This property does not raise.

        Returns
        -------
        ImpairedExposure
            Dated carrying exposure, reporting currency and original rate policy.
        """
        ...

    @property
    def recovery(self) -> RecoveryEvidence:
        """Return the recovery used for this measurement.

        This property does not raise.

        Returns
        -------
        RecoveryEvidence
            Approved expected recovery cash, its source and projected receipt date.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export the one-row recovery bridge as an Arrow table.

        Returns
        -------
        ArrowTable
            Exposure and recovery identifiers, ISO dates, time in years and
            the discount factor. Cash amounts and the annual effective rate
            are exact decimal strings. All cash uses the stated currency.

        Raises
        ------
        ValueError
            If the source record contains mixed currency amounts or an
            invalid recovery day-count representation.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export the one-row recovery bridge as a pandas DataFrame.

        Returns
        -------
        pandas.DataFrame
            Exposure and recovery identifiers, ISO dates, time in years and
            the discount factor. Cash amounts and the annual effective rate
            are exact decimal strings. All cash uses the stated currency.

        Raises
        ------
        ValueError
            If the source record contains mixed currency amounts or an
            invalid recovery day-count representation.
        ImportError
            If the requested DataFrame or PyArrow package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the one-row recovery bridge as a Polars DataFrame.

        Returns
        -------
        polars.DataFrame
            Exposure and recovery identifiers, ISO dates, time in years and
            the discount factor. Cash amounts and the annual effective rate
            are exact decimal strings. All cash uses the stated currency.

        Raises
        ------
        ValueError
            If the source record contains mixed currency amounts or an
            invalid recovery day-count representation.
        ImportError
            If the requested DataFrame or PyArrow package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the one-row recovery bridge as a PyArrow table.

        Returns
        -------
        pyarrow.Table
            Exposure and recovery identifiers, ISO dates, time in years and
            the discount factor. Cash amounts and the annual effective rate
            are exact decimal strings. All cash uses the stated currency.

        Raises
        ------
        ValueError
            If the source record contains mixed currency amounts or an
            invalid recovery day-count representation.
        ImportError
            If the requested DataFrame or PyArrow package is unavailable.
        """
        ...

def compute_impaired_ecl(exposure: ImpairedExposure, recovery: RecoveryEvidence) -> ImpairedEclResult:
    """Discount an approved Stage 3 recovery and reconcile the credit allowance.

    Parameters
    ----------
    exposure : ImpairedExposure
        Sourced same-basis carrying amount and reporting date with original effective rate and clock.
    recovery : RecoveryEvidence
        Approved cash and projected receipt date in the exposure currency.

    Returns
    -------
    ImpairedEclResult
        Recovery provenance, discount, signed shortfall and nonnegative allowance.

    Raises
    ------
    ValueError
        If dates, source names, currency, amounts, discount rate or discount method are invalid.

    Examples
    --------
    >>> from decimal import Decimal
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements_analytics import ImpairedExposure, RecoveryEvidence, compute_impaired_ecl
    >>> exposure = ImpairedExposure(
    ...     exposure_id="loan",
    ...     carrying_amount_source="ledger",
    ...     carrying_amount=Money(100, "USD"),
    ...     reporting_date="2025-01-01",
    ...     effective_interest_rate=Decimal("0.10"),
    ...     recovery_day_count="act_365f",
    ... )
    >>> recovery = RecoveryEvidence(source_id="workout", amount=Money(88, "USD"), date="2026-01-01")
    >>> abs(compute_impaired_ecl(exposure, recovery).allowance.amount - 20.0) < 1e-12
    True
    """
    ...

class ImpairedEclScenario:
    """A named recovery scenario with an exact probability.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import ImpairedEclScenario
    >>> pending = ImpairedEclScenario(id="pending workout", weight="0.30")
    """

    def __init__(
        self,
        *,
        id: str,
        weight: Decimal | str,
        recovery: RecoveryEvidence | None = None,
    ) -> None:
        """Record the probability and available evidence for one recovery.

        Parameters
        ----------
        id : str
            Stable unique scenario name used in the result.
        weight : Decimal or str
            Exact probability in [0, 1], with no normalization.
        recovery : RecoveryEvidence or None
            Expected cash and receipt date on the exposure basis. None leaves
            a positive-weight scenario unavailable.

        Raises
        ------
        ValueError
            If weight cannot be read as an exact decimal probability.
        """
        ...

    @property
    def id(self) -> str:
        """Return the authored scenario identifier.

        This property does not raise.

        Returns
        -------
        str
            Unique name used to identify the scenario in weighted results.
        """
        ...

    @property
    def weight(self) -> Decimal:
        """Return the scenario probability without normalization.

        This property does not raise.

        Returns
        -------
        Decimal
            Exact decimal probability between zero and one.
        """
        ...

    @property
    def recovery(self) -> RecoveryEvidence | None:
        """Return the recovery evidence elected for this scenario.

        This property does not raise.

        Returns
        -------
        RecoveryEvidence | None
            Dated expected recovery, or None when none was provided.
        """
        ...

    def to_json(self) -> str:
        """Serialize the authored recovery scenario in the canonical Rust wire format.

        Returns
        -------
        str
            Compact JSON accepted by ``ImpairedEclScenario.from_json``.

        Raises
        ------
        ValueError
            If a field cannot be represented in the JSON wire format.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ImpairedEclScenario:
        """Load the authored recovery scenario from the canonical Rust wire format.

        Parameters
        ----------
        json : str
            JSON object with the fields of ``ImpairedEclScenario`` and their native units.

        Returns
        -------
        ImpairedEclScenario
            The value decoded from the native wire record.

        Raises
        ------
        ValueError
            If the JSON is malformed or a field cannot be decoded.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ImpairedEclScenario
        >>> try:
        ...     ImpairedEclScenario.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Reconstruct this record for pickle using its canonical JSON."""
        ...

class WeightedImpairedEclResult(_FactoryOnly):
    """Stage 3 allowance and standalone evidence for each recovery scenario.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements_analytics import ImpairedEclScenario, ImpairedExposure
    >>> from finstack_quant.statements_analytics import RecoveryEvidence, compute_impaired_ecl_weighted
    >>> exposure = ImpairedExposure(
    ...     exposure_id="loan",
    ...     carrying_amount_source="ledger",
    ...     carrying_amount=Money(100, "USD"),
    ...     reporting_date="2025-01-01",
    ...     effective_interest_rate="0",
    ...     recovery_day_count="act_365f",
    ... )
    >>> base = RecoveryEvidence(source_id="workout-base", amount=Money(80, "USD"), date="2026-01-01")
    >>> stress = RecoveryEvidence(source_id="workout-stress", amount=Money(20, "USD"), date="2026-01-01")
    >>> result = compute_impaired_ecl_weighted(
    ...     exposure,
    ...     [
    ...         ImpairedEclScenario(id="base", weight="0.70", recovery=base),
    ...         ImpairedEclScenario(id="stress", weight="0.30", recovery=stress),
    ...     ],
    ... )
    >>> assert result.allowance is not None
    >>> result.allowance.amount
    38.0
    """

    @property
    def allowance(self) -> Money | None:
        """Get the weighted Stage 3 allowance in the carrying currency.

        This property does not raise.

        Returns
        -------
        Money or None
            Total allowance if every positive-weight row was measured.
        """
        ...

    @property
    def outcomes(self) -> list[ImpairedEclOutcome]:
        """Get measured recoveries and unavailable scenarios in request order.

        Returns
        -------
        list[ImpairedEclOutcome]
            Scenario labels, exact decimal probabilities and status, with
            measured evidence and currency amounts when available.

        Raises
        ------
        ValueError
            If scenario evidence cannot be converted to native Python values.
        """
        ...

    @property
    def exposure(self) -> ImpairedExposure:
        """Return the common carrying basis for all scenarios.

        This property does not raise.

        Returns
        -------
        ImpairedExposure
            Sourced exposure with the reporting date and original discount policy.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export the recovery scenarios as an Arrow table.

        Returns
        -------
        ArrowTable
            One row per recovery scenario in caller order: ``scenario``,
            ``weight`` (decimal float), ``status`` (``"measured"``,
            ``"zero_weight"`` or ``"unavailable"``), ``recovery_date`` (ISO),
            ``recovery_amount``, ``present_value_recovery`` and ``allowance``
            (the scenario measured alone), ``weighted_allowance`` (its
            contribution; zero for a zero weight), ``reason`` (why an
            unavailable scenario was not measured) and ``currency``. Amounts
            are exact decimal strings, null where the scenario was not
            measured.

        Raises
        ------
        ValueError
            If a scenario weight cannot be read as a finite number.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export the recovery scenarios as a pandas DataFrame.

        Returns
        -------
        pandas.DataFrame
            One row per recovery scenario in caller order: ``scenario``,
            ``weight`` (decimal float), ``status`` (``"measured"``,
            ``"zero_weight"`` or ``"unavailable"``), ``recovery_date`` (ISO),
            ``recovery_amount``, ``present_value_recovery`` and ``allowance``
            (the scenario measured alone), ``weighted_allowance`` (its
            contribution; zero for a zero weight), ``reason`` (why an
            unavailable scenario was not measured) and ``currency``. Amounts
            are exact decimal strings, null where the scenario was not
            measured.

        Raises
        ------
        ValueError
            If a scenario weight cannot be read as a finite number.
        ImportError
            If the requested DataFrame or PyArrow package is unavailable.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.statements_analytics import ImpairedEclScenario, ImpairedExposure
        >>> from finstack_quant.statements_analytics import RecoveryEvidence, compute_impaired_ecl_weighted
        >>> exposure = ImpairedExposure(
        ...     exposure_id="loan",
        ...     carrying_amount_source="ledger",
        ...     carrying_amount=Money(100, "USD"),
        ...     reporting_date="2025-01-01",
        ...     effective_interest_rate="0",
        ...     recovery_day_count="act_365f",
        ... )
        >>> base = RecoveryEvidence(source_id="workout", amount=Money(80, "USD"), date="2025-01-01")
        >>> result = compute_impaired_ecl_weighted(
        ...     exposure,
        ...     [
        ...         ImpairedEclScenario(id="base", weight="0.70", recovery=base),
        ...         ImpairedEclScenario(id="stress", weight="0.30"),
        ...     ],
        ... )
        >>> result.to_pandas()[["scenario", "weight", "status"]].values.tolist()
        [['base', 0.7, 'measured'], ['stress', 0.3, 'unavailable']]
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the recovery scenarios as a Polars DataFrame.

        Returns
        -------
        polars.DataFrame
            One row per recovery scenario in caller order: ``scenario``,
            ``weight`` (decimal float), ``status`` (``"measured"``,
            ``"zero_weight"`` or ``"unavailable"``), ``recovery_date`` (ISO),
            ``recovery_amount``, ``present_value_recovery`` and ``allowance``
            (the scenario measured alone), ``weighted_allowance`` (its
            contribution; zero for a zero weight), ``reason`` (why an
            unavailable scenario was not measured) and ``currency``. Amounts
            are exact decimal strings, null where the scenario was not
            measured.

        Raises
        ------
        ValueError
            If a scenario weight cannot be read as a finite number.
        ImportError
            If the requested DataFrame or PyArrow package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the recovery scenarios as a PyArrow table.

        Returns
        -------
        pyarrow.Table
            One row per recovery scenario in caller order: ``scenario``,
            ``weight`` (decimal float), ``status`` (``"measured"``,
            ``"zero_weight"`` or ``"unavailable"``), ``recovery_date`` (ISO),
            ``recovery_amount``, ``present_value_recovery`` and ``allowance``
            (the scenario measured alone), ``weighted_allowance`` (its
            contribution; zero for a zero weight), ``reason`` (why an
            unavailable scenario was not measured) and ``currency``. Amounts
            are exact decimal strings, null where the scenario was not
            measured.

        Raises
        ------
        ValueError
            If a scenario weight cannot be read as a finite number.
        ImportError
            If the requested DataFrame or PyArrow package is unavailable.
        """
        ...

    def to_json(self) -> str:
        """Serialize the weighted allowance and coverage evidence in the canonical Rust wire format.

        Returns
        -------
        str
            Compact JSON accepted by ``WeightedImpairedEclResult.from_json``.

        Raises
        ------
        ValueError
            If a field cannot be represented in the JSON wire format.
        """
        ...

    @staticmethod
    def from_json(json: str) -> WeightedImpairedEclResult:
        """Load the weighted allowance and coverage evidence from the canonical Rust wire format.

        Parameters
        ----------
        json : str
            JSON object with the fields of ``WeightedImpairedEclResult`` and their native units.

        Returns
        -------
        WeightedImpairedEclResult
            The value decoded from the native wire record.

        Raises
        ------
        ValueError
            If the JSON is malformed or a field cannot be decoded.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import WeightedImpairedEclResult
        >>> try:
        ...     WeightedImpairedEclResult.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Reconstruct this record for pickle using its canonical JSON."""
        ...

def compute_impaired_ecl_weighted(
    exposure: ImpairedExposure, scenarios: Sequence[ImpairedEclScenario]
) -> WeightedImpairedEclResult:
    """Measure and weight Stage 3 under a single carrying and discount policy.

    Parameters
    ----------
    exposure : ImpairedExposure
        Verified carrying amount, currency, reporting date and original EIR convention.
    scenarios : Sequence[ImpairedEclScenario]
        Unique economic scenarios with exact probabilities summing to one.
        Positive-weight inputs require dated recovery evidence for a full total.

    Returns
    -------
    WeightedImpairedEclResult
        Same-currency allowance and all priced or unavailable scenario rows.

    Raises
    ------
    ValueError
        If scenario IDs, weights, source, dates, currency or amounts are invalid.
    RuntimeError
        If checked monetary arithmetic overflows.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements_analytics import ImpairedEclScenario, ImpairedExposure
    >>> from finstack_quant.statements_analytics import RecoveryEvidence, compute_impaired_ecl_weighted
    >>> exposure = ImpairedExposure(
    ...     exposure_id="loan",
    ...     carrying_amount_source="ledger",
    ...     carrying_amount=Money(100, "USD"),
    ...     reporting_date="2025-01-01",
    ...     effective_interest_rate="0",
    ...     recovery_day_count="act_365f",
    ... )
    >>> base = RecoveryEvidence(source_id="workout-base", amount=Money(80, "USD"), date="2026-01-01")
    >>> stress = RecoveryEvidence(source_id="workout-stress", amount=Money(20, "USD"), date="2026-01-01")
    >>> result = compute_impaired_ecl_weighted(
    ...     exposure,
    ...     [
    ...         ImpairedEclScenario(id="base", weight="0.70", recovery=base),
    ...         ImpairedEclScenario(id="stress", weight="0.30", recovery=stress),
    ...     ],
    ... )
    >>> assert result.allowance is not None
    >>> result.allowance.amount
    38.0
    """
    ...
